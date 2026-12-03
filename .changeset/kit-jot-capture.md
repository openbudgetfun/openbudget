---
openbudget_app: feat
---

# Jot's capture sheet on phones

On phones, `jot::capture` opens the pad in capture mode (`Pad::capture`). It draws `jot-capture`, a full sheet with:

- a drawn viewfinder: new `VIEWFINDER`, `ON_VIEWFINDER` and `VIEWFINDER_MARK` tones; it is not a live feed
- a "Take photo" shutter: `Act::Photo` runs `intake::pick(Source::Camera)`, which opens the native receipt camera, or a web file input with `capture=environment`
- File
- an "Or write it" line, which switches to the pad with the input focused
- "Add a transaction by hand"

Focus goes back to the tab through `budget_shell::focus_add_tab`, as the Add sheet already did. Rows on a phone no longer show the ↵ mark.

There is no Speak control. The file door's `Place` gains `personal`, and a receipt in a personal budget now says `jotReceiptPersonal`. A business budget without Books keeps the earlier sentence. The Camera Lucide glyph is added to `Icon`.
