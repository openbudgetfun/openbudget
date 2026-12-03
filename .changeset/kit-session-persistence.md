---
openbudget: security
---

# Persist Kit sessions with platform credential storage

The Kit writes versioned native credentials through LeptosKit secure-store. The browser and extension keep access JWTs in memory and serialize refresh-token rotation using the Web Locks API. A pending record prevents reuse of a possibly spent Serverpod refresh credential after an interrupted exchange.
