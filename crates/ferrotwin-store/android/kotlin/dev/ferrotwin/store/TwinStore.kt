package dev.ferrotwin.store

import android.app.Activity
import android.app.Application
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.util.Log
import com.android.billingclient.api.AcknowledgePurchaseParams
import com.android.billingclient.api.BillingClient
import com.android.billingclient.api.BillingClient.BillingResponseCode
import com.android.billingclient.api.BillingClient.ProductType
import com.android.billingclient.api.BillingClientStateListener
import com.android.billingclient.api.BillingFlowParams
import com.android.billingclient.api.BillingResult
import com.android.billingclient.api.ConsumeParams
import com.android.billingclient.api.PendingPurchasesParams
import com.android.billingclient.api.ProductDetails
import com.android.billingclient.api.Purchase
import com.android.billingclient.api.QueryProductDetailsParams
import com.android.billingclient.api.QueryPurchasesParams
import dev.ferrotwin.runtime.TwinRuntime
import uniffi.ferrotwin_store.StoreError
import uniffi.ferrotwin_store.StorePlatform
import uniffi.ferrotwin_store.StoreProduct
import uniffi.ferrotwin_store.StoreProductKind
import uniffi.ferrotwin_store.StoreProductQuery
import uniffi.ferrotwin_store.StorePurchase
import uniffi.ferrotwin_store.installStorePlatform
import uniffi.ferrotwin_store.storeFailed
import uniffi.ferrotwin_store.storeFinished
import uniffi.ferrotwin_store.storeOwned
import uniffi.ferrotwin_store.storeProducts
import uniffi.ferrotwin_store.storePurchased

/**
 * ferrotwin-store on Android: Google Play Billing. One client for the process, connected at the
 * first thing asked. Everything here is on the main thread; Google's answers come on its own and
 * are posted.
 *
 * Google keeps a purchase that isn't finished (consumed, or acknowledged) and says so when asked:
 * at `start`, and each time the app comes back, as one may have been paid for meanwhile.
 */
object TwinStore {
    private const val TAG = "ferrotwin-store"
    private val main = Handler(Looper.getMainLooper())
    private lateinit var client: BillingClient

    /** What waits for the connection, and is told if there's none. Null: not connecting. */
    private var connecting: MutableList<(BillingResult?) -> Unit>? = null

    /** The app called `start`. */
    private var watching = false

    /** What it sells that's used up: acknowledged by the app's server or not, unfinished until it's consumed. */
    private var consumables = emptySet<String>()

    /** The purchase whose sheet is up. */
    private class Buying(val id: ULong, val product: String)
    private var buying: Buying? = null

    fun install(application: Application) {
        client = BillingClient.newBuilder(application)
            .setListener { result, purchases -> main.post { bought(result, purchases.orEmpty()) } }
            .enablePendingPurchases(PendingPurchasesParams.newBuilder().enableOneTimeProducts().enablePrepaidPlans().build())
            // Not enableAutoServiceReconnection: with it isReady is always true, a call blocks its thread
            // until Google Play is there, and a phone without it says "disconnected". `connected` asks.
            .build()
        application.registerActivityLifecycleCallbacks(object : Application.ActivityLifecycleCallbacks {
            // Google's sheet runs under an activity of its library's, in this process.
            private fun Activity.isGoogles() = javaClass.name.startsWith("com.android.billingclient.")

            override fun onActivityResumed(activity: Activity) {
                if (activity.isGoogles()) return
                if (watching) handOver()
                buying?.let { giveUpIfGone(it, activity) }
            }

            override fun onActivityPaused(activity: Activity) {
                if (!activity.isGoogles()) main.removeCallbacksAndMessages(looks)
            }

            override fun onActivityCreated(activity: Activity, state: Bundle?) {}
            override fun onActivityStarted(activity: Activity) {}
            override fun onActivityStopped(activity: Activity) {}
            override fun onActivitySaveInstanceState(activity: Activity, state: Bundle) {}
            override fun onActivityDestroyed(activity: Activity) {}
        })
        installStorePlatform(Adapter)
    }

    /** [giveUpIfGone]'s look, on [main]. */
    private val looks = Any()

    /**
     * [activity] is in front again, and [asked]'s sheet, an activity of Google's over it, has said
     * nothing: its answer is on its way, or it was lost with the sheet, which would refuse every later
     * purchase. What was paid for comes by itself.
     */
    private fun giveUpIfGone(asked: Buying, activity: Activity) {
        main.removeCallbacksAndMessages(looks)
        main.postAtTime({
            if (buying !== asked) return@postAtTime
            if (!activity.hasWindowFocus()) return@postAtTime giveUpIfGone(asked, activity)
            buying = null
            storeFailed(asked.id, StoreError.Cancelled)
            handOver()
        }, looks, SystemClock.uptimeMillis() + 5000)
    }

    /** [then] with the store there (null), or with why it isn't. */
    private fun connected(then: (BillingResult?) -> Unit) {
        if (client.isReady) return then(null)
        connecting?.let { it += then; return }
        val mine = mutableListOf(then)
        connecting = mine
        fun done(problem: BillingResult?) {
            // Told already, or a later connection's.
            if (connecting !== mine) return
            connecting = null
            mine.forEach { it(problem) }
        }
        client.startConnection(object : BillingClientStateListener {
            override fun onBillingSetupFinished(result: BillingResult) {
                main.post { done(result.takeIf { it.responseCode != BillingResponseCode.OK }) }
            }

            // Google Play went away. Before the setup finished (it was updating itself), this is all
            // that's said of it. The next thing asked connects again.
            override fun onBillingServiceDisconnected() {
                main.post { done(problem(BillingResponseCode.SERVICE_DISCONNECTED, "Google Play went away")) }
            }
        })
    }

    /** The sheet's end, or a purchase that was pending and is paid. */
    private fun bought(result: BillingResult, purchases: List<Purchase>) {
        val asked = buying
        if (result.responseCode != BillingResponseCode.OK) {
            buying = null
            asked?.let { storeFailed(it.id, reason(result, it.product)) }
            // Theirs already: perhaps because it was never finished.
            if (result.responseCode == BillingResponseCode.ITEM_ALREADY_OWNED) handOver()
            return
        }
        val mine = purchases.filter { bought -> asked != null && bought.productsList.any { it.productId == asked.product } }
        // Only of other products, this is news from elsewhere, and the sheet is up still.
        val over = asked != null && (mine.isNotEmpty() || purchases.isEmpty())
        if (over) buying = null
        storePurchased(asked?.id?.takeIf { over }, purchases.flatMap(::paid))
        if (asked == null || !over) return
        // Dropped if the purchase was the answer.
        storeFailed(asked.id, if (mine.any { it.purchaseState == Purchase.PurchaseState.PENDING }) StoreError.Pending else StoreError.Failed("Google Play said OK, and gave no purchase"))
    }

    /** Every purchase that's paid for and not finished, to the app: it knows the ones it has had. */
    private fun handOver() = purchases { problem, purchases ->
        if (problem != null) Log.i(TAG, "no look for unfinished purchases: ${problem.debugMessage} (${problem.responseCode})")
        // What came before the problem counts.
        val unfinished = purchases.filter { bought -> !bought.isAcknowledged || bought.productsList.any { it.productId in consumables } }
        storePurchased(null, unfinished.flatMap(::paid))
    }

    /** Everything the account has bought here and not used up, and what went wrong asking. */
    private fun purchases(then: (BillingResult?, List<Purchase>) -> Unit) = connected { problem ->
        if (problem != null) return@connected then(problem, emptyList())
        fun ask(type: String, next: (BillingResult?, List<Purchase>) -> Unit) =
            client.queryPurchasesAsync(QueryPurchasesParams.newBuilder().setProductType(type).build()) { result, found ->
                main.post { next(result.takeIf { it.responseCode != BillingResponseCode.OK }, found) }
            }
        ask(ProductType.INAPP) { first, once ->
            // A Play Store that knows no subscriptions still sells the rest.
            ask(ProductType.SUBS) { second, subscriptions ->
                then(first ?: second?.takeIf { it.responseCode != BillingResponseCode.FEATURE_NOT_SUPPORTED }, once + subscriptions)
            }
        }
    }

    /** Google's products for [asked], and what went wrong. */
    private fun details(asked: List<StoreProductQuery>, then: (BillingResult?, List<ProductDetails>) -> Unit) = connected { problem ->
        if (problem != null) return@connected then(problem, emptyList())
        // One type in a query.
        val queries = asked.groupBy { type(it.kind) }.toList()
        fun ask(at: Int, found: List<ProductDetails>) {
            val (type, products) = queries.getOrNull(at) ?: return then(null, found)
            val list = products.map { QueryProductDetailsParams.Product.newBuilder().setProductId(it.id).setProductType(type).build() }
            client.queryProductDetailsAsync(QueryProductDetailsParams.newBuilder().setProductList(list).build()) { result, answer ->
                main.post {
                    answer.unfetchedProductList.forEach { Log.i(TAG, "no ${it.productId} (${it.productType}): status ${it.statusCode}") }
                    if (result.responseCode == BillingResponseCode.OK) ask(at + 1, found + answer.productDetailsList) else then(result, found)
                }
            }
        }
        ask(0, emptyList())
    }

    private fun type(kind: StoreProductKind) = if (kind == StoreProductKind.SUBSCRIPTION) ProductType.SUBS else ProductType.INAPP

    /** A subscription's base plan (not an offer on it), or null for one that has none. */
    private fun plan(details: ProductDetails) = details.subscriptionOfferDetails.orEmpty().let { plans -> plans.firstOrNull { it.offerId == null } ?: plans.firstOrNull() }

    /** A one-time product's own price and terms, not an offer's or a rental's, if it has them. */
    private fun once(details: ProductDetails) = details.oneTimePurchaseOfferDetailsList.orEmpty().let { ways ->
        ways.firstOrNull { it.offerId == null && it.rentalDetails == null } ?: ways.firstOrNull() ?: details.oneTimePurchaseOfferDetails
    }

    private fun product(details: ProductDetails): StoreProduct? {
        fun made(kind: StoreProductKind, price: String, micros: Long, currency: String, period: String?) =
            // `name`: the title without the app's name after it.
            StoreProduct(details.productId, kind, details.name, details.description.trim(), price, micros, currency, period)
        if (details.productType == ProductType.SUBS) {
            // The last phase is the one that goes on.
            val phase = plan(details)?.pricingPhases?.pricingPhaseList?.lastOrNull() ?: return null
            return made(StoreProductKind.SUBSCRIPTION, phase.formattedPrice, phase.priceAmountMicros, phase.priceCurrencyCode, phase.billingPeriod)
        }
        val offer = once(details) ?: return null
        return made(StoreProductKind.NON_CONSUMABLE, offer.formattedPrice, offer.priceAmountMicros, offer.priceCurrencyCode, null)
    }

    /** [purchase] for the app, once for each product in it; none while it isn't paid for. */
    private fun paid(purchase: Purchase): List<StorePurchase> {
        if (purchase.purchaseState != Purchase.PurchaseState.PURCHASED || purchase.isSuspended) return emptyList()
        // The app's list says what each is.
        return purchase.productsList.map {
            StorePurchase(it.productId, StoreProductKind.NON_CONSUMABLE, purchase.orderId.orEmpty(), purchase.purchaseToken, purchase.purchaseTime, it.quantity.coerceAtLeast(1).toUInt())
        }
    }

    private fun problem(code: Int, message: String) = BillingResult.newBuilder().setResponseCode(code).setDebugMessage(message).build()

    private fun reason(result: BillingResult, product: String = ""): StoreError {
        val said = "${result.debugMessage} (${result.responseCode})"
        return when (result.responseCode) {
            BillingResponseCode.USER_CANCELED -> StoreError.Cancelled
            BillingResponseCode.BILLING_UNAVAILABLE, BillingResponseCode.FEATURE_NOT_SUPPORTED -> StoreError.Unavailable
            BillingResponseCode.ITEM_UNAVAILABLE -> StoreError.NotFound(product)
            BillingResponseCode.ITEM_ALREADY_OWNED -> StoreError.AlreadyOwned
            BillingResponseCode.NETWORK_ERROR, BillingResponseCode.SERVICE_UNAVAILABLE, BillingResponseCode.SERVICE_DISCONNECTED -> StoreError.Network(said)
            else -> StoreError.Failed(said)
        }
    }

    private object Adapter : StorePlatform {
        override fun watch(products: List<StoreProductQuery>) {
            main.post {
                consumables = products.filter { it.kind == StoreProductKind.CONSUMABLE }.map { it.id }.toSet()
                watching = true
                handOver()
            }
        }

        override fun products(id: ULong, products: List<StoreProductQuery>) {
            main.post {
                details(products) { problem, found ->
                    if (problem != null) storeFailed(id, reason(problem)) else storeProducts(id, found.mapNotNull(::product))
                }
            }
        }

        override fun purchase(id: ULong, product: StoreProductQuery) {
            main.post {
                // Asked again each time: what Google said of a product goes stale.
                details(listOf(product)) { problem, found ->
                    val details = found.firstOrNull()
                    val activity = TwinRuntime.activity?.takeUnless { it.isFinishing || it.isDestroyed }
                    when {
                        problem != null -> storeFailed(id, reason(problem, product.id))
                        details == null -> storeFailed(id, StoreError.NotFound(product.id))
                        activity == null -> storeFailed(id, StoreError.Cancelled)
                        else -> show(Buying(id, product.id), details, activity)
                    }
                }
            }
        }

        private fun show(asked: Buying, details: ProductDetails, activity: Activity) {
            // Its price was shown, so it has one of these.
            val token = if (details.productType == ProductType.SUBS) plan(details)?.offerToken else once(details)?.offerToken
            if (token.isNullOrEmpty() && details.productType == ProductType.SUBS) return storeFailed(asked.id, StoreError.NotFound(asked.product))
            buying = asked
            val shown = runCatching {
                val what = BillingFlowParams.ProductDetailsParams.newBuilder().setProductDetails(details)
                if (!token.isNullOrEmpty()) what.setOfferToken(token)
                client.launchBillingFlow(activity, BillingFlowParams.newBuilder().setProductDetailsParamsList(listOf(what.build())).build())
            }.getOrElse { problem(BillingResponseCode.ERROR, "$it") }
            // The listener is told of these too, a moment later. Answered here first, that would end the
            // next purchase in place of this one.
            if (shown.responseCode != BillingResponseCode.OK) main.postDelayed({ if (buying === asked) bought(shown, emptyList()) }, 1000)
        }

        override fun finishPurchase(id: ULong, purchase: StorePurchase) {
            main.post {
                connected { problem ->
                    fun failed(result: BillingResult) = storeFailed(id, when (result.responseCode) {
                        // Consumed by an earlier try, or refunded: Rust knows which.
                        BillingResponseCode.ITEM_NOT_OWNED -> StoreError.NotFound(purchase.productId)
                        else -> reason(result, purchase.productId)
                    })
                    when {
                        problem != null -> failed(problem)
                        purchase.kind == StoreProductKind.CONSUMABLE ->
                            client.consumeAsync(ConsumeParams.newBuilder().setPurchaseToken(purchase.proof).build()) { result, _ ->
                                if (result.responseCode == BillingResponseCode.OK) storeFinished(id) else failed(result)
                            }
                        else ->
                            client.acknowledgePurchase(AcknowledgePurchaseParams.newBuilder().setPurchaseToken(purchase.proof).build()) { result ->
                                if (result.responseCode == BillingResponseCode.OK) return@acknowledgePurchase storeFinished(id)
                                // Acknowledging it a second time is an error too: by an earlier try, or the app's server.
                                main.post {
                                    purchases { _, found ->
                                        if (found.any { it.purchaseToken == purchase.proof && it.isAcknowledged }) storeFinished(id) else failed(result)
                                    }
                                }
                            }
                    }
                }
            }
        }

        override fun owned(id: ULong, sync: Boolean) {
            main.post {
                purchases { problem, found ->
                    if (problem != null) storeFailed(id, reason(problem)) else storeOwned(id, found.flatMap(::paid))
                }
            }
        }
    }
}
