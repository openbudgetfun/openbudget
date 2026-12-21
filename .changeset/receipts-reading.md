---
openbudget: feat
---

# Read receipt photos and scanned pages on the server

When the server has `pdftoppm` and `tesseract` installed, it reads receipt photos and scanned PDF pages itself, the same way the earlier server did. Nothing is sent to another service. The server image now includes both tools. Without them, photos and scanned pages still ask you to enter the details yourself, and the server logs once at startup that this reading is off. A PDF page that already has printed text is still read without either tool.

Deleting a transaction now also removes its document attachments. The documents stay in Documents.

The API client can now list the documents attached to a transaction or an account. A refused upload now reports its status, such as an expired upload link or a file that was already uploaded, instead of a network failure.
