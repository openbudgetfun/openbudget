---
openbudget: feat
---

# Name receipt failures, show linked documents, mask hidden amounts in place and edit budget settings

A refused receipt upload now says why: the link expired, the file was already sent, its size changed, it is too large, or the server refused the budget or role. A busy receipt reader says so and keeps the file staged so reading can be tried again. A save that fails names what failed.

The register shows the documents linked to a transaction and to an account, each with an Open action. With Hide amounts on, screens stay usable and only their figures are masked. Opening originals and invoice PDFs, which can show figures, waits until amounts are shown again. A saved view is still hidden, because the server draws it.

Settings edits the time zone (from the budget's country, with UTC) and a company's fiscal year end, with an Undo. Archiving uses the archive endpoints. The owner can delete a budget after typing its name, with a list of what is deleted. Home reads each budget's overspent, due and pending counts in one summaries request and falls back to one read per budget if that fails.
