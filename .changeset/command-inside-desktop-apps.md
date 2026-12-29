---
openbudget: ci
---

# Ship the `openbudget` command inside the desktop apps

`tools/desktop/package.sh` lays out each desktop app as it is downloaded, with the `openbudget` command inside: in `Contents/Helpers` on macOS and beside the app on Linux and Windows. The `desktop` workflow now starts that package rather than the raw build. The Mac App Store build does not have the command.
