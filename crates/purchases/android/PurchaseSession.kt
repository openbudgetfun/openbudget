package app.openbudget.purchases

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.withContext
import java.io.IOException

/** RevenueCat is shared across all activities, even when their guests are independent. */
internal class PurchaseSession(
    private val claims: PendingPurchases,
    private val currentUser: () -> String?,
) {
    class Busy : Exception()

    class Unavailable : Exception()

    private val instance = Any()
    private var account: String? = null
    private var dispatchedAttempt: String? = null

    @Volatile private var closed = false

    fun close() {
        closed = true
        account = null
        // Only the outstanding SDK call can release the slot.
    }

    suspend fun configure(login: suspend () -> String) {
        exclusive { live ->
            // A failed login can still have changed the SDK's identity.
            owner = null
            account = null
            val requested = login()
            if (requested.isBlank() || currentUser() != requested) throw Unavailable()
            live()
            account = requested
            owner = instance
        }
    }

    suspend fun <T> status(read: suspend () -> T): T = exclusive { live -> read().also { live() } }

    suspend fun hasPendingPurchases(): Boolean = status { storage { claims.hasPendingPurchases() } }

    suspend fun <T> withAccount(step: suspend () -> T): T = checked { step() }

    // A broken journal must not prevent reading or restoring actual purchases.
    // Snapshot before the SDK call so its reply can settle only that attempt.
    suspend fun <T> customer(
        read: suspend (fresh: Boolean) -> T,
        originalUser: (T) -> String?,
        active: (T) -> Set<String>,
    ): T =
        checked { check ->
            val user = account ?: throw Unavailable()
            val claim =
                try {
                    storage { claims.pending(user) }
                } catch (_: Unavailable) {
                    null
                }
            check()
            val result = read(claim != null)
            check()
            if (claim != null && originalUser(result) == user && claim.matches(active(result))) {
                try {
                    storage { claims.settle(claim) }
                } catch (_: Unavailable) {
                    // Return only the SDK's customer response. Never infer local
                    // clearance from it or bypass a remaining marker.
                }
            }
            result
        }

    sealed interface Reconciliation {
        data object NoClaim : Reconciliation

        class Unresolved(
            val attempt: String,
            val fromCaller: Boolean,
        ) : Reconciliation

        class Settled(
            val attempt: String,
        ) : Reconciliation
    }

    // Peek without contacting the store, or verify exactly the claim the caller saw.
    suspend fun reconcile(
        user: String,
        expected: String?,
        fresh: suspend () -> Pair<String?, Set<String>>,
    ): Reconciliation =
        checked { check ->
            if (account != user) throw Unavailable()
            val claim = storage { claims.pending(user) } ?: return@checked Reconciliation.NoClaim
            check()
            val id = claim.attempt
            val pending = Reconciliation.Unresolved(id, dispatchedAttempt == id)
            if (expected == null) return@checked pending
            if (expected != id) throw Unavailable()
            val (originalUser, active) = fresh()
            check()
            if (originalUser != user || !claim.matches(active)) return@checked pending
            storage { claims.settle(claim) }
            Reconciliation.Settled(id)
        }

    suspend fun <P, T> purchase(
        lookup: suspend () -> P,
        identifier: (P) -> String,
        refused: (Exception) -> Boolean,
        dispatch: suspend (P) -> T,
    ): T =
        checked { check ->
            val product = lookup()
            check()
            val user = account ?: throw Unavailable()
            val id = identifier(product)
            val claim = storage { claims.reserve(user, id) }
            try {
                check()
            } catch (error: Exception) {
                // No sheet was dispatched.
                storage { claims.settle(claim) }
                throw error
            }
            try {
                dispatchedAttempt = claim.attempt
                dispatch(product)
            } catch (error: Exception) {
                if (refused(error)) {
                    check()
                    storage { claims.settle(claim) }
                }
                throw error
            }
        }

    private suspend fun <T> storage(operation: () -> T): T =
        withContext(Dispatchers.IO) {
            try {
                operation()
            } catch (_: IOException) {
                throw Unavailable()
            } catch (_: SecurityException) {
                throw Unavailable()
            } catch (_: UnsupportedOperationException) {
                throw Unavailable()
            }
        }

    private suspend fun <T> checked(step: suspend (() -> Unit) -> T): T =
        exclusive { live ->
            fun check() {
                live()
                if (owner !== instance || account == null || currentUser() != account) {
                    account = null
                    throw Unavailable()
                }
            }
            check()
            try {
                step(::check)
            } finally {
                check()
            }
        }

    private suspend fun <T> exclusive(step: suspend (() -> Unit) -> T): T {
        val caller = currentCoroutineContext()

        fun live() {
            caller.ensureActive()
            if (closed) throw Unavailable()
        }
        live()
        if (!slot.tryLock()) throw Busy()
        try {
            // Cancelling an await does not cancel the underlying SDK callback.
            // Keep waiting, but consult the original job before each new effect.
            return withContext(NonCancellable) {
                live()
                step(::live)
            }
        } finally {
            slot.unlock()
        }
    }

    private companion object {
        val slot = Mutex()
        var owner: Any? = null
    }
}
