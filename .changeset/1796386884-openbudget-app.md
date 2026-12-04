---
openbudget_app:
  type: feat
---

# Stream large receipt photos through the native picker and read the kept scan

Jot and the receipt review accept a JPEG or PNG up to 12 MiB. Files above the one-reply bridge ceiling are copied by an app-owned native picker (iOS document picker, Android SAF) and streamed from app storage to the server's private upload capability; the guest never holds the original. The kept compact scan is downloaded once for AI reading, so the full-size original is not uploaded twice. Small photos, QR consent, PDFs, and editable review keep their existing paths.
