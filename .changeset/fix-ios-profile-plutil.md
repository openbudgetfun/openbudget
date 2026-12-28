---
openbudget: ci
---

# Validate iOS provisioning profiles with typed system plutil reads

Use `/usr/bin/plutil` directly with typed raw reads for the Apple team, distribution entitlement and expiration date so real provisioning profiles containing dates and binary data validate on macOS runners. Require exactly one matching TeamIdentifier and cover realistic binary-data, date, malformed and mismatched profile fixtures.
