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

## Not verified on a device

The Swift and Kotlin handlers have not been compiled or run on this machine.
Before a store submission, build both apps, buy and restore with a sandbox
account and confirm that RevenueCat's webhook reaches the server with the
account id as `app_user_id`. Pin the RevenueCat versions you tested.
