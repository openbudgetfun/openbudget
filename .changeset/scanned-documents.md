---
openbudget_app: feat
openbudget_client: feat
openbudget_server: feat
---

# Scan pages into one PDF, keep it in any budget, and attach it to transactions and accounts

The receipt inbox becomes Documents and is open to every budget, business ones included. `receipt_attachment` gains `title`, `pageCount`, `read` and `readDate`; `inbox_receipt` gains `title`, `pageCount` and `linkCount`. A new `document_link` table attaches one document to many transactions or accounts (deleting either side removes the link), and the new `document` endpoint renames, deletes, links, unlinks, lists and suggests. `suggest` reads the document once with the existing receipt reader and ranks this budget's standard transactions by exact amount and currency, supplier name and date, returning at most three. `receipt.keepInInbox` takes an optional `title` and `pageCount` (1 to 40, PDFs only). One migration: `scanned-documents`.

The Rust app writes the PDF on the device with the new `openbudget-scan` crate (JPEG pages embedded as-is, `/Rotate` from EXIF and user turns, 40 pages, 12 MB, 7 MB on native hosts for the bridge). The Kit reader worker reads an image-only PDF as up to four page images, so a scanned letter or receipt reads like a photo. The Serverpod client gains `document` calls.
