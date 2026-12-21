# openbudget_plugin_purchases

App Store and Google Play subscriptions for the OpenBudget phone apps, through
RevenueCat's SDK. The guest API and the wire contract are in `src/lib.rs`; the
Swift handler is in `apple/`, the Kotlin handler in `android/`.

The plugin opens the store's own purchase sheet and restores purchases. It
never decides whether a person has a plan: RevenueCat reports the purchase to
the server's `/webhooks/revenuecat`, which records it, and the app reads the
plan from the server.

## Configuration

Nothing is built into the app. The server's `billing/getOffer` answers the
store's public RevenueCat key (`REVENUECAT_APPLE_API_KEY`,
`REVENUECAT_GOOGLE_API_KEY`) and the product ids (`REVENUECAT_PRODUCT_PLANS`),
and only when its RevenueCat webhook is configured, so a purchase is never
taken that the server would not record.

## Native ownership

Each process admits one RevenueCat call at a time across all plugin instances.
Competing calls return busy immediately. They are never queued or replayed.
Configuration invalidates the previous binding before login. Only the instance
whose login succeeded can use that account, even if another scene requested
the same identity. A superseded scene must configure again before using the SDK.
The plugin keeps the binding in memory and never logs or persists the user ID.

Purchase lookup and dispatch share the same slot. Before dispatch the plugin
checks that the instance is open, the caller is still active and the SDK user
still matches. Closing a scene or cancelling its caller leaves any outstanding
SDK operation in control until it returns. A missing callback therefore blocks
competing calls for the life of that process. There is no timeout that authorizes
a second sheet.

## Interrupted purchases

Immediately before a sheet, the plugin exclusively creates, syncs and reads back
one private file per verified account. Android uses the app's no-backup directory.
Apple uses a backup-excluded directory in Application Support. The filename uses
a domain-separated SHA-256 digest of the account. The content is a random attempt
UUID and an account-scoped SHA-256 digest of the exact resolved store product.
No raw identifiers, keys, payment details or receipts are recorded by this guard.

Signing out, opening another scene or restarting the app leaves an outstanding
claim in place. It blocks new purchases for that account across products.
It does not prevent login, customer queries, restore or another account's purchase.
A known cancellation or refusal can remove its own claim. Pending, lost or
ambiguous replies keep it. Even a purchase success waits for reconciliation.
For a readable claim, an explicit customer query requests fresh RevenueCat
information. That query or restore can clear only the attempt seen before the
call, with the same verified SDK user, matching original customer ID and an
active subscription for the exact product. A different alias or base plan,
offline error, on-device grant, failed verification, missing subscription or
corrupt file cannot authorize cleanup. SDK signature verification policy is
unchanged.
Recovery never opens another purchase sheet.

Unwritable storage prevents dispatch. Customer responses describe SDK state
only, even if local cleanup fails. An unresolved or damaged claim requires
reconciliation with the store. Do not retry a charge to test it. The guard
assumes the app's single SDK process and intact local storage. It cannot span
devices, app data deletion or reinstall, and it grants no server entitlement.

## Checking one interrupted attempt

Method 6 is additive. Methods 0–5 and their reply formats are unchanged. The
configured caller passes the expected account on each call. Neither mode opens
a sheet, restores purchases or changes the configured account.

1. `reconcile(account, None)` peeks at private storage without an SDK request.
   `NoClaim` proves only absence. `Unresolved` provides an opaque attempt and
   `from_caller`, which indicates that this plugin instance dispatched the
   purchase. A cold start can check an inherited claim but cannot attribute
   it to a live operation. Keep the first bound attempt with the operation.
2. `reconcile(account, Some(&attempt))` compares the attempt before a fresh
   RevenueCat customer read under exclusive ownership. Only `Settled(attempt)`
   proves that the exact claim matched the owner and active product and that
   cleanup succeeded. Empty or mismatched evidence leaves it unresolved.
   The reply contains no customer, product or transaction details.

A replaced attempt, failed cleanup, unsupported host or unavailable evidence
returns an error. Never substitute a newer attempt, infer success from absence
after a lost reply, or fall back to the legacy customer response as proof.
Plan access still requires the server entitlement. This method never settles
rollout tokens.

## Checking this installation for pending purchases

Method 7, `has_pending_purchases()`, accepts exactly `{}` and returns only the
JSON boolean `true` or `false`. It runs before or after configuration under the
same process-wide slot. It checks every account's local claims without calling
the SDK, changing ownership, opening a sheet or settling anything. Android
inspects the `purchase-` namespace in the shared no-backup directory. Apple
inspects the dedicated directory without creating it on first use.

Only `Ok(false)` establishes local absence at that instant. A busy or older
host, unreadable storage, malformed entry or invalid reply leaves the check
unresolved. Absence cannot prove a purchase outcome or authorize a retry.

## Offline coordination tests

Run from the repository root on a Mac with Swift 6 and a local Kotlin compiler.
Set `COROUTINES_JAR` if the compiler's coroutine jar is installed separately.
The tests drive the production coordinators with suspended fake SDK operations
and temporary claim directories.
They need no store, network, application build or RevenueCat installation.

```sh
(
  set -eu
  cd crates/purchases
  out="$(mktemp -d)"
  trap 'rm -rf -- "$out"' EXIT
  swiftc -swift-version 6 -warnings-as-errors -parse-as-library apple/PurchaseSession.swift apple/PendingPurchases.swift \
    tests/PurchaseSessionTests.swift -o "$out/apple-tests"
  "$out/apple-tests"
  kotlin_bin="$(dirname "$(realpath "$(command -v kotlinc)")")"
  jar="${COROUTINES_JAR:-$kotlin_bin/../lib/kotlinx-coroutines-core-jvm.jar}"
  test -f "$jar"
  kotlinc -Werror -classpath "$jar" android/PurchaseSession.kt android/PendingPurchases.kt tests/PurchaseSessionTests.kt \
    -d "$out/android-tests.jar"
  kotlin -classpath "$out/android-tests.jar:$jar" app.openbudget.purchases.PurchaseSessionTestsKt
)
```

Run the Rust wire tests with `mbx test --locked -p openbudget_plugin_purchases --lib`.

## Device verification

Complete these checks before submitting to either store.

1. Build the iOS and Android hosts. Verify that each resolves the exact
   RevenueCat SDK version pinned for the release.
2. On each platform, use a sandbox account to buy a subscription and restore
   it. Confirm that the server receives the RevenueCat purchase webhook at
   `/webhooks/revenuecat` with the signed-in OpenBudget account ID as
   `app_user_id`. Verify that the correct account receives plan access.
3. Interrupt a sandbox purchase and reopen the app. Verify that it never
   replays the purchase automatically. Use **Check plan status** on the
   original account and [reconcile the interrupted attempt](#checking-one-interrupted-attempt)
   before any retry. If the outcome is unclear, do not buy again.
