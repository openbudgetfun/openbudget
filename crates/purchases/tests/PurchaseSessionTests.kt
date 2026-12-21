package app.openbudget.purchases

import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.yield
import java.io.IOException
import java.nio.file.Files
import java.nio.file.Path

private lateinit var scratch: Path

private class FakeSdk {
    var user: String? = null
    var sheets = 0
    val root: Path = Files.createTempDirectory(scratch, "private")
    val claims get() = PendingPurchases({ root }, {})

    fun scene(store: PendingPurchases = claims) = PurchaseSession(store) { user }

    suspend fun login(
        scene: PurchaseSession,
        id: String,
    ) {
        scene.configure {
            user = id
            id
        }
    }
}

private class Pause {
    val started = CompletableDeferred<Unit>()
    val finish = CompletableDeferred<Unit>()

    suspend fun callback() {
        started.complete(Unit)
        finish.await()
        currentCoroutineContext().ensureActive()
    }
}

private suspend fun busy(step: suspend () -> Unit) {
    try {
        step()
        error("concurrent call admitted")
    } catch (_: PurchaseSession.Busy) {
        // Expected before reaching the SDK.
    }
}

private suspend fun unavailable(step: suspend () -> Unit) {
    try {
        step()
        error("stale call admitted")
    } catch (_: PurchaseSession.Unavailable) {
        // No longer bound to the active SDK account.
    }
}

private suspend fun binding() {
    val sdk = FakeSdk()
    val first = sdk.scene()
    val second = sdk.scene()
    sdk.login(first, "one")
    unavailable { second.withAccount { error("unconfigured read") } }
    sdk.login(second, "one")
    unavailable { first.withAccount { error("stale instance") } }
    sdk.user = "two"
    unavailable { second.withAccount { error("identity drift") } }
    sdk.user = "one"
    unavailable { second.withAccount { error("stale binding revived") } }
    sdk.login(first, "one")
    unavailable { second.configure { "two" } }
    unavailable { first.withAccount { error("failed switch left the previous binding active") } }
    sdk.login(second, "two")
    check(second.withAccount { sdk.user } == "two")
}

private enum class Stop { CLOSE, CANCEL, DRIFT }

private fun beforeDispatch() =
    runBlocking {
        for (stop in Stop.entries) {
            val sdk = FakeSdk()
            val first = sdk.scene()
            val second = sdk.scene()
            sdk.login(first, "one")
            val lookup = Pause()
            val call =
                launch {
                    try {
                        first.purchase({ lookup.callback() }, { "offered" }, { false }, { sdk.sheets++ })
                        error("dispatched stale lookup")
                    } catch (_: PurchaseSession.Unavailable) {
                        check(stop != Stop.CANCEL)
                    } catch (_: CancellationException) {
                        check(stop == Stop.CANCEL)
                    }
                }
            lookup.started.await()
            when (stop) {
                Stop.CLOSE -> first.close()
                Stop.CANCEL -> call.cancel()
                Stop.DRIFT -> sdk.user = "other"
            }
            yield()
            busy { sdk.login(second, "two") }
            lookup.finish.complete(Unit)
            call.join()
            check(sdk.sheets == 0)
            sdk.login(second, "two")
        }
    }

private enum class Step { LOGIN, READ, RESTORE, BUY }

private fun outstandingCallbacks() =
    runBlocking {
        for (step in Step.entries) {
            val sdk = FakeSdk()
            val first = sdk.scene()
            val second = sdk.scene()
            sdk.login(first, "one")
            val sdkCall = Pause()
            val call =
                launch {
                    when (step) {
                        Step.LOGIN -> {
                            first.configure {
                                sdkCall.callback()
                                sdk.user = "changed"
                                "changed"
                            }
                        }

                        Step.READ, Step.RESTORE -> {
                            first.customer({ sdkCall.callback() }, { "one" }, { emptySet() })
                        }

                        Step.BUY -> {
                            first.purchase({ "offered" }, { it }, { false }, {
                                sdk.sheets++
                                sdkCall.callback()
                            })
                        }
                    }
                    error("closed caller received a reply")
                }
            sdkCall.started.await()
            busy { first.withAccount { error("instance reentry") } }
            call.cancel()
            first.close()
            yield()
            check(!call.isCompleted)
            busy { second.hasPendingPurchases() }
            busy { sdk.login(second, "two") }
            busy { second.withAccount { error("read crossed an outstanding operation") } }
            check(sdk.user == "one")
            sdkCall.finish.complete(Unit)
            call.join()
            check(call.isCancelled)
            sdk.login(second, "two")
            check(second.withAccount { sdk.user } == "two")
            check(sdk.sheets == if (step == Step.BUY) 1 else 0)
        }
    }

private class Refused : Exception()

private fun suite() {
    runBlocking { binding() }
    beforeDispatch()
    outstandingCallbacks()
    runBlocking {
        val sdk = FakeSdk()
        val first = sdk.scene()
        sdk.login(first, "one")
        try {
            first.purchase<String, Unit>({ "offered" }, { it }, { it is Refused }, { throw Refused() })
            error("failure suppressed")
        } catch (_: Refused) {
            // An explicit new operation after a finished SDK failure is allowed.
        }
        first.purchase({ "offered" }, { it }, { false }, { product ->
            check(product == "offered")
            sdk.sheets++
        })
        check(sdk.sheets == 1)
    }
    println("Android purchase coordination passed")
}

private const val ACCOUNT = "fixture-owner"
private const val PRODUCT = "fixture-plan:annual"

private suspend fun FakeSdk.buy(
    scene: PurchaseSession,
    product: String = PRODUCT,
    reply: () -> String = { "pending" },
): String =
    scene.purchase({ product }, { it }, { it is Refused }) {
        sheets++
        reply()
    }

private suspend fun PurchaseSession.read(
    original: String = ACCOUNT,
    active: Set<String> = setOf(PRODUCT),
    fresh: Boolean = true,
) {
    val result =
        customer(
            read = { requested ->
                check(requested == fresh)
                active
            },
            originalUser = { original },
            active = { it },
        )
    check(result == active)
}

private suspend fun interruption() {
    val sdk = FakeSdk()
    val first = sdk.scene()
    sdk.login(first, ACCOUNT)
    try {
        sdk.buy(first) {
            check(sdk.claims.pending(ACCOUNT)?.matches(setOf(PRODUCT)) == true)
            throw IOException()
        }
        error("lost reply became success")
    } catch (_: IOException) {
        // No authoritative result, even after the scene goes away.
    }
    first.close()
    val old = checkNotNull(sdk.claims.pending(ACCOUNT))
    val file =
        sdk.root
            .toFile()
            .listFiles()!!
            .single()
    for (raw in listOf(ACCOUNT, PRODUCT)) {
        check(raw !in file.name && raw !in file.readText())
    }

    val other = sdk.scene()
    sdk.login(other, "another-owner")
    check(sdk.buy(other) == "pending")
    busy { sdk.buy(other) }
    val restarted = sdk.scene()
    sdk.login(restarted, ACCOUNT)
    busy { sdk.buy(restarted, "different") }
    try {
        restarted.customer<Unit>({
            check(it)
            throw IOException()
        }, { ACCOUNT }, { setOf(PRODUCT) })
        error("offline read became success")
    } catch (_: IOException) {
        // No read result to reconcile.
    }
    restarted.read(original = "another-owner")
    restarted.read(active = setOf("fixture-plan:monthly"))
    restarted.read(active = emptySet())
    busy { sdk.buy(restarted) }
    check(sdk.sheets == 2)
    restarted.read()
    check(sdk.claims.pending(ACCOUNT) == null && sdk.claims.pending("another-owner") != null)
    check(sdk.sheets == 2)
    check(sdk.buy(restarted) { "purchased" } == "purchased")
    val next = checkNotNull(sdk.claims.pending(ACCOUNT))
    check(next.attempt != old.attempt)
    try {
        sdk.claims.settle(old)
        error("stale cleanup succeeded")
    } catch (_: IOException) {
        check(sdk.claims.pending(ACCOUNT)?.attempt == next.attempt)
    }
    busy { sdk.buy(restarted) }
    check(sdk.sheets == 3)
}

private class StorageDenied : SecurityException()

private suspend fun localClaims() {
    val sdk = FakeSdk()
    val cold = PurchaseSession(sdk.claims) { error("inspection consulted the SDK") }
    Files.createDirectory(sdk.root.resolve("gemma"))
    check(!cold.hasPendingPurchases())
    val claim = sdk.claims.reserve("another-owner", PRODUCT)
    check(cold.hasPendingPurchases())
    val scene = sdk.scene()
    sdk.login(scene, ACCOUNT)
    check(scene.hasPendingPurchases())
    check(sdk.claims.pending("another-owner")?.attempt == claim.attempt)
    check(scene.withAccount { sdk.user } == ACCOUNT)

    // A valid claim must not mask another entry that cannot be verified.
    val bad = sdk.root.resolve("purchase-v1-" + "0".repeat(64))
    Files.write(bad, byteArrayOf(1))
    unavailable { cold.hasPendingPurchases() }
    Files.delete(bad)
    sdk.claims.settle(claim)
    Files.createSymbolicLink(bad, sdk.root.resolve("missing"))
    unavailable { cold.hasPendingPurchases() }
    Files.delete(bad)
    Files.createFile(sdk.root.resolve("purchase-v1-truncated"))
    unavailable { cold.hasPendingPurchases() }
    val denied = sdk.scene(PendingPurchases({ throw StorageDenied() }, {}))
    unavailable { denied.hasPendingPurchases() }
    val missing = sdk.scene(PendingPurchases({ sdk.root.resolve("missing") }, {}))
    unavailable { missing.hasPendingPurchases() }
    val link = Files.createSymbolicLink(sdk.root.resolve("alias"), sdk.root.resolve("gemma"))
    unavailable { sdk.scene(PendingPurchases({ link }, {})).hasPendingPurchases() }
    check(sdk.sheets == 0)
}

private suspend fun brokenStorage() {
    val sdk = FakeSdk()
    for ((claims, fresh) in listOf(
        PendingPurchases({ sdk.root.resolve("missing") }, {}) to false,
        PendingPurchases({ throw StorageDenied() }, {}) to false,
        PendingPurchases({ sdk.root }, { throw IOException() }) to true,
    )) {
        val scene = sdk.scene(claims)
        sdk.login(scene, ACCOUNT)
        unavailable { sdk.buy(scene) }
        scene.read(active = emptySet(), fresh = fresh)
    }
    val scene = sdk.scene()
    sdk.login(scene, ACCOUNT)
    busy { sdk.buy(scene) }
    // An exact positive restore cannot delete a claim if access is lost
    // during the SDK call. The truthful SDK response is still available.
    var denied = false
    val restore = sdk.scene(PendingPurchases({ if (denied) throw StorageDenied() else sdk.root }, {}))
    sdk.login(restore, ACCOUNT)
    val result =
        restore.customer(
            read = { fresh ->
                check(fresh)
                denied = true
                setOf(PRODUCT)
            },
            originalUser = { ACCOUNT },
            active = { it },
        )
    check(result == setOf(PRODUCT))
    sdk.login(scene, ACCOUNT)
    busy { sdk.buy(scene) }
    unavailable {
        scene.customer<Set<String>>({ fresh ->
            check(fresh)
            sdk.user = "replaced"
            setOf(PRODUCT)
        }, { ACCOUNT }, { it })
    }
    check(sdk.user == "replaced")
    sdk.login(scene, ACCOUNT)
    busy { sdk.buy(scene) }
    val file =
        sdk.root
            .toFile()
            .listFiles()!!
            .single()
    file.writeText("torn")
    scene.read(fresh = false)
    busy { sdk.buy(scene) }
    check(file.readText() == "torn" && sdk.sheets == 0)
}

fun main() {
    scratch = Files.createTempDirectory("purchase-tests")
    try {
        suite()
        interruptedVerification()
        runBlocking {
            localClaims()
            interruption()
            brokenStorage()
            reconciliation()
        }
        println("Android purchase recovery passed")
    } finally {
        check(scratch.toFile().deleteRecursively())
    }
}

private suspend fun PurchaseSession.peek() = reconcile(ACCOUNT, null) { error("peek called store") }

private suspend fun reconciliation() {
    val sdk = FakeSdk()
    val first = sdk.scene()
    sdk.login(first, ACCOUNT)
    check(first.peek() == PurchaseSession.Reconciliation.NoClaim)
    sdk.buy(first)
    busy { sdk.buy(first) }
    val live = first.peek()
    check(live is PurchaseSession.Reconciliation.Unresolved && live.fromCaller)
    val id = live.attempt
    val cold = sdk.scene()
    sdk.login(cold, ACCOUNT)
    unavailable { first.peek() }
    unavailable { cold.reconcile("another", id) { error("mixed caller") } }
    val peek = cold.peek()
    check(peek is PurchaseSession.Reconciliation.Unresolved && !peek.fromCaller && peek.attempt == id)
    for (reply in listOf("another" to setOf(PRODUCT), ACCOUNT to setOf("other"), ACCOUNT to emptySet<String>())) {
        val result = cold.reconcile(ACCOUNT, id) { reply }
        check(result is PurchaseSession.Reconciliation.Unresolved && result.attempt == id)
    }
    try {
        cold.reconcile(ACCOUNT, id) { throw IOException() }
        error("offline confirmation")
    } catch (_: IOException) {
        check(sdk.claims.pending(ACCOUNT)?.attempt == id)
    }

    var denied = false
    val broken = sdk.scene(PendingPurchases({ if (denied) throw StorageDenied() else sdk.root }, {}))
    sdk.login(broken, ACCOUNT)
    unavailable {
        broken.reconcile(ACCOUNT, id) {
            denied = true
            ACCOUNT to setOf(PRODUCT)
        }
    }
    unavailable { broken.peek() }
    check(sdk.claims.pending(ACCOUNT)?.attempt == id)
    sdk.login(cold, ACCOUNT)
    val success = cold.reconcile(ACCOUNT, id) { ACCOUNT to setOf(PRODUCT) }
    check(success is PurchaseSession.Reconciliation.Settled && success.attempt == id)
    check(cold.reconcile(ACCOUNT, id) { error("repeated read") } == PurchaseSession.Reconciliation.NoClaim)
    check(sdk.sheets == 1)

    sdk.buy(cold)
    sdk.login(first, ACCOUNT)
    val replacement = first.peek()
    check(replacement is PurchaseSession.Reconciliation.Unresolved && !replacement.fromCaller && replacement.attempt != id)
    unavailable { first.reconcile(ACCOUNT, id) { error("substituted a later claim") } }
    check(sdk.claims.pending(ACCOUNT)?.attempt == replacement.attempt && sdk.sheets == 2)
}

private fun interruptedVerification() =
    runBlocking {
        for (stop in Stop.entries) {
            val sdk = FakeSdk()
            val first = sdk.scene()
            val second = sdk.scene()
            sdk.login(first, ACCOUNT)
            sdk.buy(first)
            val id = checkNotNull(sdk.claims.pending(ACCOUNT)).attempt
            val pause = Pause()
            val call =
                launch {
                    try {
                        first.reconcile(ACCOUNT, id) {
                            pause.callback()
                            ACCOUNT to setOf(PRODUCT)
                        }
                        error("stale read confirmed")
                    } catch (_: PurchaseSession.Unavailable) {
                        check(stop != Stop.CANCEL)
                    } catch (_: CancellationException) {
                        check(stop == Stop.CANCEL)
                    }
                }
            pause.started.await()
            when (stop) {
                Stop.CLOSE -> first.close()
                Stop.CANCEL -> call.cancel()
                Stop.DRIFT -> sdk.user = "another"
            }
            busy { sdk.login(second, ACCOUNT) }
            pause.finish.complete(Unit)
            call.join()
            check(sdk.claims.pending(ACCOUNT)?.attempt == id && sdk.sheets == 1)
        }
    }
