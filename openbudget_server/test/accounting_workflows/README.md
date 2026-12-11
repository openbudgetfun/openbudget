# Accounting workflow evals

Run from the server package with PostgreSQL available on `PATH` or with `OPENBUDGET_TEST_POSTGRES_BIN` pointing at its `bin` directory. The placeholder values satisfy Serverpod's test configuration before the harness switches to the disposable cluster and disables Redis.

```sh
cd openbudget_server
SERVERPOD_DATABASE_PASSWORD=test SERVERPOD_REDIS_PASSWORD=test \
  dart test test/accounting_workflows --reporter expanded
```

The six cases use synthetic GBP sole-trader books in a freshly migrated, loopback-only PostgreSQL cluster. Each case has its own entity. Transactions, rules, allocations and proposal decisions use the application endpoints. The tax case also runs the production ZIP builder in memory. Money assertions use integer minor units and the exact decimal strings the export writes.

1. **Statement tie-out.** A missing fee produces a −2,500 difference. Replay skips the repeated statement ID. A duplicate with a different ID produces a +12,500 difference and appears in the review candidates. Removing it reconciles four rows to 65,000 with no adjustment. A pending 1,800 outflow stays outside that total, and the 20,000 transfer peer in savings stays cleared.
2. **Repeat categorisation.** The user corrects an existing line and updates the payee rule. A later 800 outflow inherits the new envelope and an earlier transaction retains its original coding.
3. **Ambiguous transaction.** The transaction search finds the 4,875 outflow and the question tool returns a user-facing question. The outflow remains in the uncategorised queue with no rule or proposal.
4. **Approval.** The proposed 2,500 move takes effect after approval. The source and destination allocations become 7,500 and 3,500. A repeat approval fails and the bank balance remains 13,000.
5. **Dismissal.** Dismissing the proposed move preserves the existing allocations of 10,000 and 1,000. A later approval attempt fails.
6. **Tax preparation.** The tool and local export reflect 240,000 income and 10,000 business expenses from saved records, excluding an internal transfer. The export identifies itself as a summary for preparing a return.

## Blocked capability

**External filing and authority receipt are blocked.** The [tax endpoint](../../lib/src/tax/tax_endpoint.dart) exposes a report, deadlines, a summary and a download link. The [assistant tool registry](../../lib/src/agent/agent_tool_registry.dart) exposes tax reads and coding proposals. The [export builder](../../lib/src/tax/export/tax_export_zip.dart) describes the ZIP as preparation and explicitly says OpenBudget does not file. There is no submission or receipt path in these surfaces, so there is no passing filing assertion.

## Companion live scenarios

The separately maintained 54 live golden scenarios exercise model decisions and responses. This suite supplies fixed tool arguments and user decisions to verify persisted application effects. It does not evaluate whether a model chooses to ask the question, proposes the appropriate action, learns from conversational feedback or rejects a claim about filing. Here, repeat coding comes from an explicit payee-rule update. The tax case builds the ZIP bytes locally and requires no signed download, provider token or external submission.
