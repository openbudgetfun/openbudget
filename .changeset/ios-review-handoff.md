---
openbudget: ci
---

# Require owner approval of the release tree for automatic iOS review

Keep signing-only behavior by default. The owner can preapprove the exact release tree
and declarations in protected environments. Automatic delivery retains the original IPA
on a pinned private volume and verifies its digest before upload or upload-free resume.
