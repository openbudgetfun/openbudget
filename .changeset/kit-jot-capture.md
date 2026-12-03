---
openbudget_app: feat
---

# Jot's capture offers on phones

On phones, `jot::capture` opens the pad with `Pad::capture` set and the line focused. While the line is empty, the pad's half sheet (`Form::Fit`) shows `jot-capture` under it instead of the suggestion rows:

- "Take a photo" (`jot-capture-photo`): `Act::Photo` runs `intake::pick(Source::Camera)`, which opens the native receipt camera, or a web file input with `capture=environment`
- "Choose a file" (`jot-capture-file`)
- "Add a transaction by hand"

Typing replaces the offers with the note; clearing the line brings them back. There is no drawn viewfinder: the app cannot show a live camera feed in a sheet without the `camera` and `permissions` LeptosKit plugins, so it does not pretend to.

Focus goes back to the tab through `budget_shell::focus_add_tab`, as the Add sheet already did. Rows on a phone no longer show the ↵ mark.

There is no Speak control. The file door's `Place` gains `personal`, and a receipt in a personal budget now says `jotReceiptPersonal`. A business budget without Books keeps the earlier sentence. The Camera Lucide glyph is added to `Icon`.
