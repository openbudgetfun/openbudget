---
openbudget: ci
---

# Deploy published releases to web production

After the authenticated release workflow publishes a stable release from a main push, call the existing production deploy workflow with its exact released commit SHA. Keep manual operations, secret sync and rotation, main-only guards, environment protection and serialization intact, and verify the rollout by confirming the newest deployment is live.
