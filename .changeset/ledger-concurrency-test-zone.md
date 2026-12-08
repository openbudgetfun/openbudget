---
openbudget_server: test
---

# Ledger reviewed-post race test starts its requests outside the lock holder

The reviewed-post race in the ledger concurrency tests now starts its requests outside the lock holder's transaction zone, as the period-lock test already does, so the postgres pool never refuses `runTx` on the holder's own connection.
