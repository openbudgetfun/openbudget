---
openbudget: fix
---

# Keep wallet and bank history consistent during refresh

Wallet reads preserve exact quantities and page through transactions with matching timestamps. Bank imports report skipped rows, preserve register edits and retry pending disconnections.
