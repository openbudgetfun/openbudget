---
openbudget_app: refactor
---

# One way to cover, a folded phone Plan and a sheet Escape that steps back

- `plan_table::Selection` gains `jot` (the session when the Plan shows this month) and `cover(id, name)`. The row marker, the `c` key, the inspector's Cover and the month's overspent list open `jot::open(.., "cover {name}", ..)`; a non-docked inspector closes first and focus returns to the row. Another month, and the register's "Cover it" link (`?sheet=cover:{id}`), still open the Plan's own Cover sheet, because Jot moves money only in this month.
- While a move on Jot's note marks the Plan at phone width, the banner, coach, uncategorised line and filters toolbar fold away (`plan-only-changes` says so) and the table keeps only the marked categories, without group rows.
- `ledger_layout::Parts::back` steps back one level before a sheet closes. The panel's Escape and the web `Modal`'s dismiss both ask it first, so Escape with focus on the dialog itself (after a tap on the sheet's paper) closes Jot's chooser, not Jot. A press on the dimmed page also steps back first.
