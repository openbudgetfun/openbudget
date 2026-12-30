---
openbudget: ci
---

# Sign the Windows downloads

With the repository variable `WINDOWS_DOWNLOAD_SIGNING_ENABLED` set to `true`, a release signs the Windows app, its installer and uninstaller, and the `openbudget` command for both kinds of Windows computer with Microsoft Artifact Signing. GitHub signs in to Azure without a stored password. If signing fails, the release gets no files rather than unsigned ones. It is off until the Azure account exists: see `docs/store/desktop-signing.md`.
