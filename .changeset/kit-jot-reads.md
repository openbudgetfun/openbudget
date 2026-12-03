---
openbudget_app: feat
---

# Model reading through Jot and the file door

- `services::reader` wraps `openbudget-reader-client`: submit, then poll every two seconds, with the session's token and one renewal on 401. `refusal` maps every `ProblemCode` to one of ten `Refusal`s through a match with no catch-all.
- The web origin is the app's own. Native builds read `OPENBUDGET_KIT_URL` at build time; without it, reading reports "not switched on here".
- Consent is kept per device: `localStorage` on the web, `leptoskit_plugin_store` on native. Nothing is submitted before it.
- `Jot` gains `read: Option<ModelRead>`, one read at a time with a serial so a stopped read's answer is dropped. `Pad::reading` chooses between the read's note and the line's.
- New note kinds `Consent`, `Working` and `Review`, built in `jot/note/reading.rs`. Model output reaches the screen only as the add note's blanks (an `Entry` built from the `Intake`), plain words (control characters removed, length capped), or a CSV handed to the door's existing import review. `Change` is matched exhaustively; model `summary` text is never shown.
- The door keeps the incoming `Material` (PDF, PNG, JPEG or pasted text) and offers `Act::Read` for statement PDFs, screenshots, receipts without Books and pasted text.
- The service's sentence path now uses `openbudget_intake::shorthand::read`, built on the app's `sentence::read`, in place of its own parser. `Date` gains `new` and `naive`.
