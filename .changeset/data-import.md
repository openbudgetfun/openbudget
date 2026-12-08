---
openbudget_core: feat
openbudget_server: feat
openbudget_client: feat
---

# Import budgets from YNAB, Monarch, Copilot, Xero and other apps

`openbudget_core` gains `MigrationReader`, which turns another app's data into one `MigrationBundle` (accounts, category groups, envelopes, transactions with split lines, paired transfers, assigned money, goals, contacts and invoices, plus notes on anything changed or left out). It reads YNAB's API plan (`YnabPlanReader`, milliunits, targets, transfers, splits), YNAB's register and plan export (CSV or TSV), Monarch, Copilot, Mint, Rocket Money, Lunch Money and Goodbudget transaction CSVs with each app's sign convention, Xero's contacts, invoices and bills exports (draft: matched by column name, fails loudly), and any other transactions CSV by its column names. Amounts are exact (`parseAmountText`), dates settle their order from the file or the budget's country, and `CsvTable` handles BOMs, quoted newlines and tab, comma or semicolon files.

`DataImportEndpoint` takes files in 300 KB base64 parts (or a YNAB personal access token that is never stored), previews what would come over without writing, and applies in bounded steps that each commit on their own. Every record it makes is linked in `data_import_link`, so a stopped import continues and a repeated one adds only what is new. Reads that fail come back as the import's `error`, and `ynabPlans` returns `YnabPlanList`, because clients do not see exception text. One migration adds `data_import`, `data_import_blob` and `data_import_link`. Xero contacts and sales invoices go to invoicing through `InvoiceImportService.importInvoices` in the same transaction; bills and credit notes are counted and left out. See `docs/data-import.md`.
