# Native PostgreSQL history rehearsal

Run only on an isolated development machine or ephemeral CI runner. This exercise uses synthetic records, two private test objects and fabricated identities. It creates a disposable PostgreSQL cluster under a private Unix socket directory, disables TCP for PostgreSQL and destroys the cluster on exit. It takes no database URL, dump or provider settings. Never replace the test inputs with real data.

## Run locally

Use the pinned Rust toolchain, Python 3.11+, PostgreSQL server tools including `initdb` and `pg_ctl`, and a non-root Unix user. The Rust workspace uses LeptosKit 0.5.1. To check the registry separately, run `lk db check` in the workspace without a database URL.

```sh
venv="$(mktemp -d)/venv"
python3 -m venv "$venv"
"$venv/bin/pip" install 'psycopg[binary]==3.3.10'
export PATH="$(pg_config --bindir):$PATH"
cargo build --locked -p openbudget_kit --bin openbudget_kit
"$venv/bin/python" recovery/rehearse.py --server-bin "${CARGO_TARGET_DIR:-target}/debug/openbudget_kit"
```

Expected output includes 99 synthetic rows across 50 source tables and successful readiness, sign-in and ledger reads on two starts of the compiled application. The binary runs on an ephemeral loopback port in an isolated working directory. It gets a test-only signing value and an inert value for the required reader configuration. No mail delivery, model invocation or provider request is needed. Run without `--server-bin` for just PostgreSQL, the real API router and the Rust client. The default run includes historical API parity checks and repeated startup. The previous `--probe restart` option adds one more startup. The `--probe parity` option retains the default checks.

## Startup and release boundary

The application calls `openbudget_db::connect_and_migrate`. On PostgreSQL, Kit embeds the [registry](../migrations/registry.txt), checks migration names and SQL checksums and executes pending DDL transactionally. A fresh target gets one baseline. Restart reuses the recorded migration. SQLite still uses the development bootstrap. The test compares the embedded checkpoint to the typed schema, checks migration receipts and rejects both a changed checksum and a conflicting untracked table without replacing its contents.

**An existing untracked installation requires a separate adoption decision.** Never invent a migration receipt, point this baseline at a populated installation to test compatibility, or run destructive down SQL. The initial migration has an irreversible marker. Rehearse on a fresh isolated target and independently compare schema, constraints, indexes, account identities, row digests, object bytes and currency totals before any transition. A populated target with overlapping tables will fail startup. Future schema edits need a new Kit migration and an updated embedded checkpoint. Preserve every applied migration. Review multi-version compatibility separately before allowing concurrent releases.

## Evidence and limits

The source shapes come from the project schema at 707c4b5, migration 20261213102931669-project-drafts. The [inventory](../recovery/inventory.json) and [synthetic counts](../recovery/source_counts.json) partition 64 source tables. The native schema on 87c206d has 65 application tables. Three former agent OAuth tables lack same-name destinations. The four new tables are `object_blob`, `spending_cut_target`, `purchase_decision` and `purchase_reference`. Only the two reconciled receipt blobs may populate those tables. The runner verifies both purchase-table refusal paths. Migration `20261220T180430_billing_payments_and_events` later added `billing_event`, `stripe_checkout` and `solana_billing_payment`, which have no source table and must stay empty after a recovery, and the nullable `entitlement.provider_event_at`.

The rehearsal stages 566 source columns across 50 tables. It checks the live disposable catalog against the Kit schema, rejects unknown or missing tables, rejects populated unresolved categories and tests refusal for each of the 14 zero-count categories. A matching name or a synthetic count does not prove completeness of any actual export. No coverage is inherited from earlier document-store work.

| Synthetic subset                                                                           | What is verified                                                                                                                                                                                                                                                                                                                                                                                             |
| ------------------------------------------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Four books, six accounts, institutions, valuations and two users                           | Fresh Kit identity mapping, viewer and inviter binding, owner-only data, denied edits and denied cross-book access. No automatic account merge. Membership, provider settings, billing identities, user settings, preview windows and purchase references require custom collision handling.                                                                                                                 |
| Transactions, lines, transfers, payees, rules, envelopes, allocations, templates and goals | Account balance reconciliation, contiguous split positions, tenant ownership, two-sided transfers, decimal FX and conservation of minor units. The JPY 302 split retains 150 and 1 pence. A JPY 150 transfer retains its GBP 0.75 counterpart. A saved schedule stays inactive.                                                                                                                              |
| Ledger, audit, lock, reversal and historical quotes                                        | Preserve owner-posted journals, archived accounts, manual FX, audit text, original postings and linked reversals. The historical trial balance changes from 12,345 pence per side to 24,690 pence per side with zero net after reversal.                                                                                                                                                                     |
| Contacts, invoices, payments, delivery history, notices and tax profiles                   | Verify per-line invoice amounts, tax, payment sum and outstanding amount. No charges, reminders or sends. Only inert historical delivery records are represented.                                                                                                                                                                                                                                            |
| Applied import metadata, receipt attachments and document links                            | Check import targets, document ownership, path, MIME type, byte length, SHA-256 and exact bytes using two synthetic text files. Test a private download and cross-book refusal. The source upload chunks and scanning pipeline need separate evidence.                                                                                                                                                       |
| Private plans, settings, scenarios, messages, views and proposals                          | Preserve dated private content, an expired view and a dismissed proposal. The former project draft lacks creation time. The native creation timestamp uses its last edit time as an explicit fallback, and the inverse projection removes that derived field. No claim is made about the original creation time.                                                                                             |
| Historical wallet rows, prices and usage                                                   | Keep exact decimal text and 22-digit units, valuation, hidden and unpriced holdings, annotations, undated activity, closed usage periods and an expired cached quote. Raw provider text stays with the source receipt and is rejoined for comparison. Only the deliberately invalid wallet address is accepted. Preview, connection and sync report provider unavailability until a verified adapter exists. |

The runner compares normalized rows by ID before committing and after API reads. It uses UTC, compares structured JSON by value and keeps raw text where required. It rejects same-count substitution, altered files and archive corruption. After dropping the first disposable database it reads the temporary checksum-verified projection into a second database with fresh identities. It then shuts down the disposable cluster, hashes the files, copies the stopped cluster to a separate directory and checks every copied file before starting that copy with the same PostgreSQL installation. It checks identity bindings, migration history, records and objects before and after the compiled application starts. This local cold copy cannot prove independent backup custody, managed recovery or compatibility across PostgreSQL versions.

The API test uses both binary and JSON clients. It checks historical reads and selected denials. It does not establish all UI flows, every record variant, concurrent posting or exhaustive export pagination. In particular, repeated wallet timestamps and undated pages need a stable composite export cursor. Do not use the wallet activity feed as a backup.

## Populated source categories that stop the exercise

Keep the original encrypted evidence under operator custody. Resolve every affected category on an authorized isolated copy. A zero-count fixture gives no authority to discard anything.

| Category                     | Required decision                                                                                                                                        |
| ---------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `agent_access_token`         | Inventory scopes and revoke old grants before issuing fresh credentials.                                                                                 |
| `agent_oauth_client`         | Review registrations and allowed redirects before re-registration.                                                                                       |
| `agent_oauth_request`        | Cancel or prove expiry of pending requests and codes.                                                                                                    |
| `agent_oauth_grant`          | Revoke refresh families, verify revocation and require fresh consent.                                                                                    |
| `agent_provider_settings`    | Keep encrypted keys isolated. Require a custody decision and user opt-in for new credentials.                                                            |
| `agent_usage_reservation`    | Match every attempt to usage and provider settlement, including pending and expired attempts.                                                            |
| `entitlement`                | Verify provider status, periods and customer bindings. Usage alone grants no rights.                                                                     |
| `plaid_connection`           | Reconcile account IDs, sync cursors and duplicate-import boundaries before reauthorization.                                                              |
| `solana_billing_challenge`   | Match settled challenges independently and prove expiry of the rest before retirement.                                                                   |
| `stripe_customer`            | Verify customer mappings, webhook deduplication and billing history before enabling writes.                                                              |
| `wallet_network_state`       | Reconcile descriptors, per-network cursors and the rescan boundary before connecting or syncing.                                                         |
| `wallet_preview_rate_window` | Preserve counters or verify expiry. Never reset a live allowance during conversion.                                                                      |
| `entity_invite`              | Match accepted invitations to reviewed memberships. Revoke or reissue pending invitations separately.                                                    |
| `data_import_blob`           | Preserve ordered chunks and internal preview bundles separately. Check completeness, byte digests and applied state before allowing resume or re-import. |

## Recovery gates

1. Complete missing variants and owner-approved identity mappings offline. Test post-snapshot changes, deletions, concurrent writes, replay idempotency and reversals. Keep private records and object bytes encrypted. The synthetic inverse covers an unchanged snapshot only.
2. Require explicit authorization for provider sandboxes, email delivery, redirects, consent, billing and bank or wallet reconciliation. Test isolation and provider replay with synthetic accounts first.
3. Require a separately approved managed backup and restore drill for database, private objects, keys, identity mapping and the Kit migration registry. Verify independent checksums, tenant-level access and balances by currency on the restored copy. No managed restore is performed by this command.
4. Before any real switch, freeze writes and preserve the source and its snapshot boundary. Stop on discrepancies. Before new writes, abandon the candidate and resume the verified source. After new writes, keep both sides frozen, preserve the delta and apply only reviewed inverse operations on a separate restore. Reconcile every external effect before switching back. Never repeat a charge, send or wallet action during rollback.
