---
openbudget_app: feat
---

# Jot: a local sentence reader and the note it draws

`openbudget-intake` gains `sentence::read`, a deterministic reader with no network calls. It turns one line into a `Reading`: an entry (amount, currency, flow, category, payee, account, date and anything it is unsure of), a place to go, a request for the form, a cover or move (read but not yet acted on), a question, something OpenBudget can't do, or text it can't read. It reads only the currencies the budget holds. A clear currency that no account holds becomes `Unclear::Unheld(code)`.

The app's `components/jot` builds a `Note` from a reading (`note.rs`, pure and tested without a screen) and draws it (`view.rs`):

- as a floating pad at 600px and wider
- as a full sheet on phones

The line sits in three places:

- in the sidebar under the switcher, replacing "Add transaction" and its import icon
- as the rail's first item
- as the phone tab bar's centre tab, replacing Add

⌘K, Ctrl+K and `/` open it. The budget search palette and the phone header's search are removed, and the Mac menu's Search opens Jot.

Adds go through `register::save` via a `HandOver` that the register form also accepts (`RegisterMemory::hand_over_entry`). Undo deletes the transaction. `Jot::revision` tells the Plan and the register to read their figures again.

Jot's controls draw their own focus outline in ballpoint ink. `theme.rs` removes the host focus ring from them.
