---
openbudget: fix
---

# Paid plans charge each period once and trust only what they can prove

- **USDC on Solana.** Each subscription period has one stored payment. The signed transfer is saved before it is sent, so an unclear result is answered by checking that signature, never by sending again. A lease keeps two collectors off the same period, and a plan's status changes only for the period it names.
  - A wallet's subscription belongs to the first account that paid with it.
  - The text to sign names the account, wallet, app origin, plan, mint, amount, recipient and expiry. Challenges are refused once they expire and are deleted hourly.
  - Node replies are checked for shape, account type and the echoed signature.
  - A first payment that failed for certain can be tried again at once.
- **Stripe.** The plan comes from the subscription's price (`STRIPE_PRICE_ID`, `STRIPE_PRIVATE_PRICE_ID`). Checkout binds the account to its customer before payment, and a completed checkout never replaces that customer.
- **RevenueCat.** Only products listed in `REVENUECAT_PRODUCT_PLANS` grant a plan. Sandbox purchases are refused unless `REVENUECAT_ALLOW_SANDBOX` is set.
- **Webhooks.** Each provider event id is stored once, and an event older than the last one applied is ignored.
- **Settings.** Checkout and the billing portal accept return URLs only on the app's own origin. They need `STRIPE_WEBHOOK_SECRET`. Provider URLs must use HTTPS unless they point at the local machine. A rail with only some of its settings stays off.
- **Provider replies.** Stripe and Solana node replies are read only up to 8 MiB.
- **Errors.** Database errors are answered with a general message and logged on the server.
