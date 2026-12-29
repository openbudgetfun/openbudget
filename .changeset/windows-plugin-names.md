---
openbudget: fix
---

# Build the Windows app again

The Windows host now names the `gemma`, `purchases`, `document-picker` and `web-browser` plugins that `leptoskit.toml` lists for every platform, as the macOS and Linux hosts already do. Without them `lk build --platform windows` stopped before compiling.
