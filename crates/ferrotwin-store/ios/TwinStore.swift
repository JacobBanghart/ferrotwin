// ferrotwin-store on iOS: StoreKit 2. The App Store keeps a transaction until it's finished, and
// tells of it at each launch. StoreKit's types are named in full: the app's own Rust may have a
// Product or a Transaction, in the same Swift module.

import Foundation
import StoreKit
import UIKit

final class TwinStore: StorePlatform, @unchecked Sendable {
    /// Listens for as long as the app runs. Set and read on the main actor.
    @MainActor private static var listening: Task<Void, Never>?

    /// The transactions the app has and hasn't finished, by ID.
    @MainActor private static var unfinished: [String: StoreKit.Transaction] = [:]

    static func install() {
        installStorePlatform(platform: TwinStore())
    }

    func watch(products: [StoreProductQuery]) {
        Task { @MainActor in
            if Self.listening == nil {
                Self.listening = Task.detached {
                    for await result in StoreKit.Transaction.updates { await Self.tell(result) }
                }
            }
            // `updates` tells of these once in a launch; a second `start` asks again.
            for await result in StoreKit.Transaction.unfinished { await Self.tell(result) }
        }
    }

    /// A purchase the store tells of by itself.
    private static func tell(_ result: StoreKit.VerificationResult<StoreKit.Transaction>) async {
        guard case .verified(let transaction) = result else {
            // Not finished: the App Store tells again, and it may be right then.
            NSLog("ferrotwin-store: a purchase with a signature that isn't right: %@", "\(result)")
            return
        }
        // A refund, or a subscription they changed for a better one: nothing to deliver. What they
        // own still is in currentEntitlements.
        if transaction.revocationDate != nil || transaction.isUpgraded {
            await transaction.finish()
            return
        }
        await keep(transaction)
        storePurchased(answers: nil, purchases: [purchase(transaction, result)])
    }

    @MainActor private static func keep(_ transaction: StoreKit.Transaction) {
        unfinished[String(transaction.id)] = transaction
    }

    func products(id: UInt64, products: [StoreProductQuery]) {
        Task {
            do {
                let found = try await StoreKit.Product.products(for: products.map(\.id))
                storeProducts(id: id, products: found.map(Self.product))
            } catch {
                storeFailed(id: id, error: Self.reason(error, product: ""))
            }
        }
    }

    func purchase(id: UInt64, product: StoreProductQuery) {
        Task { @MainActor in
            guard StoreKit.AppStore.canMakePayments else { return storeFailed(id: id, error: .denied) }
            do {
                guard let sold = try await StoreKit.Product.products(for: [product.id]).first else {
                    return storeFailed(id: id, error: .notFound(id: product.id))
                }
                let scenes = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
                let scene = scenes.first { $0.activationState == .foregroundActive } ?? scenes.first
                let result = if let scene { try await sold.purchase(confirmIn: scene) } else { try await sold.purchase() }
                switch result {
                case .success(let result):
                    guard case .verified(let transaction) = result else { return storeFailed(id: id, error: .unverified) }
                    // The subscription they have, when they chose a cheaper one that starts after it.
                    // Not news: `updates` tells of both.
                    guard transaction.productID == product.id else { return storeFailed(id: id, error: .pending) }
                    Self.keep(transaction)
                    storePurchased(answers: id, purchases: [Self.purchase(transaction, result)])
                case .userCancelled: storeFailed(id: id, error: .cancelled)
                case .pending: storeFailed(id: id, error: .pending)
                @unknown default: storeFailed(id: id, error: .failed(message: "\(result)"))
                }
            } catch {
                storeFailed(id: id, error: Self.reason(error, product: product.id))
            }
        }
    }

    func finishPurchase(id: UInt64, purchase: StorePurchase) {
        Task { @MainActor in
            if let transaction = Self.unfinished.removeValue(forKey: purchase.transactionId) {
                await transaction.finish()
            } else {
                // From an earlier launch, kept by the app. None there: finished before.
                for await case .verified(let transaction) in StoreKit.Transaction.unfinished where String(transaction.id) == purchase.transactionId {
                    await transaction.finish()
                }
            }
            storeFinished(id: id)
        }
    }

    func owned(id: UInt64, sync: Bool) {
        Task {
            do {
                if sync { try await StoreKit.AppStore.sync() }
            } catch {
                return storeFailed(id: id, error: Self.reason(error, product: ""))
            }
            var purchases: [StorePurchase] = []
            for await result in StoreKit.Transaction.currentEntitlements {
                guard case .verified(let transaction) = result, transaction.revocationDate == nil, !transaction.isUpgraded else { continue }
                // Apple keeps non-renewing subscriptions here after they end.
                if transaction.productType != .nonRenewable { purchases.append(Self.purchase(transaction, result)) }
            }
            storeOwned(id: id, purchases: purchases)
        }
    }

    private static func kind(_ type: StoreKit.Product.ProductType) -> StoreProductKind {
        switch type {
        case .consumable: return .consumable
        case .autoRenewable: return .subscription
        default: return .nonConsumable
        }
    }

    private static func product(_ product: StoreKit.Product) -> StoreProduct {
        StoreProduct(
            id: product.id, kind: kind(product.type), title: product.displayName, description: product.description,
            price: product.displayPrice, priceMicros: Int64((NSDecimalNumber(decimal: product.price).doubleValue * 1_000_000).rounded()),
            currency: product.priceFormatStyle.currencyCode, period: product.subscription.map { period($0.subscriptionPeriod) })
    }

    private static func period(_ period: StoreKit.Product.SubscriptionPeriod) -> String {
        switch period.unit {
        case .day: return "P\(period.value)D"
        case .week: return "P\(period.value)W"
        case .month: return "P\(period.value)M"
        case .year: return "P\(period.value)Y"
        @unknown default: return "P\(period.value)D"
        }
    }

    private static func purchase(_ transaction: StoreKit.Transaction, _ result: StoreKit.VerificationResult<StoreKit.Transaction>) -> StorePurchase {
        StorePurchase(
            productId: transaction.productID, kind: kind(transaction.productType), transactionId: String(transaction.id),
            proof: result.jwsRepresentation, purchasedAtMs: Int64(transaction.purchaseDate.timeIntervalSince1970 * 1000),
            quantity: UInt32(max(1, transaction.purchasedQuantity)))
    }

    private static func reason(_ error: Error, product: String) -> StoreError {
        switch error {
        case StoreKitError.userCancelled: return .cancelled
        case StoreKitError.networkError(let error): return .network(message: error.localizedDescription)
        case StoreKitError.notAvailableInStorefront, StoreKit.Product.PurchaseError.productUnavailable: return .notFound(id: product)
        case StoreKit.Product.PurchaseError.purchaseNotAllowed: return .denied
        default: return .failed(message: "\(error)")
        }
    }
}
