---
openbudget: ci
---

# Deploy published releases to web production

After the authenticated release workflow publishes a stable release from a main push, call the existing production deploy workflow with its exact released commit SHA. The deploy job rechecks after approval that the latest published stable release tag still resolves to that SHA, skips a rerun of an already deployed release, refuses to replace a newer manual deploy recorded in the production deployment history, and verifies that the deployment this run created is the only live one. Manual operations, secret sync and rotation, main-only guards, environment protection and serialization are unchanged.
