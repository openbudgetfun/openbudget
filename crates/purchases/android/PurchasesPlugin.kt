package app.openbudget.purchases

import android.app.Activity
import android.content.Context
import com.revenuecat.purchases.CustomerInfo
import com.revenuecat.purchases.PurchaseParams
import com.revenuecat.purchases.Purchases
import com.revenuecat.purchases.PurchasesConfiguration
import com.revenuecat.purchases.PurchasesErrorCode
import com.revenuecat.purchases.PurchasesException
import com.revenuecat.purchases.PurchasesTransactionException
import com.revenuecat.purchases.awaitCustomerInfo
import com.revenuecat.purchases.awaitGetProducts
import com.revenuecat.purchases.awaitLogIn
import com.revenuecat.purchases.awaitPurchase
import com.revenuecat.purchases.awaitRestore
import com.revenuecat.purchases.models.StoreProduct
import dev.leptoskit.bridge.NativePlugin
import dev.leptoskit.bridge.PluginException
import kotlinx.coroutines.suspendCancellableCoroutine
import org.json.JSONArray
import org.json.JSONException
import org.json.JSONObject
import java.nio.ByteBuffer
import kotlin.coroutines.resume

/**
 * Google Play subscriptions through RevenueCat, for the guest's `purchases`
 * plugin. The wire is one small JSON document each way; the table in the
 * crate's `src/lib.rs` is the contract.
 *
 * The account id becomes RevenueCat's app user id before anything is sold,
 * so the server's webhook credits the purchase to that account. Nothing here
 * logs or returns a purchase token: Google Play and RevenueCat keep those.
 */
class PurchasesPlugin(
    private val context: Context,
) : NativePlugin {
    override val name = "purchases"
    override val methods = intArrayOf(STATUS, CONFIGURE, PRODUCTS, PURCHASE, RESTORE, CUSTOMER)

    private var busy = false
    private var closed = false

    override fun close() {
        closed = true
    }

    override suspend fun invoke(
        method: Int,
        payload: ByteBuffer,
    ): ByteArray {
        if (closed) throw PluginException(PluginException.CANCELLED)
        if (payload.remaining() > MAX_REQUEST_BYTES) throw PluginException(PluginException.TOO_LARGE)
        val request = read(payload)
        return try {
            when (method) {
                STATUS -> JSONObject().put("canPay", canPay()).bytes()
                CONFIGURE -> configure(request).let { JSONObject().bytes() }
                PRODUCTS -> products(request)
                PURCHASE -> exclusive { purchase(request) }
                RESTORE -> exclusive { customer(configured().awaitRestore()).bytes() }
                CUSTOMER -> customer(configured().awaitCustomerInfo()).bytes()
                else -> throw PluginException(PluginException.UNAVAILABLE)
            }
        } catch (error: JSONException) {
            throw PluginException(PluginException.INVALID_ARGUMENT, error)
        } catch (error: PurchasesTransactionException) {
            throw if (error.userCancelled) PluginException(PluginException.CANCELLED) else failure(error.code)
        } catch (error: PurchasesException) {
            throw failure(error.code)
        }
    }

    private suspend fun canPay(): Boolean =
        suspendCancellableCoroutine { continuation ->
            Purchases.canMakePayments(context) { canPay -> continuation.resume(canPay) }
        }

    private suspend fun configure(request: JSONObject) {
        val apiKey = request.getString("apiKey")
        val appUserId = request.getString("appUserId")
        if (apiKey.isBlank() || appUserId.isBlank()) throw PluginException(PluginException.INVALID_ARGUMENT)
        if (!Purchases.isConfigured) {
            Purchases.configure(
                PurchasesConfiguration
                    .Builder(context.applicationContext, apiKey)
                    .appUserID(appUserId)
                    .build(),
            )
            return
        }
        // Another account signed in on this phone: switch before selling.
        val purchases = Purchases.sharedInstance
        if (purchases.appUserID != appUserId) purchases.awaitLogIn(appUserId)
    }

    private suspend fun products(request: JSONObject): ByteArray {
        val ids = strings(request.getJSONArray("productIds"))
        if (ids.isEmpty() || ids.size > MAX_PRODUCTS) throw PluginException(PluginException.INVALID_ARGUMENT)
        val found = configured().awaitGetProducts(ids)
        val products = JSONArray()
        for (product in found) products.put(product(product))
        return JSONObject().put("products", products).bytes()
    }

    private suspend fun purchase(request: JSONObject): ByteArray {
        val activity = context as? Activity ?: throw PluginException(PluginException.UNAVAILABLE)
        val productId = request.getString("productId")
        val purchases = configured()
        val product =
            purchases.awaitGetProducts(listOf(productId)).firstOrNull()
                ?: throw PluginException(PluginException.UNAVAILABLE)
        return try {
            val result = purchases.awaitPurchase(PurchaseParams.Builder(activity, product).build())
            JSONObject()
                .put("outcome", "purchased")
                .put("customer", customer(result.customerInfo))
                .bytes()
        } catch (error: PurchasesTransactionException) {
            if (error.code != PurchasesErrorCode.PaymentPendingError) throw error
            // A slow payment method: the plan arrives when Google Play approves
            // it, through the same webhook.
            JSONObject()
                .put("outcome", "pending")
                .put("customer", JSONObject().put("activeProducts", JSONArray()).put("managementUrl", JSONObject.NULL))
                .bytes()
        }
    }

    /** RevenueCat after `configure`; the guest always configures first. */
    private fun configured(): Purchases {
        if (!Purchases.isConfigured) throw PluginException(PluginException.UNAVAILABLE)
        return Purchases.sharedInstance
    }

    /** One purchase or restore at a time: the store shows one sheet. */
    private suspend fun exclusive(step: suspend () -> ByteArray): ByteArray {
        if (busy) throw PluginException(PluginException.BUSY)
        busy = true
        try {
            return step()
        } finally {
            busy = false
        }
    }

    private fun customer(info: CustomerInfo): JSONObject =
        JSONObject()
            .put("activeProducts", JSONArray(info.activeSubscriptions.sorted()))
            .put("managementUrl", info.managementURL?.toString() ?: JSONObject.NULL)

    private fun product(product: StoreProduct): JSONObject =
        JSONObject()
            .put("id", product.id)
            .put("priceMicros", product.price.amountMicros)
            .put("currencyCode", product.price.currencyCode)
            .put("priceText", product.price.formatted)
            .put("period", product.period?.iso8601 ?: JSONObject.NULL)

    private fun failure(code: PurchasesErrorCode): PluginException =
        PluginException(
            when (code) {
                PurchasesErrorCode.PurchaseCancelledError -> PluginException.CANCELLED

                PurchasesErrorCode.PurchaseNotAllowedError,
                PurchasesErrorCode.ProductNotAvailableForPurchaseError,
                -> PluginException.PERMISSION_DENIED

                PurchasesErrorCode.OperationAlreadyInProgressError -> PluginException.BUSY

                else -> PluginException.NATIVE
            },
        )

    private fun read(payload: ByteBuffer): JSONObject {
        val bytes = ByteArray(payload.remaining())
        payload.get(bytes)
        return try {
            JSONObject(String(bytes, Charsets.UTF_8))
        } catch (error: JSONException) {
            throw PluginException(PluginException.INVALID_ARGUMENT, error)
        }
    }

    private fun strings(array: JSONArray): List<String> = List(array.length()) { array.getString(it) }

    private fun JSONObject.bytes(): ByteArray = toString().toByteArray(Charsets.UTF_8)

    companion object {
        private const val STATUS = 0
        private const val CONFIGURE = 1
        private const val PRODUCTS = 2
        private const val PURCHASE = 3
        private const val RESTORE = 4
        private const val CUSTOMER = 5
        private const val MAX_REQUEST_BYTES = 4096
        private const val MAX_PRODUCTS = 8
    }
}
