---
openbudget_core: feat
openbudget_server: feat
openbudget_client: feat
openbudget_app: feat
---

# Add branded sales invoices with emailed delivery and import of past invoices

- `openbudget_core` gains `invoicing/`: integer-only invoice totals (per-line or per-invoice VAT rounding, tax-inclusive prices), gap-free number series, derived status (sent, part paid, paid, overdue), the reminder schedule, expected income for forecasts, and the UK VAT invoice rules (full and simplified forms) with their HMRC sources.
- `openbudget_server` adds the `contact`, `invoice_profile`, `invoice`, `invoice_line`, `invoice_payment` and `invoice_delivery` tables (one migration), the `invoice` endpoint, an A4 PDF renderer kept in private storage by SHA-256, public PDF and logo links by unguessable token, an hourly reminder future call, and `InvoiceImportService` for invoices from earlier tools. Emails go to the Kit backend, signed the Standard Webhooks way; set the `invoiceMailUrl` and `invoiceMailSecret` passwords to turn them on.
- The Kit backend serves `POST /api/mail/v1/invoices`: it checks the signature, lays the email out with `leptoskit_email` in the business's colour and logo, and sends it as a LeptosKit-shaped signed webhook or over SMTP (`OPENBUDGET_MAIL_*`, `OPENBUDGET_SMTP_URL`).
- The Kit app adds More > Invoices and `openbudget-serverpod-client::invoice`.
