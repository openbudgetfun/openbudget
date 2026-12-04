---
openbudget_app: fix
openbudget_client: feat
openbudget_server: feat
---

# Keep full-size receipt photos as compact, readable scans

Phone cameras routinely produce 5 to 8 MB JPEGs, which the old 4 MiB receipt cap rejected and the server kept whole. The receipt API now accepts up to 12 MiB. When a new photo is kept in the personal inbox or attached to a book entry, the server normalises it with libvips: EXIF orientation is baked into the pixels, the long edge is capped at 2400 px, and the image becomes one WebP at quality 80. The compact WebP is written to its own private object and the row records that object in a new nullable `storagePath`; the staged upload is removed only after the row commits. A rollback or a stop before that commit leaves the staged upload exactly as it arrived and retriable, and a retry reuses the same compact path instead of accumulating copies.

Small photos, images already within the durable bounds, and PDFs keep their exact uploaded bytes. Existing receipts are untouched: the migration adds `storagePath`, `optimized` (default false) and `originalSizeBytes`, and `InboxReceipt` and `ReceiptSummary` expose the size metadata so the app can say "optimized scan" and show the before/after size without pretending an old original changed. The server also shrinks the image it hands to Tesseract, so reading a 12 MP frame no longer feeds the original to OCR; a durable WebP is decoded to a transient PNG because Tesseract builds vary in native WebP support. The reader's decoded-file limit rises to 12 MiB and still normalises model input to 1600 px.

`vips` is now part of the devenv shell and the server image. WebP quality 80 at 2400 px was chosen after a CORD-based benchmark through the production extractor: it matched JPEG quality 82 on every total, date and QR field and halved the bytes. JPEG remains an explicit format option for comparison.
