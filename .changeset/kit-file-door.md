---
openbudget_app: feat
---

# Add one file door for dropped, pasted and picked files in the Rust app

- **Recogniser.** `services::intake` recognises a file or pasted text locally and deterministically from its first bytes, extension, declared type and, for text, the CSV header and rows (`import_csv::sniff`).
  - It returns a closed `Recognition`: `One`, `Either` (two plausible readings, the likelier first), `TooLarge` (naming the limit) or `Unusable`.
  - A `Reading` is a bank-CSV `Statement`, a `Receipt`, or `NotYet` (statement PDF, screenshot, spreadsheet, OFX/QFX/QIF/MT940/CAMT, HEIC, email).
  - Every source produces the same `Recognition`, so a model-based reader can be added later as one more source without changing the panel.
- **Door state and panel.** `components::intake` keeps the door's state on `Session` and decides what it says and offers through a pure `plan()`. It draws the panel as a new `ledger_layout::Form::Dialog`: a centred 440-point panel from 900 points, and a bottom sheet below that.
- **Hand-offs.** Each hand-off opens an existing review:
  - `RegisterMemory::hand_over_csv` hands a CSV to the import sheet, which starts its review at once or opens on column matching.
  - A new account made for a CSV continues to its import.
  - `receipt_entry::hand_over` opens the receipt review with the file chosen; nothing is uploaded.
  - Closing the import or new-account sheet drops a pending CSV.
- **Browser listeners and per-screen drops.** The browser's drag, drop, paste and file-input handling lives only in `intake/browser.rs`, behind the web gate, and a source test enforces it.
  - It replaces the register's and the receipt page's own window drop listeners.
  - Those screens now register as waiting for a CSV or a receipt, and take that kind of file straight from a drop or a paste.
- **Overlay.** The drop overlay follows a drag-depth count, so it does not flicker, and it ignores drags that hold no files. It refuses drops outside a budget and says why.
- **Native hosts.** Native hosts get the picker and the camera. LeptosKit has no window file-drop event at the pinned revision.
