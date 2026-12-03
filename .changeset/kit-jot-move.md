---
openbudget_app: feat
---

# Jot covers and moves money from a sentence

The cover and move sentences from `openbudget_intake::sentence` now produce a `Kind::Move` note. The planner lives in `jot/note/moving.rs` and works from this month's Plan, the way the Plan's own Cover sheet does. Each covered category gets one `Transfer`, from Ready to assign or from a category.

- **Source:** a source that isn't named is taken from Ready to assign when it has enough. Otherwise it comes from the category with the most to spare.
- **What the note shows:** every affected category, before and after (`Affected`), with a tick box on each covered category (`Act::Tick`). The source is a blank (`Field::Source`) with its own chooser (`note::sources`).
- **The primary action:** `Act::Move` hands a `plan_money::Change` to the Plan through `Jot::take_request`. The Plan applies it with `Money::apply`, so it uses the existing `budget/moveMoney` calls, notice, Undo and ⌘Z. When the Plan for that month isn't on screen, it opens.
- **Marks on the Plan:** the pad publishes the note's marks into `Jot::marks` only when they change. `plan_table::table` takes them and draws them while the note is open: each affected available figure gets a ballpoint hachure box (`plan-pending`), and the status line is replaced by the mark (`plan-mark`).
- **On phones:** the note opens as a `Form::Fit` sheet capped at about half the screen. The Plan asks for the first marked category to scroll to the top (`Reveal`, `ScrollAlign::Start`).
- **Fresher figures:** opening Jot now reads the month again, so a move is worked out from current figures.
- **Note primary button:** it is now drawn as wide as its words, so the quiet actions sit beside it. `SketchPrimary`'s `w-full` was winning over `w-auto` on the web.
- **Phone move sheet:** the actions are pinned in the sheet's footer.
