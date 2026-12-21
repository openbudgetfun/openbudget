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
    public let methods: [UInt32] = [0, 1, 2, 3, 4, 5]

    private static let maxRequestBytes = 4096
    private static let maxProducts = 8

    private var busy = false
    private var closed = false

    public init() {}

    public func close() {
        closed = true
    }

    public func invoke(method: UInt32, payload: NativeBuffer) async throws -> Data {
        guard !closed else { throw PluginError.cancelled }
        let request = payload.withUnsafeBytes { Data($0) }
        guard request.count <= Self.maxRequestBytes else { throw PluginError.tooLarge }

        switch method {
        case 0:
            return try encode(StatusReply(canPay: Purchases.canMakePayments()))
        case 1:
            try await configure(decode(ConfigureRequest.self, request))
            return try encode(Empty())
        case 2:
            return try await products(decode(ProductsRequest.self, request))
        case 3:
            return try await exclusive { try await self.purchase(decode(PurchaseRequest.self, request)) }
        case 4:
            return try await exclusive { try await self.restore() }
        case 5:
            do {
                return try encode(customer(try await configured().customerInfo()))
            } catch let error as PluginError {
                throw error
            } catch {
                throw Self.pluginError(error)
            }
        default:
            throw PluginError.unavailable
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
        let found = await configured().products(request.productIds)
        return try encode(ProductsReply(products: found.map(Self.product)))
    }

    private func purchase(_ request: PurchaseRequest) async throws -> Data {
        let purchases = try configured()
        guard let product = await purchases.products([request.productId]).first else {
            throw PluginError.unavailable
        }
        do {
            let result = try await purchases.purchase(product: product)
            if result.userCancelled { throw PluginError.cancelled }
            return try encode(PurchaseReply(outcome: "purchased", customer: customer(result.customerInfo)))
        } catch let error as PluginError {
            throw error
        } catch RevenueCat.ErrorCode.paymentPendingError {
            // Ask to Buy or a slow payment method: the plan arrives when the
            // store approves it, through the same webhook.
            let pending = CustomerReply(activeProducts: [], managementUrl: nil)
            return try encode(PurchaseReply(outcome: "pending", customer: pending))
        } catch {
            throw Self.pluginError(error)
        }
    }

    private func restore() async throws -> Data {
        do {
            return try encode(customer(try await configured().restorePurchases()))
        } catch let error as PluginError {
            throw error
        } catch {
            throw Self.pluginError(error)
        }
    }

    // MARK: helpers

    /// RevenueCat after `configure`; the guest always configures first.
    private func configured() throws -> Purchases {
        guard Purchases.isConfigured else { throw PluginError.unavailable }
        return Purchases.shared
    }

    /// One purchase or restore at a time: the store shows one sheet.
    private func exclusive(_ step: () async throws -> Data) async throws -> Data {
        guard !busy else { throw PluginError.busy }
        busy = true
        defer { busy = false }
        return try await step()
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
