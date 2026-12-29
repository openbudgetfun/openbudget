---
openbudget: ci
---

# Sign and notarize the Mac downloads

With the repository variable `MAC_DOWNLOAD_SIGNING_ENABLED` set to `true`, a release signs the Mac app and the `openbudget` command for Mac with a Developer ID certificate, has Apple notarize them and adds a `.dmg` of the app. If that fails, the release gets no files rather than unsigned ones. It is off until the certificate exists: see `docs/store/desktop-signing.md`.
