package app.openbudget.purchases

import android.app.Activity
import android.content.Context
import android.system.ErrnoException
import android.system.Os
import android.system.OsConstants
import com.revenuecat.purchases.CacheFetchPolicy
import com.revenuecat.purchases.CustomerInfo
import com.revenuecat.purchases.PurchaseParams
import com.revenuecat.purchases.Purchases
import com.revenuecat.purchases.PurchasesConfiguration
import com.revenuecat.purchases.PurchasesErrorCode
import com.revenuecat.purchases.PurchasesException
import com.revenuecat.purchases.PurchasesTransactionException
import com.revenuecat.purchases.VerificationResult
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
import java.io.IOException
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
    override val methods = intArrayOf(STATUS, CONFIGURE, PRODUCTS, PURCHASE, RESTORE, CUSTOMER, RECONCILE, HAS_PENDING_PURCHASES)

    private val claims =
        PendingPurchases(
            directory = { context.noBackupFilesDir?.toPath() ?: throw IOException() },
            syncDirectory = { directory ->
                try {
                    val flags = OsConstants.O_RDONLY or OsConstants.O_NOFOLLOW or OsConstants.O_NONBLOCK
                    val fd = Os.open(directory.toString(), flags, 0)
                    try {
                        if (!OsConstants.S_ISDIR(Os.fstat(fd).st_mode)) throw IOException()
                        Os.fsync(fd)
                    } finally {
                        Os.close(fd)
                    }
                } catch (_: ErrnoException) {
                    throw IOException()
                }
            },
        )
    private val session = PurchaseSession(claims) { if (Purchases.isConfigured) Purchases.sharedInstance.appUserID else null }

    override fun close() {
        session.close()
    }

    override suspend fun invoke(
        method: Int,
        payload: ByteBuffer,
    ): ByteArray {
        if (payload.remaining() > MAX_REQUEST_BYTES) throw PluginException(PluginException.TOO_LARGE)
        if (method == HAS_PENDING_PURCHASES && payload != ByteBuffer.wrap("{}".toByteArray())) {
            throw PluginException(PluginException.INVALID_ARGUMENT)
        }
        val request = read(payload)
        return try {
            when (method) {
                STATUS -> JSONObject().put("canPay", session.status { canPay() }).bytes()
                CONFIGURE -> session.configure { configure(request) }.let { JSONObject().bytes() }
                PRODUCTS -> session.withAccount { products(request) }
                PURCHASE -> purchase(request)
                RESTORE, CUSTOMER -> readCustomer(restore = method == RESTORE)
                RECONCILE -> reconcile(request)
                HAS_PENDING_PURCHASES -> session.hasPendingPurchases().toString().toByteArray()
                else -> throw PluginException(PluginException.UNAVAILABLE)
            }
        } catch (_: PurchaseSession.Busy) {
            throw PluginException(PluginException.BUSY)
        } catch (_: PurchaseSession.Unavailable) {
            throw PluginException(PluginException.UNAVAILABLE)
        } catch (_: SecurityException) {
            throw PluginException(PluginException.UNAVAILABLE)
        } catch (_: JSONException) {
            throw PluginException(PluginException.INVALID_ARGUMENT)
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

    private suspend fun configure(request: JSONObject): String {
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
            return appUserId
        }
        // Another account signed in on this phone: switch before selling.
        val purchases = Purchases.sharedInstance
        if (purchases.appUserID != appUserId) purchases.awaitLogIn(appUserId)
        return appUserId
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
        return try {
            val result =
                session.purchase(
                    lookup = {
                        // A bare Play subscription ID can resolve to product:base-plan.
                        configured().awaitGetProducts(listOf(productId)).firstOrNull {
                            it.id == productId || it.id.substringBefore(':') == productId
                        } ?: throw PluginException(PluginException.UNAVAILABLE)
                    },
                    identifier = { it.id },
                    refused = ::definitiveRefusal,
                    dispatch = { product ->
                        if (activity.isFinishing || activity.isDestroyed) throw PurchaseSession.Unavailable()
                        configured().awaitPurchase(PurchaseParams.Builder(activity, product).build())
                    },
                )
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

    private fun definitiveRefusal(error: Exception): Boolean {
        // Only the pre-dispatch activity check throws this local error.
        if (error is PurchaseSession.Unavailable) return true
        if (error !is PurchasesTransactionException || error.code == PurchasesErrorCode.PaymentPendingError) return false
        return error.userCancelled || error.code == PurchasesErrorCode.PurchaseCancelledError ||
            error.code == PurchasesErrorCode.PurchaseNotAllowedError ||
            error.code == PurchasesErrorCode.ProductNotAvailableForPurchaseError
    }

    private suspend fun readCustomer(restore: Boolean): ByteArray {
        val info =
            session.customer(
                read = { fresh ->
                    val purchases = configured()
                    when {
                        restore -> purchases.awaitRestore()
                        fresh -> purchases.awaitCustomerInfo(CacheFetchPolicy.FETCH_CURRENT)
                        else -> purchases.awaitCustomerInfo()
                    }
                },
                originalUser = { it.originalAppUserId },
                active = ::evidence,
            )
        return customer(info).bytes()
    }

    // Offline grants and failed verification are never proof of settlement.
    private fun evidence(customer: CustomerInfo): Set<String> =
        when (customer.entitlements.verification) {
            VerificationResult.NOT_REQUESTED, VerificationResult.VERIFIED -> customer.activeSubscriptions
            else -> emptySet()
        }

    private suspend fun reconcile(request: JSONObject): ByteArray {
        val user = request.get("appUserId") as? String ?: throw PluginException(PluginException.INVALID_ARGUMENT)
        val expected =
            when (val value = request.opt("expectedAttempt")) {
                null -> null
                is String -> value
                else -> throw PluginException(PluginException.INVALID_ARGUMENT)
            }
        val result =
            session.reconcile(user, expected) {
                val info = configured().awaitCustomerInfo(CacheFetchPolicy.FETCH_CURRENT)
                info.originalAppUserId to evidence(info)
            }
        val body = JSONObject()
        return when (result) {
            PurchaseSession.Reconciliation.NoClaim -> {
                JSONObject().put("noClaim", body)
            }

            is PurchaseSession.Reconciliation.Unresolved -> {
                JSONObject().put("unresolved", body.put("attempt", result.attempt).put("fromCaller", result.fromCaller))
            }

            is PurchaseSession.Reconciliation.Settled -> {
                JSONObject().put("settled", body.put("attempt", result.attempt))
            }
        }.bytes()
    }

    /** RevenueCat after `configure`; the guest always configures first. */
    private fun configured(): Purchases {
        if (!Purchases.isConfigured) throw PluginException(PluginException.UNAVAILABLE)
        return Purchases.sharedInstance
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
        } catch (_: JSONException) {
            throw PluginException(PluginException.INVALID_ARGUMENT)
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
        private const val RECONCILE = 6
        private const val HAS_PENDING_PURCHASES = 7
        private const val MAX_REQUEST_BYTES = 4096
        private const val MAX_PRODUCTS = 8
    }
}
