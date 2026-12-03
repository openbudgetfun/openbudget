# Money intake eval

The Rust `Intake` type describes evidence from a financial document and the budget changes worth reviewing. It uses the same ISO currency catalog and minor-unit range as the app's ledger, excluding the non-ISO BTC extension. Transaction amounts carry a magnitude, direction, status, and optional running balance. A second printed amount stays on the original row in its own currency. Native wallet units without a fiat value can leave the row amount absent. Receipt details line up with the app's existing receipt review suggestions. Actions are proposals and have no write path.

OpenCode discovers the skill at `openbudget_kit/.opencode/skills/money-intake/SKILL.md`. Supply the JSON schema with it. The eval loads the same skill deterministically as the temporary agent's instructions, so a tool call to load the skill cannot change the number of model turns.

Run from `openbudget_kit/`.

```sh
mbx test --locked -p openbudget-intake --all-features
mbx build --locked -p openbudget-intake --features live-eval --bin intake-eval
target/debug/intake-eval --schema
target/debug/intake-eval --validate
target/debug/intake-eval --validate-media
target/debug/intake-eval --preflight
msr --reason "Evaluate money intake on synthetic fixtures" target/debug/intake-eval --live /absolute/path/to/new-output-directory
target/debug/intake-eval --rescore /absolute/path/to/output-directory
```

The binary's live mode expects OpenCode 2.4.3, the Monosecret-provided Go credential, Typst, Poppler, and Tesseract with English and German data. If the media tools are missing, `nix shell nixpkgs#typst nixpkgs#poppler-utils nixpkgs#tesseract` can provide them. `--preflight` uses a synthetic placeholder credential and intercepts requests locally before inference. Normal Cargo runs never invoke the model.

The live run starts with three text fixtures. A PDF probe and a PNG probe inspect which media OpenCode includes in the provider request. A route uses PDF text extraction or image OCR when its media never reaches the model. The same stress set runs three times per skill revision, followed by three independent runs of every fixture on every selected input route. The stress set is reused for prompt tuning, so its scores are not an independent estimate of performance. The prompt sections after the two revision markers isolate the changes between revisions.

The runner renders the complete corpus and prepares its PDF or OCR text after the probes, before the lengthy stress and full matrices. If a local setup failure stops an existing run after the stress checkpoint and before any full-matrix calls, run `--prepare-full OUTPUT_DIR MEDIA_DIR` offline in a fresh temporary directory with the media tools available. This renders and verifies every attachment. In a separately authorized run, `--resume-full OUTPUT_DIR MEDIA_DIR` reuses the saved probes and scores and loads the media without launching any renderer. A saved provider error blocks this recovery path.

The runner works in a temporary project with a fresh OpenCode home, a single model, one step, and no tools. The plugin checks the outgoing transcript and strips the project header. It vetoes retries. A provider or transport error ends the run immediately. Per-attempt output, scores, and failure candidates stay under the requested output directory, while generated documents and OpenCode state are temporary.

Each JSONL line in `fixtures/` is one synthetic document and an expected answer. The long statement's multiline JSON keeps its row labels and expected values readable. Fixture locale selects OCR languages only. The model must derive any locale from evidence in the document. Normalized narration identifies rows for scoring. An expanded narration still matches when its date and amount agree. Separate metrics check narration, amount, sign, date, currency, running balance, original currency, pending status, and ownership. Unsupported-row counts can include a genuine row whose narration was substantially changed. Review the raw response before calling it an invention.

`--rescore` applies the same scorer to recorded first responses and writes separate tables and run records. The original evidence, timing, and token counts are preserved. Rescoring works offline and can read completed records during a live run.

The tests cover the schema, fixture integrity, and deterministic scoring. Live results are needed to judge model quality. The corpus tests clean synthetic text and generated page renders. It does not cover real scans with skew or damage, nor a production review interface.
