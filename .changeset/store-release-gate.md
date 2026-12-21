---
openbudget: ci
---

# Authenticate MonoChange release merges and resume interrupted store builds

Verify the merged bot PR, release record, exact tag and build counter before signing.
Retries reuse a matching publication and skip successful signing jobs. Protected store
environments can opt into the LeptosKit bootstrap plan before resolving credentials.
