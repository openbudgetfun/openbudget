import CryptoKit
import Darwin
import Foundation

/// Called only under the process-wide PurchaseSession slot. No SDK identifiers
/// are written to disk. The account digest also scopes the product digest.
struct PendingPurchases: Sendable {
    struct Claim: Sendable, Equatable {
        fileprivate let account: String
        fileprivate let attempt: UUID
        fileprivate let product: String

        var correlation: String {
            attempt.uuidString.lowercased()
        }

        func matches(_ products: Set<String>) -> Bool {
            products.contains { digest("product:\(account)", $0) == product }
        }
    }

    private let directory: @Sendable () throws -> URL
    private let inspectionParent: (@Sendable () throws -> URL)?
    private let syncDirectory: @Sendable (Int32) throws -> Void

    init(
        directory: @escaping @Sendable () throws -> URL,
        syncDirectory: @escaping @Sendable (Int32) throws -> Void = { fd in
            guard fsync(fd) == 0 else { throw PurchaseSession.Failure.unavailable }
        },
        inspectionParent: (@Sendable () throws -> URL)? = nil
    ) {
        self.directory = directory
        self.inspectionParent = inspectionParent
        self.syncDirectory = syncDirectory
    }

    static let application = PendingPurchases(directory: {
        let manager = FileManager.default
        let support = try manager.url(
            for: .applicationSupportDirectory, in: .userDomainMask, appropriateFor: nil, create: true
        )
        var root = support.appendingPathComponent("PendingPurchases", isDirectory: true)
        try manager.createDirectory(at: root, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
        guard try root.resourceValues(forKeys: [.isSymbolicLinkKey]).isSymbolicLink == false else {
            throw PurchaseSession.Failure.unavailable
        }
        var flags = URLResourceValues()
        flags.isExcludedFromBackup = true
        try root.setResourceValues(flags)
        guard try root.resourceValues(forKeys: [.isExcludedFromBackupKey]).isExcludedFromBackup == true else {
            throw PurchaseSession.Failure.unavailable
        }
        // Persist the directory entry as well as the claim inside it.
        let parent = open(support.path, O_RDONLY | O_DIRECTORY | O_NOFOLLOW | O_CLOEXEC)
        guard parent >= 0 else { throw PurchaseSession.Failure.unavailable }
        defer { Darwin.close(parent) }
        guard fsync(parent) == 0 else { throw PurchaseSession.Failure.unavailable }
        return root
    }, inspectionParent: {
        // A cold check must not create the directory or change backup attributes.
        try FileManager.default.url(
            for: .applicationSupportDirectory, in: .userDomainMask, appropriateFor: nil, create: false
        )
    })

    private static func digest(_ domain: String, _ value: String) -> String {
        SHA256.hash(data: Data("openbudget.purchase.v1:\(domain)\0\(value)".utf8))
            .map { String(format: "%02x", $0) }.joined()
    }

    private func openDirectory(_ url: URL) throws -> Int32 {
        guard url.isFileURL else { throw PurchaseSession.Failure.unavailable }
        let fd = open(url.path, O_RDONLY | O_DIRECTORY | O_NOFOLLOW | O_CLOEXEC)
        guard fd >= 0 else { throw PurchaseSession.Failure.unavailable }
        return fd
    }

    private func withDirectory<T>(_ step: (Int32) throws -> T) throws -> T {
        let fd = try openDirectory(directory())
        defer { Darwin.close(fd) }
        return try step(fd)
    }

    private func openForInspection() throws -> Int32? {
        guard let inspectionParent else { return try openDirectory(directory()) }
        // Application Support itself may not exist on first launch. Start
        // at its trusted parent and reject links at either optional level.
        let support = try inspectionParent()
        let library = try openDirectory(support.deletingLastPathComponent())
        defer { Darwin.close(library) }
        let flags = O_RDONLY | O_DIRECTORY | O_NOFOLLOW | O_CLOEXEC
        let parent = openat(library, support.lastPathComponent, flags)
        if parent < 0, errno == ENOENT {
            return nil
        }
        guard parent >= 0 else { throw PurchaseSession.Failure.unavailable }
        defer { Darwin.close(parent) }
        let fd = openat(parent, "PendingPurchases", flags)
        if fd < 0, errno == ENOENT {
            return nil
        }
        guard fd >= 0 else { throw PurchaseSession.Failure.unavailable }
        return fd
    }

    func hasPendingPurchases() async throws -> Bool {
        guard let fd = try openForInspection() else { return false }
        guard let entries = fdopendir(fd) else {
            Darwin.close(fd)
            throw PurchaseSession.Failure.unavailable
        }
        defer { closedir(entries) }
        var found = false
        while true {
            errno = 0
            guard let entry = readdir(entries) else {
                guard errno == 0 else { throw PurchaseSession.Failure.unavailable }
                return found
            }
            let count = Int(entry.pointee.d_namlen)
            let name = withUnsafeBytes(of: &entry.pointee.d_name) {
                String(decoding: $0.prefix(count), as: UTF8.self)
            }
            if name == "." || name == ".." {
                continue
            }
            let account = String(name.suffix(64))
            guard name == "purchase-v1-\(account)", account.utf8.count == 64,
                  account.utf8.allSatisfy({ (48 ... 57).contains($0) || (97 ... 102).contains($0) }),
                  try read(dirfd(entries), account) != nil else { throw PurchaseSession.Failure.unavailable }
            found = true
        }
    }

    private func read(_ fd: Int32, _ account: String) throws -> Claim? {
        let file = openat(fd, "purchase-v1-\(account)", O_RDONLY | O_NOFOLLOW | O_NONBLOCK | O_CLOEXEC)
        if file < 0 {
            if errno == ENOENT {
                return nil
            }
            throw PurchaseSession.Failure.unavailable
        }
        defer { Darwin.close(file) }
        var info = stat()
        var data = [UInt8](repeating: 0, count: 101)
        guard fstat(file, &info) == 0, info.st_mode & S_IFMT == S_IFREG,
              info.st_size == data.count, Darwin.read(file, &data, data.count) == data.count
        else {
            throw PurchaseSession.Failure.unavailable
        }
        let text = String(decoding: data, as: UTF8.self)
        let product = String(text.suffix(64))
        guard let attempt = UUID(uuidString: String(text.prefix(36))),
              attempt.uuid.6 >> 4 == 4, attempt.uuid.8 >> 6 == 2,
              product.utf8.allSatisfy({ (48 ... 57).contains($0) || (97 ... 102).contains($0) }),
              text == "\(attempt.uuidString):\(product)" else { throw PurchaseSession.Failure.unavailable }
        return Claim(account: account, attempt: attempt, product: product)
    }

    func pending(_ user: String) async throws -> Claim? {
        try withDirectory { try read($0, Self.digest("account", user)) }
    }

    func reserve(_ user: String, _ product: String) async throws -> Claim {
        guard !user.isEmpty, !product.isEmpty else { throw PurchaseSession.Failure.unavailable }
        let account = Self.digest("account", user)
        let claim = Claim(account: account, attempt: UUID(), product: Self.digest("product:\(account)", product))
        return try withDirectory { fd in
            // Even a partial file blocks the next purchase. Never truncate it.
            let file = openat(fd, "purchase-v1-\(account)", O_WRONLY | O_CREAT | O_EXCL | O_CLOEXEC, 0o600)
            guard file >= 0 else {
                if errno == EEXIST {
                    throw PurchaseSession.Failure.busy
                }
                throw PurchaseSession.Failure.unavailable
            }
            defer { Darwin.close(file) }
            let bytes = Array("\(claim.attempt.uuidString):\(claim.product)".utf8)
            guard Darwin.write(file, bytes, bytes.count) == bytes.count, fsync(file) == 0 else {
                throw PurchaseSession.Failure.unavailable
            }
            try syncDirectory(fd)
            guard try read(fd, account) == claim else { throw PurchaseSession.Failure.unavailable }
            return claim
        }
    }

    func settle(_ claim: Claim) async throws {
        try withDirectory { fd in
            guard try read(fd, claim.account) == claim, unlinkat(fd, "purchase-v1-\(claim.account)", 0) == 0 else {
                throw PurchaseSession.Failure.unavailable
            }
            try syncDirectory(fd)
        }
    }
}
