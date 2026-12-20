---
openbudget: patch
---

# Keep Cloudflare email obfuscation off the public store pages

The public privacy, support and account-deletion pages now send
`Cache-Control: public, max-age=300, must-revalidate, no-transform` so
Cloudflare leaves their `mailto:` links alone and does not inject its
email-obfuscation script, which the pages' CSP blocks. CSP and static asset
caching are unchanged.
