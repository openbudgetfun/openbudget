# Bringing a budget over from another app

OpenBudget imports another app's budget in three stages. Each stage can be stopped and continued.

1. **Collect.** The app sends exported files in base64 parts of at most 300 KB each (`DataImportEndpoint.addFilePart`). For YNAB, it sends a personal access token instead. The server unzips `.zip` files and reads text as UTF-8, falling back to Latin-1. An import takes up to 12 files and 40 MB.
2. **Preview.** `openbudget_core`'s `MigrationReader` turns the files or the YNAB plan into one provider-neutral `MigrationBundle`. The server stores the bundle and returns a `DataImportSummary` with accounts, counts, dates, what is already imported and notes. Nothing is written to the budget at this stage. A file that can't be read comes back as the import's `error`, because the Rust client never shows server exception text.
3. **Apply.** `applyStep` writes one bounded batch per call, and each batch commits in its own transaction. The phases run in order: accounts, plan, transactions, transfers, allocations, documents, finish. Each record links to the row it made in `data_import_link`, keyed by `(entity, scope, kind, sourceId)`. A stopped import continues from its link rows. A repeated import skips everything already linked, so it adds only what is new.

The app screen is Settings → "Bring your money from another app" (`/budgets/:entity_id/more/import`).

## Sources and what each brings

| App                          | How                                                                                                              | Brings                                                                                                                                                               |
| ---------------------------- | ---------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| YNAB (API)                   | Personal access token, used once and never stored. `GET /v1/plans`, then `GET /v1/plans/{id}`                    | Accounts (on and off budget, closed), category groups to categories, categories to envelopes, transactions with splits, transfers, monthly assigned amounts, targets |
| YNAB (export)                | Register and Plan CSV or TSV, or a zip of both                                                                   | The same without targets. The Plan file has no targets                                                                                                               |
| Monarch Money                | Transactions CSV                                                                                                 | Accounts, categories, transactions, paired transfers                                                                                                                 |
| Copilot Money                | Transactions CSV                                                                                                 | Same. Copilot writes spending as positive amounts                                                                                                                    |
| Rocket Money                 | Transactions CSV                                                                                                 | Same. Rocket Money writes spending as positive amounts                                                                                                               |
| Lunch Money                  | Transactions CSV                                                                                                 | Same, with category groups and per-row currency                                                                                                                      |
| Goodbudget                   | Transaction history CSV                                                                                          | Envelopes, accounts, transactions, split envelopes from `Details`                                                                                                    |
| Mint                         | A `transactions.csv` saved before Mint closed in 2024                                                            | Accounts, categories, transactions (debit or credit by `Transaction Type`)                                                                                           |
| Xero                         | Contacts, invoices and bills CSVs. **Draft**: matched by column name, and fails loudly with the columns it found | Contacts and sales invoices for invoicing. Bills and credit notes are left out and counted                                                                           |
| Any other app (Emma, Snoop…) | Any transactions CSV with date, payee or description, and amount columns, or with debit and credit columns       | Accounts (when a column names them), categories, transactions                                                                                                        |

Amounts are read exactly (`parseAmountText`, never via `double`). Date order is settled from the file when it can be. Otherwise the server uses the budget's country (month first for US, PH, FM, MH, PW and BZ), and the preview offers "Read them the other way". Each preview note names anything changed or left out, such as YNAB's credit card payment categories, unpaired transfers or a plan in another currency.

## YNAB's rules

- A personal access token allows 200 requests an hour. An import uses two. The token is used for that request only and never stored.
- YNAB says it will not approve OAuth applications that connect AI assistants to YNAB data, and may decline OAuth apps that send YNAB data to third-party AI models. That is why OpenBudget asks for the person's own personal access token and does not register an OAuth app.
- API paths are `/plans/{plan_id}` (formerly `/budgets/{budget_id}`), and response keys are `plans` and `plan`. The reader accepts both spellings.

## Invoices and contacts

Xero contacts and sales invoices go to invoicing through `InvoiceImportService.importInvoices` in the import's `documents` phase. Invoicing keeps numbers, dates and amounts as Xero printed them, never emails or renumbers them, moves the next number past the highest one imported, and is idempotent on `sourceId`. Bundle lines are kept as stated, which is gross on a tax-inclusive invoice, and the hand-off turns them net, as invoicing expects. Supplier-only contacts, bills and credit notes are left out, and the import says how many.

## Not yet

- YNAB scheduled transactions (a preview note says so), payee rename rules and attachments.
- QuickBooks and FreeAgent. Their exports are report-shaped or XLSX, and their headers could not be verified. Emma (XLSX, Pro) and Snoop (Plus) exports go through "Another app" once saved as CSV.
- Native phones pass large picked files by reference, without bytes. Those files must be imported from the web app.

## References

- YNAB API: <https://api.ynab.com/> (rate limit, personal access tokens, OAuth and AI policy, plans naming). OpenAPI spec: <https://github.com/ynab/ynab-sdk-js/blob/main/open_api_spec.yaml>
- YNAB, How to Export Plan Data: <https://support.ynab.com/en_us/how-to-export-plan-data-Sy_CouWA9>
- Monarch, Importing Transactions Manually (column layout): <https://help.monarch.com/hc/en-us/articles/4409682789908-Importing-Transactions-Manually>
- Copilot, Exporting your transaction data: <https://help.copilot.money/en/articles/5944414-exporting-your-transaction-data>
- Rocket Money, Exporting transactions: <https://help.rocketmoney.com/en/articles/10296106-exporting-transactions>
- Lunch Money, Transactions (export): <https://support.lunchmoney.app/finances/transactions/other-features>
- Goodbudget, Export as CSV: <https://goodbudget.com/blog/2013/12/export-as-csv/>
- Copilot, Exporting transactions from Mint: <https://help.copilot.money/en/articles/8677644-exporting-transactions-from-mint>
- Xero: see `.claude/skills/xero-migration/` for the export columns that are not yet verified.
