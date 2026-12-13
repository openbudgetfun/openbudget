# Cloud cutover review

**Keep this branch in draft. Do not switch traffic.** A fresh, isolated Kit environment can exercise core flows. Existing users and data cannot all move yet. The deletion of the old tree makes a merge operationally significant. Keep the previous build and its source at a recorded commit available for recovery.

## Architecture

The [inventory](port-inventory.md) was taken at 40ee232 before removing the previous projects. This branch incorporates the subsequent reader, mail, MCP and client performance work through 84b6960 (#472 and #474). The original history stays intact.

The [0.5.0 release](https://github.com/leptoskit/leptoskit/tree/f50327d624c380005ee11c5ddee2493d5f2d48de) and its [Commonplace](https://github.com/leptoskit/leptoskit/tree/v0.5.0/examples/commonplace) and [MCP budget](https://github.com/leptoskit/leptoskit/tree/v0.5.0/examples/mcp_budget) examples inform this design.

- Run from `openbudget_kit`. One Rust web process serves Leptos server rendering, hydration, static bundles, probes, API and MCP. Web calls use the current origin. The native hosts retain platform bridges and need separate API-origin, distribution and store verification. Native client defaults still target the published service. Never run those builds against real accounts for acceptance.
- Kit Auth owns email challenges, password hashing, sessions, refresh and account identities. The app's multi-step client calls a small adaptation layer around Kit APIs. Kit's signed-in extractor supplies the account UUID. Web and native currently use bearer sessions. Review browser token storage, password recovery, MFA and disabled new-device confirmation before rollout.
- Kit DB migrations create the auth schema and application tables. Ownership and membership are relational. Domain records are keyed by book, kind and UUID with JSON payloads. Serialize a command under its book row lock, check membership, resolve child IDs within the book and commit changes together. This loads an entire book and clones its records. Profile large imports, concurrent users, indexes and lock contention before operating at scale. Add database-level constraints and compare role and permission cases against the old service.
- Kit MCP, Agent UI and the app call the same Rust handlers. Hashed personal grants have read, propose or write access, independent of book permissions. Requests recheck the grant and account. Saved views expire after 90 days and require their creator. The optional reader's separate 20-second authority cache needs a revocation review before enabling it. The invoice mail route and reader are off without configuration. Leave them off here.
- Kit's generated schema and SQL are tracked under migrations. The web host invokes startup migrations. The Cloud worker builds from the app directory, so runtime inputs and compiled data must live inside it. The archive test uses Kit's pack and unpack implementations plus offline Cargo workspace resolution. This checks the source boundary. It cannot validate a remote worker, a live OCI rollout or operator access.

## Parity review

| Area | Implemented in this branch | Gap before production |
| --- | --- | --- |
| Identity and sharing | Email proof, password login/reset, rotation, logout, budget members, invitation token, role changes, removal | Identity linking, social providers, delivery of invitations, account settings, deletion, export and session migration. Review recovery, anti-abuse, consent and revocation. |
| Budget | Create and archive, categories, envelopes, goals, assignments, transfers between envelopes, overspending, templates and month copying | Full entity editing and deletion, linked entities and reference behavior for unusual fiscal calendars, foreign currency and month boundaries need verification. |
| Life goals | Seven goal templates, three-month cash flow, monthly payments, envelope-backed targets, preference answers, income ideas and country-filtered pay tables | Cash-flow estimates use monthly net activity. Spending suggestions, debt adjustments, rounding and growth illustrations need differential tests. Recheck the original 6 December reference data and secondary sources before publication. |
| Register and reports | Transaction-backed accounts, splits, manual FX, same-currency transfers, reconciliation, recurring items, spending, age of money and single-book net-worth history | No valuation feeds, market rates, consolidated reporting, transaction rules, automatic scheduler, full transfer editing, bank sync or wallet services. Net worth flags currencies without rates. |
| Ledger | Chart templates, account mapping, checked drafts, posting, reversal, period locks, trial and audit reads, single-line imported bank journals with duplicate and revision checks | No claim of complete bank matching, document evidence, audit equivalence or statutory outputs. Test concurrency and every role before adoption. |
| Import | Transaction batches, deduplication, one ordinary CSV file per job, preview and apply up to 10,000 rows | Missing vendor-specific importers and YNAB API. Validate many-file histories, ambiguous dates, currency, transfer matching, idempotency, counts and large-job recovery. |
| Money Guide | Persisted conversations with local plan summaries, optional compatible chat provider, sourced cards, move proposals, [40 catalog tools](../integrations/openbudget/TOOLS.md), Kit view guide, saved views and monthly scenarios | No public OAuth authorization server, full provider tool loop, private inference, usage enforcement or paid entitlement. Some discovery metadata still describes OAuth. Do not publish connectors. Review consent and data retention before providing any model key. An optional provider request currently holds a book lock. Project forecasting and debt models remain incomplete. |
| Other workflows | Notice and preference records, reader and mail primitives, existing Rust screens, help and legal pages | Tax, invoices, tax exports, purchases, Imagine, subscriptions, document storage and receipt processing lack complete services. Some screens call unsupported methods. The previous marketing site and distribution pages need parity. Legal pages preserve earlier wording and need a factual review, especially deletion and payments. |

An existing screen or client test with a fake transport is not evidence of a complete workflow. Unsupported calls can fail with 404, 405 or 501. Check the [baseline list](port-inventory.md) per method, type, role, state change, error case and side effect. Differential fixtures and independent review of financial results are outstanding.

### Forecasting dependency

[Draft #471](https://github.com/openbudgetfun/openbudget/pull/471) is separate. Reviewed through [e12e5ff](https://github.com/openbudgetfun/openbudget/commit/e12e5ffb7cff3e8f1b56fb0ca4dccbeb8bcc413b), including its prompt budget, lighter forms, Projects navigation and report focus changes. Its dated cash-flow engine, private project drafts, revision checks, editor, project baseline, save and forecast tools and tests are absent from this cutover. Keep that branch and its tests. Once the final diff is agreed, port the dated engine and golden cases, map draft owners and revision checks, transplant the Rust editor and wire tools with the corresponding read/propose grants. Reconcile both branches and rerun the guide, permission and project fixtures before approving either combined release. No resolution of that PR's server test is claimed here.

## Data safety and recovery

1. Work in an empty disposable database. Run the [local checks](../openbudget_kit/README.md), including [the synthetic rehearsal](../openbudget_kit/recovery/rehearse.py). It creates a randomly named database on loopback, applies the registered Kit SQL, injects a balance mismatch, an unsupported kind, unsafe minor units, a template pointing into another book and a goal with a mismatched envelope target, verifies refusal and rollback, imports the corrected fixture, checks book/identity and amount assertions and confirms the import cannot run twice. It drops only that database.
2. [Forward SQL](../openbudget_kit/recovery/forward.sql) accepts two temporary tables in the same session. Supply `identity_map(legacy uuid primary key, kit uuid unique not null)` from independently verified, active Kit accounts. Supply `source_rows(kind text not null, data jsonb not null)` from an authorized, immutable export with camelCase fields, UTC calendar dates, UUIDs and integer minor units. Re-enroll users, revoke old sessions and reissue grants separately. Never copy hashes, codes, private keys, provider settings or tokens. The synthetic fixture's direct auth inserts are exclusively for disposable tests.
3. Only the kinds explicitly accepted by the SQL can move. Unknown rows, unverified mappings, linked/valuation accounts, invalid cross-book references, mismatched totals, detached or inconsistent goals and a populated financial target block the transaction. Splits, template lines and journal lines become nested records and transfer legs retain their shared ID. The adapter does not establish full legacy compatibility. It cannot detect an export that omitted a table. Build and validate a complete extractor, per-kind manifest, identity and storage mapping, files and checksums, audit continuity and reverse replay first. Never drop an unsupported kind to get a green run.
4. Before any authorized cutover, verify a restorable snapshot of the current database, attachments and release in isolation. Freeze all writers, background jobs, webhooks and connectors. Record high-water marks, take final backups and import to a new isolated target. Keep the old database unchanged. Compare every table count, per-book balances, dates, FX, allocation carryovers, trial debits and credits, membership grants, private views and file digests. Fail closed on any difference. Confirm backups and rehearse restore and failback. None of these production steps has been performed.
5. Before accepting new writes, fail back by returning traffic to the frozen old release, confirming its checks and re-enabling only its writers. After new writes, freeze both systems and preserve both snapshots and logs. Reconcile and replay all accepted changes into a restored copy, independently verify totals and audit history, then authorize a switch. Without proven reverse replay, keep writes closed and recover forward. A Cloud image rollback does not undo data changes. A database restore overwrites newer writes.

### Local recovery evidence

The synthetic rehearsal covered SQL transaction rollback. A separate local recovery check used a stopped, disposable PostgreSQL cluster after importing the fixture. Copying the full data directory to a second instance preserved an ordered checksum across the book, eight entries, membership, two Kit accounts and two email identities. Both users reset passwords through a local mail sink. The release API returned the same £123.45 register and £73.45 ready to assign for January 2026 to the owner and viewer. The viewer could not create a category. Repeat the exercise on the actual managed backup format before cutover. This check cannot establish recovery of documents or later writes.

## Owner runbook for a future non-production rehearsal

These commands were checked against the released CLI help and [Cloud guide](https://github.com/leptoskit/leptoskit/blob/v0.5.0/docs/src/guide/41-leptoskit-cloud.md). Only local build, pack and test operations are in scope here. No Cloud login, project, deployment, endpoint or backup was verified. Cloud is an invite-only pilot. Confirm admission, operator URL, supported region, build and runtime workers, backup store, costs, outbound mail and a non-production origin first. There is no deploy dry-run flag. Avoid launch and unqualified deploy commands because the default environment is production.

The offline check resolved a rehearsal environment with Kit’s release planner and validated a simulated release specification with synthetic cluster and image metadata. The unpacked archive passed `lk db check` and `lk generate deploy --target docker` in a temporary directory. The generated container recipe uses esbuild 0.27.2, while CI and the local web build use 0.28.2. Verify the actual builder image, release health probes and split client assets in rehearsal. No container was built or published.

After reviewing this draft and completing the local checks, use a separate owner-controlled test project. Set LEPTOSKIT_CLOUD_URL, ORG, PROJECT and REGION for that pilot. Run from a clean checkout inside openbudget_kit. Project creation also creates a production environment, so skip that line when reusing an isolated test project. The link command edits the local manifest. Keep that edit private.

```sh
lk cloud login
lk cloud whoami
lk cloud project create "$PROJECT" --org "$ORG" --region "$REGION"
lk cloud link --org "$ORG" --project "$PROJECT"
lk cloud env create rehearsal --kind staging
lk cloud env list
```

Use the operator-confirmed rehearsal origin with no trailing slash for ORIGIN. Use environment-specific secrets from a private store. AUTH_ENCRYPTION_KEYS needs a named 32-byte base64url key such as a key named rehearsal followed by a colon and the encoded value. Preserve key history for rotation. OPENBUDGET_SMTP_URL must address a safe test sink with the configured sender. The managed database supplies DATABASE_URL. Never supply a production database URL or production secrets. Leave AI providers, reader, invoice mail and external integrations disabled.

```sh
lk cloud secret set AUTH_ENCRYPTION_KEYS --from-env AUTH_ENCRYPTION_KEYS -e rehearsal
lk cloud secret set OPENBUDGET_SMTP_URL --from-env OPENBUDGET_SMTP_URL -e rehearsal
lk cloud var set OPENBUDGET_API_URL "$ORIGIN" -e rehearsal
lk cloud var set OPENBUDGET_MCP_PUBLIC_URL "$ORIGIN/mcp" -e rehearsal
lk cloud deploy -e rehearsal
lk cloud status -e rehearsal
lk cloud logs -e rehearsal
lk cloud db show -e rehearsal
lk cloud db backup -e rehearsal
lk cloud db backups -e rehearsal
lk cloud deployments -e rehearsal
```

Verify the reported origin, /readyz, login, registration, reload, private data isolation, import preview, ledger totals, MCP discovery, scoped calls and revocation with synthetic accounts. Confirm a completed backup and restore into an isolated recovery rehearsal under operator supervision. For a compatible prior live image the owner can use `lk cloud rollback "$NUMBER" -e rehearsal` after checking the schema. Shared backups are on demand and require a worker backup store. See [Postgres](https://github.com/leptoskit/leptoskit/blob/v0.5.0/docs/src/guide/cloud/postgres.md). There is no production approval in this runbook.
