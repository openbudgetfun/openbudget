---
openbudget_client: feat
openbudget_server: feat
---

# Add private receipt inbox endpoints for personal budgets

Clients can stage a direct upload, keep a verified original, and page or download kept receipts through the Serverpod receipt API. Keeping the same upload again returns its saved record. Owners can still list and download kept originals after archiving a budget.

The additive migration records the upload purpose and when an original was kept. The inbox only lists receipts explicitly kept through the new endpoint.
