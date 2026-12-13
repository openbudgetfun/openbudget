# Native PostgreSQL history rehearsal

Use an isolated development machine or an ephemeral CI runner. This exercise has no dump, credential or database URL input. It creates a disposable loopback PostgreSQL cluster with local trust, starts the native API on an ephemeral loopback port, runs the compiled client and destroys the cluster. Do not run on a shared host or substitute real data.

## Run locally

Use the pinned Rust toolchain, Kit CLI 0.5.0, Python 3.11+ and PostgreSQL server binaries on PATH. Run as a non-root user from the checkout.

```sh
cd openbudget_kit
python3 -m venv /tmp/ob-history-venv
/tmp/ob-history-venv/bin/pip install 'psycopg[binary]==3.3.10'
export PATH="$(pg_config --bindir):$PATH"
lk db check
cargo test --locked -p openbudget-db -p openbudget_kit_backend --lib
cargo test --locked -p openbudget-api
/tmp/ob-history-venv/bin/python recovery/rehearse.py
```

The final line of the exercise before shutdown should report 36 synthetic rows and two fresh identity mappings. Dependencies can be provisioned beforehand. Set CARGO_NET_OFFLINE=true with a populated Cargo cache.

## Scope and provenance

The source names and 180 selected columns come from the project schema at 707c4b5, migration 20261213102931669-project-drafts. The target is the typed schema at 2563726. It includes the project drafts from #471. The earlier #475 document-store adapter and its coverage numbers do not apply here.

[Inventory](../openbudget_kit/recovery/inventory.json) partitions 64 former application tables. PostgreSQL has 63 native application tables. Three prior agent OAuth tables have no same-name destination. Native object_blob and spending_cut_target are new. The exercise compares every application table name with the current Kit snapshot and actual catalog, including separate Kit pack checks. It rejects unexpected fixture tables, columns and unreconciled target rows. A matching name does not establish compatibility.

| Exercised source rows | Native checks |
| --- | --- |
| Three entities, one account and one valuation | Kit identity remap and account ownership. The typed client reads USD 14.35 with zero cleared and uncleared activity. |
| One wallet and four holdings | Only the inert fixture address is accepted. Decimal strings preserve a 22-digit quantity. The half-cent mark rounds to 1,235 cents. Staked units add 200 cents. Hidden and unpriced holdings remain distinct. |
| Three wallet transactions | Microsecond UTC ordering, undated activity, tags, memo and loss estimates survive. Provider raw text stays in the synthetic source receipt and is excluded from the native database and responses. |
| One conversation and three usage records | Private per-user reads give 901 and 204 micro-USD. Costs are page totals only. Recent rows are blocked because the native meter counts the last 30 days by creation time. |
| Four chart accounts, three journals and six lines | Preserve the legacy account type as native kind. A GBP 123.45 opening and its later reversal contribute to the correct dates. A manual 0.005 GBP per JPY records JPY 150 as 75 pence. Archived accounts remain in the trial balance. |
| One period lock and one journal audit event | Rebind poster, setter and actor via the same two Kit identities. Check book and subject ownership. Retain the payload text including whitespace. |
| Four daily FX observations | Preserve decimal text, currency, provider and timestamps independently of the manual rate. No quote lookup or repricing occurs. |

The runner checks both binary and JSON API requests with two synthetic identities, anonymous rejection and cross-book denial. It injects conflicting ownership, stale and active provider state, invalid marks and integer overflow. Conversion and the inverse comparison share a transaction. Each row is compared by ID including nullable fields. Timestamps use UTC, structured JSON is compared by value and raw response text is rejoined from the source. A substituted memo and a changed archive must both fail. After the first database is dropped, the runner imports the temporary checksum-verified projection into a second database with newly enrolled identities and repeats the reads. This covers the fixture only. The digest in memory is a test assertion, with no independent signature, durable archive or offsite copy.

### Ledger boundaries

The ledger fixture accepts only owner-posted manual GBP history, GBP identity lines, manually valued JPY lines and exact linked reversals. It requires contiguous positions, same-book accounts, balanced base amounts, original quote provenance and one reversal per reversed entry. Changes to the audit subject, lock owner, line amount, posting identity, exchange rate or mirrored line abort the load. Roles shared with other users, unknown system accounts, bank links and other audit actions require separate mappings.

The native client reads the chart with and without archived accounts, pages by date and ID, reads the period lock and checks both sides of the reversal date. Through January 31 the two sides each total 12,345 pence. Through February 1 they each total 24,690 pence and both account nets are zero. This is historical read parity. New foreign postings, live reversal mutations and lock enforcement under concurrent writes need a separate write-path rehearsal. Keep the candidate read-only.

## Database startup

PostgreSQL uses the Kit registry and embedded migration snapshot. The initial SQL matches the native DDL. Repeating unconditional schema creation previously collided with the change sequence on restart. The fixture checks a conflicting untracked wallet table retains its sentinel, then verifies restart with populated data and exactly one registered baseline. Never mark an existing database as migrated just because the table names look similar. The baseline has an irreversible marker. For later changes, generate a new migration and update the embedded checkpoint and inventory test. Keep SQLite development bootstrapping separate.

Account merge collisions on membership, provider settings, billing identity, user settings and preview limits require custom handling. There is no automatic merge hook. Keep merges disabled pending an explicit policy for every collision, including duplicate roles and independent billing histories.

## Stop conditions and recovery

1. **Complete offline conversion first.** The other 50 source tables are outside the fixture. Extend the manifest and inverse adapters for transaction-backed and shared journals, market-priced entries, transfers, imports, other audit subjects, documents and object bytes with per-tenant digests. Preserve encrypted originals. Test corrections and post-snapshot deltas, including deletion and replay idempotency. Fix timestamp ties and undated pagination before using activity pages for exhaustive export.
2. **Separate history from live state.** Preserve a read-only representation before accepting real wallet identifiers. Block preview, connect, sync and disconnect for archived holdings. The current native code can report sync success without a provider read. Reconcile wallet cursors, descriptors and limits before any rescan. Verify native sign-in delivery and signing configuration separately. Revoke prior access tokens, sessions and grants with owner authorization, then require fresh enrollment, consent and tested membership mapping.
3. **Require owner approval for external work.** Start with a designated isolated managed target, synthetic identities and provider sandboxes. Verify key custody, mail, OAuth redirect and token revocation, provider reauthorization, import objects and scanner behavior. Reconcile pending and settled reservations against usage and the provider ledger. Independently attest customer mappings, entitlement periods, challenges and webhook replay. Do not infer a subscription or a refund from usage.
4. **Before any real transition**, require a separately authorized snapshot and restore drill for database, objects, keys and identity mapping. Preserve the original system and freeze writes. Verify row digests, balances by currency and tenant, access denial and provider reconciliation on an isolated restored copy. Any discrepancy stops the transition.
5. **Recovery** keeps the original authoritative while reads are tested. Before new writes, abandon the candidate and resume the preserved source after verifying the freeze boundary. After new writes, keep both systems frozen, archive the new delta and replay only reviewed inverse mappings on a separate restore. Compare records and reconcile external effects before switching. Hold for manual review if any operation lacks a safe inverse. Never run destructive down SQL, double-send a charge or reconnect a wallet as part of rollback.

This exercise provides no evidence of a managed restore, provider connectivity, production release or deployment readiness.
