---
openbudget_server: fix
openbudget_app: native
---

# Reopen kept originals with their own media type

A private temporary download now answers with the receipt's stored `image/jpeg`, `image/png` or `application/pdf` type instead of `application/octet-stream`. Images are inline, so a viewer renders the kept photo rather than receiving an opaque attachment; a PDF keeps its file name as a download for the system document viewer.

The Kit opens the capability in a dismissible in-app browser when the host provides one and otherwise falls back to the system handler. The receipt row keeps a visible opening state and names a failed attempt in place, so a missing original or an expired session can be retried. The native hosts gain the `web-browser` plugin, so this needs a store release rather than a code push.
