import Foundation
import LeptosKitBridge
import RevenueCat

/// App Store subscriptions through RevenueCat, for the guest's `purchases`
/// plugin. The wire is one small JSON document each way; the table in the
/// crate's `src/lib.rs` is the contract.
///
/// The account id becomes RevenueCat's app user id before anything is sold,
/// so the server's webhook credits the purchase to that account. Nothing
/// here logs or returns a receipt: the store and RevenueCat keep those.
@MainActor
public final class PurchasesPlugin: NativePlugin {
    public let name = "purchases"
    public let methods: [UInt32] = [0, 1, 2, 3, 4, 5, 6, 7]

    private static let maxRequestBytes = 4096
    private static let maxProducts = 8

    private let session = PurchaseSession(claims: .application) {
        Purchases.isConfigured ? Purchases.shared.appUserID : nil
    }

    public init() {}

    public func close() {
        session.close()
    }

    public func invoke(method: UInt32, payload: NativeBuffer) async throws -> Data {
        let request = payload.withUnsafeBytes { Data($0) }
        guard request.count <= Self.maxRequestBytes else { throw PluginError.tooLarge }

        do {
            switch method {
            case 0:
                let canPay = try await session.status { Purchases.canMakePayments() }
                return try encode(StatusReply(canPay: canPay))
            case 1:
                try await session.configure {
                    let input = try self.decode(ConfigureRequest.self, request)
                    try await self.configure(input)
                    return input.appUserId
                }
                return try encode(Empty())
            case 2:
                return try await session.withAccount {
                    try await self.products(self.decode(ProductsRequest.self, request))
                }
            case 3:
                let input = try decode(PurchaseRequest.self, request)
                return try await session.purchase(
                    lookup: {
                        let found = try await self.configured().products([input.productId])
                        guard let product = found.first(where: { $0.productIdentifier == input.productId }) else {
                            throw PluginError.unavailable
                        }
                        return product
                    },
                    identifier: { $0.productIdentifier },
                    refused: { error in
                        switch (error as? PluginError) ?? Self.pluginError(error) {
                        case .cancelled, .permissionDenied: true
                        default: false
                        }
                    },
                    dispatch: { product in try await self.purchase(product) }
                )
            case 4, 5:
                return try await session.customer { fresh in
                    let purchases = try self.configured()
                    let info: CustomerInfo
                    if method == 4 {
                        info = try await purchases.restorePurchases()
                    } else if fresh {
                        info = try await purchases.customerInfo(fetchPolicy: .fetchCurrent)
                    } else {
                        info = try await purchases.customerInfo()
                    }
                    return try (self.encode(self.customer(info)), info.originalAppUserId, Self.evidence(info))
                }
            case 6:
                let input = try decode(ReconcileRequest.self, request)
                let result = try await session.reconcile(user: input.appUserId, expected: input.expectedAttempt) {
                    let info = try await self.configured().customerInfo(fetchPolicy: .fetchCurrent)
                    return (info.originalAppUserId, Self.evidence(info))
                }
                return try encode(result)
            case 7:
                guard request == Data("{}".utf8) else { throw PluginError.invalidArgument }
                return try encode(await session.hasPendingPurchases())
            default:
                throw PluginError.unavailable
            }
        } catch PurchaseSession.Failure.busy {
            throw PluginError.busy
        } catch PurchaseSession.Failure.unavailable {
            throw PluginError.unavailable
        } catch let error as PluginError {
            throw error
        } catch {
            throw Self.pluginError(error)
        }
    }

    // MARK: steps

    private func configure(_ request: ConfigureRequest) async throws {
        guard !request.apiKey.isEmpty, !request.appUserId.isEmpty else {
            throw PluginError.invalidArgument
        }
        if !Purchases.isConfigured {
            Purchases.configure(withAPIKey: request.apiKey, appUserID: request.appUserId)
            return
        }
        // Another account signed in on this phone: switch before selling.
        if Purchases.shared.appUserID != request.appUserId {
            do {
                _ = try await Purchases.shared.logIn(request.appUserId)
            } catch {
                throw PluginError.native
            }
        }
    }

    private func products(_ request: ProductsRequest) async throws -> Data {
        guard !request.productIds.isEmpty, request.productIds.count <= Self.maxProducts else {
            throw PluginError.invalidArgument
        }
        let found = try await configured().products(request.productIds)
        return try encode(ProductsReply(products: found.map(Self.product)))
    }

    private func purchase(_ product: StoreProduct) async throws -> Data {
        let purchases = try configured()
        do {
            let result = try await purchases.purchase(product: product)
            if result.userCancelled {
                throw PluginError.cancelled
            }
            return try encode(PurchaseReply(outcome: "purchased", customer: customer(result.customerInfo)))
        } catch RevenueCat.ErrorCode.paymentPendingError {
            // Ask to Buy or a slow payment method: the plan arrives when the
            // store approves it, through the same webhook.
            let pending = CustomerReply(activeProducts: [], managementUrl: nil)
            return try encode(PurchaseReply(outcome: "pending", customer: pending))
        }
    }

    // MARK: helpers

    /// RevenueCat after `configure`; the guest always configures first.
    private func configured() throws -> Purchases {
        guard Purchases.isConfigured else { throw PluginError.unavailable }
        return Purchases.shared
    }

    /// Offline grants and failed verification cannot settle a claim.
    private static func evidence(_ info: CustomerInfo) -> Set<String> {
        switch info.entitlements.verification {
        case .notRequested, .verified: info.activeSubscriptions
        default: []
        }
    }

    private func customer(_ info: CustomerInfo) -> CustomerReply {
        CustomerReply(
            activeProducts: info.activeSubscriptions.sorted(),
            managementUrl: info.managementURL?.absoluteString
        )
    }

    private static func product(_ product: StoreProduct) -> ProductReply {
        // Decimal to millionths without passing through a binary float.
        var micros = product.priceDecimalNumber.multiplying(byPowerOf10: 6).decimalValue
        var rounded = Decimal()
        NSDecimalRound(&rounded, &micros, 0, .plain)
        return ProductReply(
            id: product.productIdentifier,
            priceMicros: NSDecimalNumber(decimal: rounded).int64Value,
            currencyCode: product.currencyCode ?? "",
            priceText: product.localizedPriceString,
            period: product.subscriptionPeriod.map(Self.iso8601)
        )
    }

    private static func iso8601(_ period: SubscriptionPeriod) -> String {
        switch period.unit {
        case .day: return "P\(period.value)D"
        case .week: return "P\(period.value)W"
        case .month: return "P\(period.value)M"
        case .year: return "P\(period.value)Y"
        @unknown default: return "P\(period.value)M"
        }
    }

    private static func pluginError(_ error: Error) -> PluginError {
        guard let code = error as? RevenueCat.ErrorCode else { return .native }
        switch code {
        case .purchaseCancelledError: return .cancelled
        case .purchaseNotAllowedError, .productNotAvailableForPurchaseError: return .permissionDenied
        case .operationAlreadyInProgressForProductError: return .busy
        default: return .native
        }
    }

    private func decode<T: Decodable>(_ type: T.Type, _ data: Data) throws -> T {
        do {
            return try JSONDecoder().decode(type, from: data)
        } catch {
            throw PluginError.invalidArgument
        }
    }

    private func encode<T: Encodable>(_ value: T) throws -> Data {
        do {
            return try JSONEncoder().encode(value)
        } catch {
            throw PluginError.native
        }
    }
}

private struct Empty: Codable {}

private struct StatusReply: Encodable {
    let canPay: Bool
}

private struct ConfigureRequest: Decodable {
    let apiKey: String
    let appUserId: String
}

private struct ProductsRequest: Decodable {
    let productIds: [String]
}

private struct PurchaseRequest: Decodable {
    let productId: String
}

private struct ReconcileRequest: Decodable {
    let appUserId: String
    let expectedAttempt: String?
}

private struct ProductReply: Encodable {
    let id: String
    let priceMicros: Int64
    let currencyCode: String
    let priceText: String
    let period: String?
}

private struct ProductsReply: Encodable {
    let products: [ProductReply]
}

private struct CustomerReply: Encodable {
    let activeProducts: [String]
    let managementUrl: String?
}

private struct PurchaseReply: Encodable {
    let outcome: String
    let customer: CustomerReply
}
