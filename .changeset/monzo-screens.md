---
openbudget: user_feat
---

# Connect Monzo and reconcile in one press

"Choose your bank" lists the banks of your country, most popular first, and says for each whether it connects automatically or by importing a file. Monzo can be connected with a key you make yourself, which is free. The form explains every step for someone who has never seen a developer page, from what to type at Monzo to the approval on your phone, and your transactions then arrive while you watch. The same steps are at `/banks/monzo` and in `docs/connect/monzo.md`.

A linked account now says when it last updated, with Update now, Reconnect when the bank has ended access, and Disconnect. Reconcile on a linked account updates it, compares it with the bank's own balance and finishes when the two agree. When they do not, it shows the difference and what is likely behind it, and adds an adjustment only when you say so. An entry that might be a payment still waiting for your answer stays open until you have given it.
