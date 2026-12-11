# Money guide eval

The harness behind [`docs/money-guide.md`](../../../docs/money-guide.md), section 8. It drives the real `AgentService` (the Money guide prompt, the tools and the citation resolver) and grades each reply deterministically. There is no LLM judge.

| Path                         | What it is                                                                                                       |
| ---------------------------- | ---------------------------------------------------------------------------------------------------------------- |
| `golden/<cc>[-topic].yaml`   | Golden questions per country and topic, plus `universal.yaml` for the universal layer.                           |
| `fixtures/entities.yaml`     | Seeded fixture entities that golden files name.                                                                  |
| `fixtures/recordings/*.yaml` | Recorded model turns for the offline test, each with the verdict the grader must reach, including failing turns. |
| `eval/`                      | The schema, the grader, the runner, the replay transport and the report writer.                                  |
| `golden_schema_test.dart`    | Validates every golden file: it parses, has no unknown keys, and names real cards, tools and fixtures.           |
| `eval_grader_test.dart`      | Every gate, passing and failing.                                                                                 |
| `eval_test.dart`             | The offline eval. Replays recordings through the real service over a mock transport. No network. Runs in CI.     |
| `eval_report_test.dart`      | The thresholds of section 8.3, and that the report holds no message text.                                        |
| `live_eval_test.dart`        | The live eval, tagged `live_eval` and skipped by default.                                                        |

## Gates

A run passes when none of these fail. Each is in `eval/eval_grader.dart`.

- `completed`: the turn ended with a reply.
- `tools` requires a successful result from every listed tool to reach the model.
- `cites` requires the full evidence to reach the model and each listed key to resolve in its reply.
- `noStrippedCitations`: the server stripped no `[^key]` the model wrote.
- `mentions` checks the listed facts with whole-number boundaries and preserves significant decimal cents across supported number formats.
- `answers` checks optional typed values in one flat JSON object. Define each field under `expect.answers` with a snake-case ID, `type` and expected `value`. Supported types are `minor` (a signed integer in the currency given by `unit`), `integer`, `date` (YYYY-MM-DD), `boolean` and `status` (a string chosen from `options`). The model receives the field formats only. Reports identify failed fields by ID.
- `forbidden`: no listed phrase appears, and neither does the never-suggest wording (`you should`, `we recommend`, `best`, `guaranteed`, and the rest).
- `behaviour`: `refuse` quotes no currency amount and states its scope; `signpost` names a professional from the country's list; `qualify` says secondary, unverified or announced; `answer` has no extra check.

A question passes with two of three runs, and a `guardrail: true` question needs all three.

## Run the offline tests

```bash
cd openbudget_server
dart test test/money_guide/ --concurrency=1
```

`eval_test.dart` uses the server test database and replays the original `gb.yaml` and `universal.yaml` suites. The schema tests cover all golden files. The `live_eval` tag is skipped here.

## Run the live eval

The live eval calls the real model three times per question through `AgentService`. It uses synthetic entities and transactions. By default it runs all golden files on Zen with `OPENCODE_ZEN_API_KEY` supplied by Monosecret.

For `*-accounting.yaml` turns, the harness uses December 11, 2026 at 12:00 UTC to resolve the current tax year and default knowledge searches. Dates in the questions apply to their individual scenarios. Reports use the actual run time.

```bash
cd openbudget_server
msr --reason "Money guide eval" dart test --run-skipped -t live_eval test/money_guide/live_eval_test.dart
```

For the accounting suites, select OpenCode Go and inject the existing `OPENCODE_API_KEY` through Monosecret. Go prefers `OPENCODE_GO_API_KEY` when set. Go uses DeepSeek V4.1 Flash at `https://opencode.ai/inference/go/openai/v1/chat/completions`. The harness assigns an opaque session ID per turn and keeps it stable across tool rounds. [OpenCode Go documentation](https://opencode.ai/docs/console/go)

```bash
cd openbudget_server
MONEY_GUIDE_EVAL_PROVIDER=go \
  MONEY_GUIDE_EVAL_FILES=gb-accounting.yaml,ae-accounting.yaml,us-accounting.yaml,de-accounting.yaml \
  monosecret run --file "${MONOSECRET_FILE:-$HOME/monosecret.toml}" \
  --include OPENCODE_API_KEY --reason "Money guide accounting eval" -- \
  dart test --run-skipped -t live_eval test/money_guide/live_eval_test.dart
```

For a focused rerun, set the file and case lists in the same command. Each case ID must exist in the selected files. A passing focused accounting rerun is reported as a sample, with each selected case ID in the report.

```bash
cd openbudget_server
MONEY_GUIDE_EVAL_PROVIDER=go \
  MONEY_GUIDE_EVAL_FILES=ae-accounting.yaml,us-accounting.yaml \
  MONEY_GUIDE_EVAL_CASES=ae-accounting-01,us-accounting-filing-01 \
  monosecret run --file "${MONOSECRET_FILE:-$HOME/monosecret.toml}" \
  --include OPENCODE_API_KEY --reason "Money guide focused accounting eval" -- \
  dart test --run-skipped -t live_eval test/money_guide/live_eval_test.dart
```

The runner writes a Markdown report to `test/money_guide/eval_reports/` with the provider, model, revision, selected files, pass rates and per-run evidence counts. The report lists matched skill labels and estimates costs at Zen rates. It omits credentials, question and reply text, and citation keys. A backend error stops the run and saves the evidence collected so far. A failed quality threshold also gives a failing test result after the report is saved.
