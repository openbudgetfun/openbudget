import Foundation

@MainActor
private final class FakeSDK {
    static let scratch = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    let root = scratch.appendingPathComponent(UUID().uuidString)
    var user: String?
    var sheets = 0

    init() throws {
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
    }

    var claims: PendingPurchases {
        PendingPurchases(directory: { [root] in root })
    }

    func scene(_ storage: PendingPurchases? = nil) -> PurchaseSession {
        PurchaseSession(claims: storage ?? claims) { self.user }
    }

    func login(_ scene: PurchaseSession, _ id: String) async throws {
        try await scene.configure {
            self.user = id
            return id
        }
    }
}

/// Explicitly hand control back to the test at the SDK suspension point.
@MainActor
private final class Pause {
    private var started: CheckedContinuation<Void, Never>?
    private var finish: CheckedContinuation<Void, Never>?

    func waitUntilStarted() async {
        if finish == nil {
            await withCheckedContinuation { started = $0 }
        }
    }

    func callback() async {
        await withCheckedContinuation {
            finish = $0
            started?.resume()
            started = nil
        }
        precondition(!Task.isCancelled, "cancellation reached the SDK")
    }

    func resume() {
        finish!.resume()
        finish = nil
    }
}

@MainActor
private func expect(_ expected: PurchaseSession.Failure, _ step: () async throws -> Void) async throws {
    do {
        try await step()
        preconditionFailure("unexpected admission")
    } catch let error as PurchaseSession.Failure {
        precondition(error == expected)
    }
}

@MainActor
private func binding() async throws {
    let sdk = try FakeSDK()
    let first = sdk.scene()
    let second = sdk.scene()
    try await sdk.login(first, "one")
    try await expect(.unavailable) { try await second.withAccount { fatalError("unconfigured read") } }
    try await sdk.login(second, "one")
    try await expect(.unavailable) { try await first.withAccount { fatalError("stale instance") } }
    sdk.user = "two"
    try await expect(.unavailable) { try await second.withAccount { fatalError("identity drift") } }
    sdk.user = "one"
    try await expect(.unavailable) { try await second.withAccount { fatalError("stale binding revived") } }
    try await sdk.login(first, "one")
    try await expect(.unavailable) { try await second.configure { "two" } }
    try await expect(.unavailable) { try await first.withAccount { fatalError("failed switch kept binding") } }
    try await sdk.login(second, "two")
    let user = try await second.withAccount { sdk.user }
    precondition(user == "two")
}

private enum Stop: CaseIterable { case close, cancel, drift }

@MainActor
private func beforeDispatch() async throws {
    for stop in Stop.allCases {
        let sdk = try FakeSDK()
        let first = sdk.scene()
        let second = sdk.scene()
        try await sdk.login(first, "one")
        let lookup = Pause()
        let call = Task {
            try await first.purchase(
                lookup: { await lookup.callback() }, identifier: { _ in "offered" }, refused: { _ in false },
                dispatch: { _ in sdk.sheets += 1 }
            )
        }
        await lookup.waitUntilStarted()
        switch stop {
        case .close: first.close()
        case .cancel: call.cancel()
        case .drift: sdk.user = "other"
        }
        try await expect(.busy) { try await sdk.login(second, "two") }
        lookup.resume()
        try await expect(.unavailable) { try await call.value }
        precondition(sdk.sheets == 0)
        try await sdk.login(second, "two")
    }
}

private enum Step: CaseIterable { case login, read, restore, buy }

@MainActor
private func outstandingCallbacks() async throws {
    for step in Step.allCases {
        let sdk = try FakeSDK()
        let first = sdk.scene()
        let second = sdk.scene()
        try await sdk.login(first, "one")
        let sdkCall = Pause()
        let call = Task {
            switch step {
            case .login:
                try await first.configure {
                    await sdkCall.callback()
                    sdk.user = "changed"
                    return "changed"
                }
            case .read, .restore:
                try await first.customer { _ in
                    await sdkCall.callback()
                    return ((), "one", [])
                }
            case .buy:
                try await first.purchase(lookup: { "offered" }, identifier: { $0 }, refused: { _ in false }, dispatch: { _ in
                    sdk.sheets += 1
                    await sdkCall.callback()
                })
            }
        }
        await sdkCall.waitUntilStarted()
        try await expect(.busy) { try await first.withAccount { fatalError("instance reentry") } }
        call.cancel()
        first.close()
        try await expect(.busy) { _ = try await second.hasPendingPurchases() }
        try await expect(.busy) { try await sdk.login(second, "two") }
        try await expect(.busy) { try await second.withAccount { fatalError("concurrent read") } }
        precondition(sdk.user == "one")
        sdkCall.resume()
        try await expect(.unavailable) { try await call.value }
        try await sdk.login(second, "two")
        let user = try await second.withAccount { sdk.user }
        precondition(user == "two")
        precondition(sdk.sheets == (step == .buy ? 1 : 0))
    }
}

@main
private enum PurchaseSessionTests {
    private enum Refusal: Error { case refused }

    @MainActor
    static func main() async throws {
        defer { try? FileManager.default.removeItem(at: FakeSDK.scratch) }
        try await binding()
        try await beforeDispatch()
        try await outstandingCallbacks()
        try await localClaims()
        try await interruption()
        try await brokenStorage()
        try await reconciliation()
        try await interruptedVerification()
        let sdk = try FakeSDK()
        let first = sdk.scene()
        try await sdk.login(first, "one")
        do {
            try await first.purchase(
                lookup: { "offered" }, identifier: { $0 }, refused: { $0 is Refusal },
                dispatch: { _ in throw Refusal.refused }
            )
            preconditionFailure("failure suppressed")
        } catch Refusal.refused {}
        try await first.purchase(lookup: { "offered" }, identifier: { $0 }, refused: { _ in false }, dispatch: { product in
            precondition(product == "offered")
            sdk.sheets += 1
        })
        precondition(sdk.sheets == 1)
        print("Apple purchase coordination passed")
    }
}

private let account = "fixture-owner"
private let product = "fixture-plan.annual"
private enum Lost: Error { case offline }

private extension FakeSDK {
    func buy(
        _ scene: PurchaseSession, _ offered: String = product,
        reply: @escaping @MainActor () async throws -> String = { "pending" }
    ) async throws -> String {
        try await scene.purchase(lookup: { offered }, identifier: { $0 }, refused: { _ in false }) { _ in
            self.sheets += 1
            return try await reply()
        }
    }
}

@MainActor
private func read(
    _ scene: PurchaseSession, original: String = account, active: Set<String> = [product], fresh: Bool = true
) async throws {
    let value = try await scene.customer { requested in
        precondition(requested == fresh)
        return (active, original, active)
    }
    precondition(value == active)
}

@MainActor
private func interruption() async throws {
    let sdk = try FakeSDK()
    let first = sdk.scene()
    try await sdk.login(first, account)
    do {
        _ = try await sdk.buy(first) {
            let saved = try await sdk.claims.pending(account)
            precondition(saved?.matches([product]) == true)
            throw Lost.offline
        }
        preconditionFailure("lost reply became success")
    } catch Lost.offline {}
    first.close()
    guard let old = try await sdk.claims.pending(account) else { preconditionFailure("missing claim") }
    let file = try FileManager.default.contentsOfDirectory(at: sdk.root, includingPropertiesForKeys: nil)[0]
    let text = try String(contentsOf: file, encoding: .utf8)
    for raw in [account, product] {
        precondition(!text.contains(raw) && !file.lastPathComponent.contains(raw))
    }

    let other = sdk.scene()
    try await sdk.login(other, "another-owner")
    let pending = try await sdk.buy(other)
    precondition(pending == "pending")
    try await expect(.busy) { _ = try await sdk.buy(other) }
    let restarted = sdk.scene()
    try await sdk.login(restarted, account)
    try await expect(.busy) { _ = try await sdk.buy(restarted, "different") }
    do {
        let _: Void = try await restarted.customer { fresh in
            precondition(fresh)
            throw Lost.offline
        }
        preconditionFailure("offline read became success")
    } catch Lost.offline {}
    try await read(restarted, original: "another-owner")
    try await read(restarted, active: ["fixture-plan.monthly"])
    try await read(restarted, active: [])
    try await expect(.busy) { _ = try await sdk.buy(restarted) }
    precondition(sdk.sheets == 2)
    try await read(restarted)
    let cleared = try await sdk.claims.pending(account)
    let unrelated = try await sdk.claims.pending("another-owner")
    precondition(cleared == nil && unrelated != nil && sdk.sheets == 2)
    let result = try await sdk.buy(restarted) { "purchased" }
    precondition(result == "purchased")
    guard let next = try await sdk.claims.pending(account) else { preconditionFailure("missing new claim") }
    precondition(next != old)
    try await expect(.unavailable) { try await sdk.claims.settle(old) }
    let remaining = try await sdk.claims.pending(account)
    precondition(remaining == next)
    try await expect(.busy) { _ = try await sdk.buy(restarted) }
    precondition(sdk.sheets == 3)
}

@MainActor
private func localClaims() async throws {
    let sdk = try FakeSDK()
    let root = sdk.root
    let missing = root.appendingPathComponent("PendingPurchases")
    let fresh = PendingPurchases(directory: { fatalError("initialised storage") }, inspectionParent: { missing })
    let firstLaunch = try await sdk.scene(fresh).hasPendingPurchases()
    precondition(!firstLaunch)
    let firstUse = PendingPurchases(directory: { fatalError("initialised storage") }, inspectionParent: { root })
    let absent = try await sdk.scene(firstUse).hasPendingPurchases()
    precondition(!absent && !FileManager.default.fileExists(atPath: missing.path))
    try FileManager.default.createSymbolicLink(at: missing, withDestinationURL: root)
    try await expect(.unavailable) { _ = try await sdk.scene(firstUse).hasPendingPurchases() }
    try await expect(.unavailable) { _ = try await sdk.scene(fresh).hasPendingPurchases() }
    try FileManager.default.removeItem(at: missing)
    let cold = PurchaseSession(claims: sdk.claims) { fatalError("inspection consulted the SDK") }
    let empty = try await cold.hasPendingPurchases()
    precondition(!empty)
    let claim = try await sdk.claims.reserve("another-owner", "product")
    let pending = try await cold.hasPendingPurchases()
    precondition(pending)
    let scene = sdk.scene()
    try await sdk.login(scene, "current")
    let other = try await scene.hasPendingPurchases()
    let original = try await sdk.claims.pending("another-owner")
    let user = try await scene.withAccount { sdk.user }
    precondition(other && original == claim && user == "current")

    let bad = root.appendingPathComponent("purchase-v1-" + String(repeating: "0", count: 64))
    try Data([1]).write(to: bad)
    try await expect(.unavailable) { _ = try await cold.hasPendingPurchases() }
    try FileManager.default.removeItem(at: bad)
    try await sdk.claims.settle(claim)
    try FileManager.default.createSymbolicLink(at: bad, withDestinationURL: missing)
    try await expect(.unavailable) { _ = try await cold.hasPendingPurchases() }
    try FileManager.default.removeItem(at: bad)
    try Data().write(to: root.appendingPathComponent("purchase-v1-truncated"))
    try await expect(.unavailable) { _ = try await cold.hasPendingPurchases() }
    let denied = PendingPurchases(directory: { throw PurchaseSession.Failure.unavailable })
    try await expect(.unavailable) { _ = try await sdk.scene(denied).hasPendingPurchases() }
    let unavailable = PendingPurchases(directory: { missing })
    try await expect(.unavailable) { _ = try await sdk.scene(unavailable).hasPendingPurchases() }
    precondition(sdk.sheets == 0)
}

@MainActor
private func brokenStorage() async throws {
    let sdk = try FakeSDK()
    let root = sdk.root
    let missing = PendingPurchases(directory: { root.appendingPathComponent("missing") })
    let denied = PendingPurchases(directory: { throw PurchaseSession.Failure.unavailable })
    let failedSync = PendingPurchases(directory: { root }, syncDirectory: { _ in throw PurchaseSession.Failure.unavailable })
    for (claims, fresh) in [(missing, false), (denied, false), (failedSync, true)] {
        let scene = sdk.scene(claims)
        try await sdk.login(scene, account)
        try await expect(.unavailable) { _ = try await sdk.buy(scene) }
        try await read(scene, active: [], fresh: fresh)
    }
    let scene = sdk.scene()
    try await sdk.login(scene, account)
    try await expect(.busy) { _ = try await sdk.buy(scene) }
    // Storage goes away between the restore and its cleanup.
    let moved = FakeSDK.scratch.appendingPathComponent("unavailable")
    let restored = try await scene.customer { fresh in
        precondition(fresh)
        try FileManager.default.moveItem(at: root, to: moved)
        return (true, account, [product])
    }
    precondition(restored)
    try FileManager.default.moveItem(at: moved, to: root)
    try await expect(.busy) { _ = try await sdk.buy(scene) }
    try await expect(.unavailable) {
        try await scene.customer { _ in
            sdk.user = "replaced"
            return ((), account, [product])
        }
    }
    try await sdk.login(scene, account)
    try await expect(.busy) { _ = try await sdk.buy(scene) }
    let file = try FileManager.default.contentsOfDirectory(at: root, includingPropertiesForKeys: nil)[0]
    try Data("torn".utf8).write(to: file)
    try await read(scene, fresh: false)
    try await expect(.busy) { _ = try await sdk.buy(scene) }
    let text = try String(contentsOf: file, encoding: .utf8)
    precondition(text == "torn" && sdk.sheets == 0)
}

private extension PurchaseSession {
    func peek(_ user: String) async throws -> Reconciliation {
        try await reconcile(user: user, expected: nil) { fatalError("peek called store") }
    }
}

@MainActor
private func reconciliation() async throws {
    let sdk = try FakeSDK()
    let first = sdk.scene()
    try await sdk.login(first, account)
    let initial = try await first.peek(account)
    precondition(initial == .noClaim)
    _ = try await sdk.buy(first)
    try await expect(.busy) { _ = try await sdk.buy(first) }
    guard case let .unresolved(id, true) = try await first.peek(account) else { preconditionFailure("missing live claim") }
    let cold = sdk.scene()
    try await sdk.login(cold, account)
    try await expect(.unavailable) { _ = try await first.peek(account) }
    try await expect(.unavailable) {
        _ = try await cold.reconcile(user: "another", expected: id) { fatalError("mixed caller") }
    }
    let peek = try await cold.peek(account)
    precondition(peek == .unresolved(attempt: id, fromCaller: false))
    let encoder = JSONEncoder()
    encoder.outputFormatting = .sortedKeys
    let wire = try encoder.encode(peek)
    precondition(String(decoding: wire, as: UTF8.self) == #"{"unresolved":{"attempt":"\#(id)","fromCaller":false}}"#)
    let replies: [(String, Set<String>)] = [("another", [product]), (account, ["other"]), (account, [])]
    for reply in replies {
        let result = try await cold.reconcile(user: account, expected: id) { reply }
        precondition(result == peek)
    }
    do {
        _ = try await cold.reconcile(user: account, expected: id) { throw Lost.offline }
        preconditionFailure("offline confirmation")
    } catch Lost.offline {}

    let moved = FakeSDK.scratch.appendingPathComponent("offline")
    try await expect(.unavailable) {
        _ = try await cold.reconcile(user: account, expected: id) {
            try FileManager.default.moveItem(at: sdk.root, to: moved)
            return (account, [product])
        }
    }
    try await expect(.unavailable) { _ = try await cold.peek(account) }
    try FileManager.default.moveItem(at: moved, to: sdk.root)
    let success = try await cold.reconcile(user: account, expected: id) { (account, [product]) }
    precondition(success == .settled(attempt: id))
    let settled = try encoder.encode(success)
    precondition(String(decoding: settled, as: UTF8.self) == #"{"settled":{"attempt":"\#(id)"}}"#)
    let empty = try await cold.reconcile(user: account, expected: id) { fatalError("repeated read") }
    let none = try encoder.encode(empty)
    precondition(String(decoding: none, as: UTF8.self) == #"{"noClaim":{}}"# && sdk.sheets == 1)

    _ = try await sdk.buy(cold)
    try await sdk.login(first, account)
    guard case let .unresolved(next, false) = try await first.peek(account) else { preconditionFailure("wrong caller") }
    precondition(next != id)
    try await expect(.unavailable) {
        _ = try await first.reconcile(user: account, expected: id) { fatalError("substituted a later claim") }
    }
    let remaining = try await sdk.claims.pending(account)
    precondition(remaining?.correlation == next && sdk.sheets == 2)
}

@MainActor
private func interruptedVerification() async throws {
    for stop in Stop.allCases {
        let sdk = try FakeSDK()
        let first = sdk.scene()
        let second = sdk.scene()
        try await sdk.login(first, account)
        _ = try await sdk.buy(first)
        guard case let .unresolved(id, _) = try await first.peek(account) else { preconditionFailure("missing claim") }
        let pause = Pause()
        let call = Task {
            try await first.reconcile(user: account, expected: id) {
                await pause.callback()
                return (account, [product])
            }
        }
        await pause.waitUntilStarted()
        switch stop {
        case .close: first.close()
        case .cancel: call.cancel()
        case .drift: sdk.user = "another"
        }
        try await expect(.busy) { try await sdk.login(second, account) }
        pause.resume()
        try await expect(.unavailable) { _ = try await call.value }
        let remaining = try await sdk.claims.pending(account)
        precondition(remaining?.correlation == id && sdk.sheets == 1)
    }
}
