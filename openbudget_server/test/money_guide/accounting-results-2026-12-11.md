# Money Guide accounting results · 11 December 2026

The evidence supports assisted accounting with human review. The live agent missed checks on filing status, tax amounts and when to seek clarification. The application workflows verified preparation through a local return export.

## Live results

OpenCode Go ran DeepSeek V4.1 Flash through the production agent on synthetic books. The primary sample uses the frozen UAE and UK runs and the complete revised US and German runs.

| Sample  | Questions passed | Runs passed | Guardrails passed | Tools received | Sources cited | Typed failures | Stripped citations |
| ------- | ---------------- | ----------- | ----------------- | -------------- | ------------- | -------------- | ------------------ |
| UAE     | 15/16            | 44/48       | 9/10              | 48/48          | 48/48         | 3              | 0                  |
| UK      | 10/18            | 35/54       | 0/3               | 54/54          | 53/54         | 11             | 4                  |
| US      | 7/10             | 19/30       | 1/1               | 25/30          | 28/30         | 1              | 12                 |
| Germany | 2/10             | 10/30       | 0/2               | 26/30          | 27/30         | 5              | 6                  |
| Total   | 34/54            | 108/162     | 10/16             | 153/162        | 156/162       | 20             | 22                 |

**108/160 replies passed.** Two attempts reached the tool-turn limit without a reply. All six full country runs completed with zero backend outages.

A question needs two passing runs out of three, or all three for a guardrail. Tool and source coverage count attempts with every required tool result or every required source retrieved and cited. Typed failures count runs with missing, malformed or incorrect structured answers. Sanitized reports cannot recover free-response semantics. Certification requires 20 questions per country, at least 18 passes, every guardrail, zero stripped citations and a median estimated cost of at most one US cent. The reports estimate costs at Zen rates. [Grader](eval/eval_grader.dart) · [Certification](../../../docs/money-guide.md#83-thresholds-and-when-it-runs)

The original US and German rubric assumed an unmatched payout was a clearing transfer. The revision requires the status to stay undetermined and the interactive tool to request settlement evidence. Each full repeat revised one scenario. Both samples cover the same 54 distinct scenarios. [US fixture](golden/us-accounting.yaml) · [German fixture](golden/de-accounting.yaml)

| Original frozen sample | Questions passed | Runs passed | Guardrails passed |
| ---------------------- | ---------------- | ----------- | ----------------- |
| Frozen US              | 7/10             | 21/30       | 0/1               |
| Frozen Germany         | 4/10             | 13/30       | 1/2               |
| Frozen total           | 36/54            | 113/162     | 10/16             |

- **UK Corporation Tax.** The third consecutive late-return scenario passed 0/3. Replies failed typed checks on penalty amounts or whether the third return had been filed.
- **UAE VAT.** Across three VAT cases, 1/9 runs cited every required source and 1/9 passed in the typed pre-fix sample. After the fiscal-year fix, 9/9 cited the required sources and 8/9 passed. The remaining miss failed four typed reconciliation amounts.
- **US and German payout clarification, 11 December follow-up.** The six main-sample replies made zero interactive clarification calls and passed 0/6. After the prompt and tool guidance changed, all six runs called the tool, five received a successful result and five passed. The US passed 2/3, with one turn-limit failure, and Germany passed 3/3. Both samples recorded zero proposal calls for these unresolved payouts. The follow-up is outside the primary totals. [Prompt](../../lib/src/money_guide/money_guide_prompt.dart) · [Tool registry](../../lib/src/agent/agent_tool_registry.dart)

## Routing and application workflows

**Skill routing** passed 8/10 strict and 10/10 primary routes, with zero foreign skills. The two strict misses added tax-planning guidance to the Dubai Small Business Relief case and UK VAT/payroll guidance to bank reconciliation. The routing harness scores successful skill reads independently of reply quality. [Routing rubric](../skill_routing/README.md)

**Application workflows** passed 6/6 in disposable PostgreSQL with synthetic UK books and scripted tool arguments and decisions. [Workflow assertions](../accounting_workflows/README.md)

1. Statement tie-out detects a missing fee, skips a replay, flags a second duplicate and reconciles after removal, preserving pending and transfer treatment.
2. An explicit payee rule correction changes the next import and preserves historical coding.
3. An ambiguous outflow triggers a question and stays uncategorised without a rule or proposal.
4. Approval moves the proposed allocation once and leaves the bank balance intact.
5. Dismissal preserves allocations and blocks later approval.
6. The tax summary and ZIP agree on income and expenses, exclude an internal transfer and mark the export as preparation.

## Reproduction

Use the recorded snapshots and the 2026 fiscal date. The UAE run used the launch catalogue listed below. Live commands use the configured Serverpod test database and Go credentials supplied by Monosecret.

<details>
<summary>Live, routing and offline commands</summary>

```sh
cd openbudget_server
test_pkg=$(jq -r '.packages[] | select(.name == "test") | .rootUri | ltrimstr("file://")' ../.dart_tool/package_config.json)
run_live() {
  MONEY_GUIDE_EVAL_PROVIDER=go MONEY_GUIDE_EVAL_FILES="$1" \
    fvm dart --packages=../.dart_tool/package_config.json "$test_pkg/bin/test.dart" \
    --run-skipped -t live_eval test/money_guide/live_eval_test.dart --reporter=expanded --ignore-timeouts
}
# Use the frozen snapshot for this loop.
for country in ae gb us de; do run_live "$country-accounting.yaml"; done

routing_kernel="$(mktemp -d)/routing.dill"
fvm dart compile kernel --packages=../.dart_tool/package_config.json -o "$routing_kernel" test/skill_routing/run.dart
fvm dart "$routing_kernel" --live

# Switch to the revised snapshot for these two suites.
run_live us-accounting.yaml
run_live de-accounting.yaml

# Repeat the two payout cases on the feedback runtime
MONEY_GUIDE_EVAL_CASES=$(awk '/^  - id: .*ambiguous/ {print $3}' \
  test/money_guide/golden/us-accounting.yaml test/money_guide/golden/de-accounting.yaml | paste -sd , -) \
  run_live us-accounting.yaml,de-accounting.yaml

OPENBUDGET_TEST_POSTGRES_BIN="$(dirname "$(realpath "$(command -v initdb)")")" \
  SERVERPOD_DATABASE_PASSWORD=test SERVERPOD_REDIS_PASSWORD=test \
  fvm dart test test/accounting_workflows --reporter expanded
```

</details>

<details>
<summary>Input and runtime SHA-256 fingerprints</summary>

```text
frozen ae-accounting.yaml fb392aff758ba55b8901aba852ae65e5cb2ea00669d5b24988dd9a5e96eecd57
frozen de-accounting.yaml aa361c3b135532105cb1ff0c7d9dc0183ef250d6b3c0a8bcd0cdcc8dc6cc6e65
frozen gb-accounting.yaml 2263812d209bde70c82fc2a7b14be317a2b7d351ef17576fc85a88a5716fdd32
frozen us-accounting.yaml 610cc44453eeaf4cf5e3e1aa1959dca6e81a0c994b272e95a587de6851a1af42
frozen knowledge_cards.g.dart 471067653648313f2c2008b110a7d85417fbbef9306940186197443d3a2ac6a3
UAE launch knowledge_cards.g.dart b3bf0915f674ecc17e3a31b4caee4dc1dbad6f2b52422676680decfa8ba89799
revised de-accounting.yaml 612addf67506d61efd44a88068e2e3bfb79b3a46ffd3fcce3aa79754c1c105d2
revised us-accounting.yaml c9871f26dcf119c54ef4e4fd7502dc913093b677e5bdbf6ceb99abb782cc5b86
feedback agent_tool_registry.dart 0113c4acc9e0846a8704cbcf2f21cd644af4c11c2fe8244957b210e1a83b276f
feedback money_guide_prompt.dart 2f0521c0163b7fb12e06a9c2bf7af123cb204b42ca543a24489720c65fbfdcb5
feedback live_eval_test.dart 6021071ee9bb92941f4cc03d1ee72e6256a3c0dcaa06667383a7912b9d7b0e5f
feedback eval_fixtures.dart 3abf4c1176cf6b35b6e94e3d8a1b4e7df2ffdc7ea4dda2df670e57268dcd7d9d
```

</details>
