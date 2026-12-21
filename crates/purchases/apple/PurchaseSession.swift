import os

/// All scenes use the same RevenueCat SDK. MainActor alone permits reentry at every await.
@MainActor
final class PurchaseSession {
    enum Failure: Error {
        case busy, unavailable
    }

    private static var occupied = false
    private weak static var owner: PurchaseSession?

    private let claims: PendingPurchases
    private let currentUser: @MainActor () -> String?
    private var account: String?
    private var dispatchedAttempt: String?
    private var closed = false

    init(claims: PendingPurchases, currentUser: @escaping @MainActor () -> String?) {
        self.claims = claims
        self.currentUser = currentUser
    }

    func close() {
        closed = true
        account = nil
        // Only the outstanding SDK call can release the slot.
    }

    func configure(_ login: @escaping @MainActor () async throws -> String) async throws {
        try await exclusive { live in
            // A failed login can still have changed the SDK's identity.
            Self.owner = nil
            self.account = nil
            let requested = try await login()
            guard !requested.isEmpty, self.currentUser() == requested else { throw Failure.unavailable }
            try live()
            self.account = requested
            Self.owner = self
        }
    }

    func status<T: Sendable>(_ read: @escaping @MainActor () async throws -> T) async throws -> T {
        try await exclusive { live in
            let result = try await read()
            try live()
            return result
        }
    }

    func hasPendingPurchases() async throws -> Bool {
        try await status { try await self.claims.hasPendingPurchases() }
    }

    func withAccount<T: Sendable>(_ step: @escaping @MainActor () async throws -> T) async throws -> T {
        try await checked { _ in try await step() }
    }

    func customer<T: Sendable>(
        _ read: @escaping @MainActor (_ fresh: Bool) async throws -> (value: T, originalUser: String?, active: Set<String>)
    ) async throws -> T {
        try await checked { check in
            guard let user = self.account else { throw Failure.unavailable }
            // Snapshot before the SDK call. Unreadable storage leaves recovery
            // available but cannot supply a claim that may be cleared.
            let claim = try? await self.claims.pending(user)
            try check()
            let result = try await read(claim != nil)
            try check()
            if let claim, result.originalUser == user, claim.matches(result.active) {
                do {
                    try await self.claims.settle(claim)
                } catch {
                    // The SDK result is still valid. No local clearance is reported.
                }
            }
            return result.value
        }
    }

    enum Reconciliation: Sendable, Encodable, Equatable {
        case noClaim
        case unresolved(attempt: String, fromCaller: Bool)
        case settled(attempt: String)
    }

    /// Peek without contacting the store, or verify exactly the claim the caller saw.
    func reconcile(
        user: String, expected: String?,
        fresh: @escaping @MainActor () async throws -> (originalUser: String?, active: Set<String>)
    ) async throws -> Reconciliation {
        try await checked { check in
            guard self.account == user else { throw Failure.unavailable }
            guard let claim = try await self.claims.pending(user) else { return .noClaim }
            try check()
            let id = claim.correlation
            let pending = Reconciliation.unresolved(attempt: id, fromCaller: self.dispatchedAttempt == id)
            guard let expected else { return pending }
            guard expected == id else { throw Failure.unavailable }
            let evidence = try await fresh()
            try check()
            guard evidence.originalUser == user, claim.matches(evidence.active) else { return pending }
            try await self.claims.settle(claim)
            return .settled(attempt: id)
        }
    }

    func purchase<Product, T: Sendable>(
        lookup: @escaping @MainActor () async throws -> Product,
        identifier: @escaping @MainActor (Product) -> String,
        refused: @escaping @MainActor (Error) -> Bool,
        dispatch: @escaping @MainActor (Product) async throws -> T
    ) async throws -> T {
        try await checked { check in
            let product = try await lookup()
            try check()
            guard let user = self.account else { throw Failure.unavailable }
            let claim = try await self.claims.reserve(user, identifier(product))
            do {
                try check()
            } catch {
                // The caller became stale during storage, before dispatch.
                try await self.claims.settle(claim)
                throw error
            }
            do {
                self.dispatchedAttempt = claim.correlation
                return try await dispatch(product)
            } catch {
                if refused(error) {
                    try check()
                    try await self.claims.settle(claim)
                }
                throw error
            }
        }
    }

    private typealias Check = @MainActor () throws -> Void

    private func checked<T: Sendable>(_ step: @escaping @MainActor (Check) async throws -> T) async throws -> T {
        try await exclusive { live in
            @MainActor func check() throws {
                try live()
                guard Self.owner === self, let account = self.account, self.currentUser() == account else {
                    self.account = nil
                    throw Failure.unavailable
                }
            }
            try check()
            let result: T
            do {
                result = try await step(check)
            } catch {
                try check()
                throw error
            }
            try check()
            return result
        }
    }

    private func exclusive<T: Sendable>(_ step: @escaping @MainActor (Check) async throws -> T) async throws -> T {
        guard !closed, !Task.isCancelled else { throw Failure.unavailable }
        guard !Self.occupied else { throw Failure.busy }
        Self.occupied = true
        defer { Self.occupied = false }

        // Cancelling a bridge task cannot retract an SDK operation. Wait for its
        // actual completion in an independent task, checking the caller before
        // any subsequent dispatch. The cancellation handler may run off actor.
        let cancelled = OSAllocatedUnfairLock(initialState: false)
        return try await withTaskCancellationHandler {
            try await Task { @MainActor in
                @MainActor func live() throws {
                    guard !self.closed, !cancelled.withLock({ $0 }) else { throw Failure.unavailable }
                }
                try live()
                return try await step(live)
            }.value
        } onCancel: {
            cancelled.withLock { $0 = true }
        }
    }
}
