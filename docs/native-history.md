# Native PostgreSQL history rehearsal

Run this synthetic test on an isolated development machine or ephemeral CI runner. It takes no database URL, dump or credential input. It creates a disposable PostgreSQL cluster on a private Unix socket, runs the native API on an ephemeral loopback port and destroys the cluster. Use only the included fixture. The test adds no application startup code, schema migrations or endpoints.

## Run locally

Use the pinned Rust toolchain, Python 3.11+ and PostgreSQL server tools including `initdb` and `pg_ctl` on PATH. Run as a non-root user with a private temporary directory. The local rehearsal was checked on PostgreSQL 19.

```sh
cd openbudget_kit
venv="$(mktemp -d)/venv"
python3 -m venv "$venv"
"$venv/bin/pip" install 'psycopg[binary]==3.3.10'
export PATH="$(pg_config --bindir):$PATH"
cargo test --locked -p openbudget-db -p openbudget-core -p openbudget_kit_backend --lib
cargo test --locked -p openbudget-api
"$venv/bin/python" recovery/rehearse.py
```

The runner reports 36 synthetic rows across 14 native tables and two fresh identity mappings. Set `CARGO_NET_OFFLINE=true` with a populated Cargo cache. The CI rehearsal runs this default fixture. It initializes each fresh database once and uses a direct connection for subsequent API reads.

## What the default fixture checks

The source names and 180 selected columns come from 707c4b5, migration 20261213102931669-project-drafts. The native reference is b93b22a after #477 and #478. The [inventory](../openbudget_kit/recovery/inventory.json) partitions 64 former application tables. The typed schema has 65 application tables. Three former agent OAuth tables lack a same-name destination. The native-only tables are `object_blob`, `spending_cut_target`, `purchase_decision` and `purchase_reference`. The test requires each to be empty and injects a row into each purchase table in turn to verify rejection and rollback. Purchase data needs separate reconciliation. Neither table adds source coverage. The test compares the Kit schema generated during initialization with the database catalog, including Kit pack tables. It rejects unexpected fixture tables, extra fields, target column drift and unreconciled application rows. Matching table names alone provide no evidence of compatibility.

| Source rows | Conversion and inverse checks |
| --- | --- |
| Three entities, one account and one valuation | Map two owners to fresh Kit identities and reconcile a USD 14.35 wallet valuation. |
| One wallet and four holdings | Require the inert fixture address. Preserve a 22-digit quantity, a half-cent mark rounded to 1,235 cents, 200 staked cents and hidden and unpriced positions. |
| Three wallet transactions | Retain UTC timestamps, undated activity, tags, memo and loss estimates. Exclude provider raw text from the native database and rejoin it from the synthetic source during inverse comparison. |
| One conversation and three usage records | Check ownership, costs and closed allowance periods in SQL. Reject recent usage inside the native 30-day meter window. |
| Four chart accounts, three journals and six lines | Map source type to native kind. Check balanced GBP 123.45 opening and linked reversal, contiguous positions, same-book ownership and JPY 150 at a manual rate of 0.005 GBP per JPY for 75 pence. |
| One period lock and one journal audit event | Rebind poster, setter and actor. Check subject ownership and preserve audit text including whitespace. |
| Four FX observations | Preserve decimal rates and provenance independently of the manual posting. No provider lookup occurs. |

The runner exercises binary and JSON clients against the real native router. It signs in two fabricated users, checks typed accounts and journal lines, and inspects valuation and holding fields through generic client calls. It expects 403 on cross-tenant account, holding and journal access and 401 on anonymous holding access. These reads cover a subset of the SQL fixture.

The test injects conflicting owners, invalid FX and holdings, integer overflow, reservations, entitlements and sync state. It checks rollback after rejected loads. The successful load and inverse comparison share a transaction. Each row is compared by ID with nullable fields, UTC timestamps and structured JSON by value. A changed memo and altered archive must fail. After the first database is dropped, the runner loads the checksum-verified projection into a second fresh database and repeats the comparison and API reads. The temporary archive and in-memory digest provide no durable backup, independent signature or post-write replay.

## Additional release checks

Run both commands separately from the same shell. Each repeats the fixture, then checks one additional contract on the disposable restore. Both exit unsuccessfully on b93b22a. Resolve these failures and require the checks before considering a transition.

```sh
"$venv/bin/python" recovery/rehearse.py --probe restart
"$venv/bin/python" recovery/rehearse.py --probe parity
```

- Repeat startup calls the application's `connect_and_migrate` again. PostgreSQL reports SQLSTATE 42P07 because `change_seq` already exists. Review migration tracking, populated database adoption, conflicting schemas and restart safety separately. Never mark an untracked schema as migrated based on names alone.
- The full historical API probe stops at `ledger_accounts` with `InvalidPayload`. The server exposes `kind` where the typed client expects `type`. Later assertions for archived accounts, period locks, trial balances, pagination, wallet history and usage remain unverified on this baseline. Recheck each after correcting the wire contract.

The [earlier inventory](https://github.com/openbudgetfun/openbudget/blob/a62908318d4875e9f761d4f053862e993c8d2657/openbudget_kit/recovery/inventory.sql) and [replay cases](https://github.com/openbudgetfun/openbudget/blob/a62908318d4875e9f761d4f053862e993c8d2657/openbudget_kit/recovery/rehearse.py#L426-L496) from #475 are design references for a different document model. Rebuild those cases against typed tables before counting any additional coverage.

## Stop conditions and recovery

1. **Complete offline conversion first.** The other 50 source tables are outside the fixture. Extend the manifest and inverse adapters for transaction-backed and shared journals, market-priced entries, transfers, imports, other audit subjects, documents and object bytes with per-tenant digests. Preserve encrypted originals. Test corrections and post-snapshot deltas, including deletion and replay idempotency. Fix timestamp ties and undated pagination before using activity pages for exhaustive export.
2. **Separate history from live state.** Preserve a read-only representation before accepting real wallet identifiers. Block preview, connect, sync and disconnect for archived holdings. The current native code can report sync success without a provider read. Reconcile wallet cursors, descriptors and limits before any rescan. Verify native sign-in delivery and signing configuration separately. Revoke prior access tokens, sessions and grants with owner authorization, then require fresh enrollment, consent and tested membership mapping.
3. **Require owner approval for external work.** Start with a designated isolated managed target, synthetic identities and provider sandboxes. Verify key custody, mail, OAuth redirect and token revocation, provider reauthorization, import objects and scanner behavior. Reconcile pending and settled reservations against usage and the provider ledger. Independently attest customer mappings, entitlement periods, challenges and webhook replay. Do not infer a subscription or a refund from usage.
4. **Before any real transition**, require a separately authorized snapshot and restore drill for database, objects, keys and identity mapping. Preserve the original system and freeze writes. Verify row digests, balances by currency and tenant, access denial and provider reconciliation on an isolated restored copy. Any discrepancy stops the transition.
5. **Recovery** keeps the original authoritative while reads are tested. Before new writes, abandon the candidate and resume the preserved source after verifying the freeze boundary. After new writes, keep both systems frozen, archive the new delta and replay only reviewed inverse mappings on a separate restore. Compare records and reconcile external effects before switching. Hold for manual review if any operation lacks a safe inverse. Never run destructive down SQL, double-send a charge or reconnect a wallet as part of rollback.

This exercise provides no evidence of a managed restore, provider connectivity, production release or deployment readiness.
