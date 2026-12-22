---
openbudget: fix
---

# Verify restored budget counters across server startup

The recovery rehearsal now checks that each budget keeps the same change
counts in every area when the server folds pending notes into revisions.
