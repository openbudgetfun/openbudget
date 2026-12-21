---
openbudget: user_feat
---

# Delete your account, export your account, or delete one budget

More now leads to Account settings. From there you can download your whole account as one JSON file.

Deleting your account in the app is available where the server sets `OPENBUDGET_SELF_SERVE_ACCOUNT_DELETION` to `true`. Unset, nothing changes: Delete my OpenBudget account in More, Your budgets and Account settings sends a deletion request to support, and the server refuses in-app deletion. Set, Delete my OpenBudget account opens the delete page below, which still offers the request to support whenever it cannot delete the account.

The export holds every budget you own in full (books, contacts, invoices and bills, notices, goals, spending-cut targets, tax profiles, payees and rules, recurring schedules, valuations, wallets by public address, bank connection names, and document details) along with your settings and Money guide conversations. It never holds passwords, bank or wallet secrets, or another member's own data. Stored files such as receipts and invoice PDFs stay in the app, where each budget lets you open them.

The delete page lists what goes and asks you to type your email address (or DELETE, when this device does not know it) before the final button works. When the reply is lost, it checks again a few times before saying the deletion could not be confirmed. If your sign-in is more than ten minutes old, it asks you to confirm it's you first. It says plainly when a renewing OpenBudget Plus subscription needs cancelling first, or when a payment you started may still complete. Deleting your account disconnects linked banks, ends every sign-in and AI app connection, removes the budgets you own with their stored files, takes you out of budgets other people own without touching their data, and sends a notice to your confirmed email address.

Deleting a budget, from its Settings or from the budget list, uses one form that asks you to type its name exactly. It removes the budget's books, stored files and saved views, and disconnects its linked banks.
