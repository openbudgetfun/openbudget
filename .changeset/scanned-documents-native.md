---
openbudget_app: native
---

# Document cameras for multi-page scans on iOS and Android

The `receipt-camera` plugin gains methods 2 to 4: 2 opens the system document camera and replies with the page count, 3 returns one page's JPEG (at most 1600 pixels on the long side) by index, and 4 forgets the pages. iOS uses VisionKit's `VNDocumentCameraViewController`. Android adds `com.google.android.gms:play-services-mlkit-document-scanner` 16.0.0 and a translucent `DocumentScanActivity` that launches Google's scanner; phones without it (under 1.7 GB of RAM or without Play services) fall back to one photo.
