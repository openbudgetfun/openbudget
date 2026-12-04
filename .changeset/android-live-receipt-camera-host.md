---
openbudget_app: native
---

# Android live receipt scanner host

The Android receipt camera plugin has a live scan method alongside its still-photo method. It bundles CameraX and an offline QR decoder, reports document and QR cues, and takes a shot once the paper and print are clear and steady. The scanner returns one bounded JPEG with optional QR text read from the shot. Android requests camera permission before opening either camera method.
