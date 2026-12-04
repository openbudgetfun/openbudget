---
openbudget_app: fix
openbudget_client: feat
openbudget_server: feat
---

# Keep full-size receipt photos as compact, readable scans

Phone cameras routinely produce 5 to 8 MB JPEGs, which the old 4 MiB receipt cap rejected and the server kept whole. The receipt API now accepts up to 12 MiB. When a new photo is kept in the personal inbox or attached to a book entry, the server normalises it with libvips: EXIF orientation is baked into the pixels, the long edge is capped at 2400 px, and the image becomes one JPEG at quality 82. The compact JPEG replaces the staged object at the same private path, so a full frame and its derivative are never kept together.

Small photos, images already within the durable bounds, and PDFs keep their exact uploaded bytes. Existing receipts are untouched: the migration adds `optimized` (default false) and `originalSizeBytes`, and `InboxReceipt` and `ReceiptSummary` expose both so the app can say "optimized scan" and show the before/after size without pretending an old original changed. The server also shrinks the image it hands to Tesseract, so reading a 12 MP frame no longer feeds the original to OCR. The reader's decoded-file limit rises to 12 MiB and still normalises model input to 1600 px.

`vips` is now part of the devenv shell and the server image. JPEG quality 82 at 2400 px was chosen after a CORD-based benchmark; WebP halved the bytes again but was not selected because the receipt media contract, downloads and external accounting tools are JPEG/PNG/PDF today.
