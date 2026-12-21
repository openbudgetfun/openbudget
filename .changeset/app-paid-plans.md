---
openbudget: user_feat
---

# See and buy OpenBudget Plus and Private from a plan page on every platform

More now opens a plan page. It shows the plan you hold, its status, when it renews or ends, and how it was paid. Changing or cancelling it opens the right place: the card billing portal, the App Store or Google Play subscriptions page, or the wallet for a Solana plan. On a phone, a card plan points to OpenBudget on the web.

Prices, the included Money guide usage and the ways to pay now come from the server, which reports through a new `billing/getOffer` read what it can take on each rail. Paying by card opens checkout in the browser and returns to the page, which checks your plan until it arrives. An "I've paid, refresh" button checks it on demand. On iPhone and Android the page sells through the store, using the new `purchases` plugin built on RevenueCat, and lets you restore earlier purchases. A server without a way to take payment says so, and nothing that cannot work can be pressed. Private is sold only once the server reports privacy mode available, and paying with USDC stays off with its reason. With amounts hidden, prices are masked and the page stays open.

When reading a photo or note is refused because there is no plan, the note now links to the plan page.
