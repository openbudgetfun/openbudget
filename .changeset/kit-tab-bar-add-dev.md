---
openbudget_app: refactor
---

# The phone tab bar's Add keeps its neighbours' icon box

The prominent Add tab draws a Skribble ellipse (`disc`) behind an 18px plus. The disc sits in the same 22px icon box as the other tabs and spills 4px past it on an absolute layer, so it moves nothing in the layout. Tab links get `pt-2` so the disc clears the focus ring. The draft dot sits on the disc's rim, with a paper border. The rail and the wide sidebar's "Add transaction" do not use this mark and are unchanged. `the_tab_bar_add_keeps_the_row_rhythm` checks at 320, 390 and 430 that every tab shares the link top, icon box, icon line and label baseline.
