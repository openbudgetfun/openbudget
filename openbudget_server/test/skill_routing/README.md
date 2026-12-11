# Accounting skill discovery eval

The eval measures whether Go DeepSeek V4.1 Flash selects and opens repository
skills for synthetic questions from the four Money guide accounting suites.
The fixed case IDs and grading rules live in `routing_benchmark.dart`. The
case input contains the fixture's entity kind, country and currency
plus the exact golden question. Every case sees the same catalog. The model
receives only the introduction of each skill it opens, capped at 768 characters.

The ten cases cover direct filing or overdue returns in all four countries,
bank reconciliation, planning, and jurisdiction boundaries. The Dubai
Small Business Relief case explicitly excludes US status. Selecting the US
federal skill there fails. The Dubai VAT reconciliation and UK
salary-versus-dividend cases allow either of two primary routes because
their scopes overlap. The California return case accepts abstention or
the federal skill, whose scope includes identifying state-return requests.

Each case reports missing routes, foreign routes, irrelevant skills and the
status of each observed call. Only a successful read satisfies a required
route. Unknown names and malformed arguments are redacted. The model's
prose has no effect on the grade.

Run from `openbudget_server/`. These commands use local test responses and
validate the integrated fixture and skill files respectively.

```sh
fvm dart test test/skill_routing/skill_routing_test.dart --reporter expanded
fvm dart run test/skill_routing/run.dart --check
```

After integrating the four accounting suites and `uae-company-tax`, run the
live eval with the existing `OPENCODE_API_KEY` injected by Monosecret. The Go
runner prefers `OPENCODE_GO_API_KEY` when set.

```sh
monosecret run --file "${MONOSECRET_FILE:-$HOME/monosecret.toml}" \
  --include OPENCODE_API_KEY --reason "Accounting skill discovery eval" -- \
  fvm dart run test/skill_routing/run.dart --live
```

The live command emits one JSON line per case and a final count. Each case
starts a fresh Go session with up to three completions. Re-run the same command
to repeat the sample. Exit status 1 indicates a setup or transport failure.
Exit status 2 indicates a completed run with at least one routing failure.
Requests, replies, skill excerpts and credentials stay out of the report.
