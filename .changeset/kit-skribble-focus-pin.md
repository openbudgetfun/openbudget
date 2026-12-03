---
openbudget_app: chore
---

# Adopt LeptosKit's drawn Skribble focus

The Rust app builds on LeptosKit `447e9b5f`, the `main` commit that draws Skribble focus by hand and keeps the macOS file drops. The app's sketched buttons, fields, checkboxes, radios, the chosen calendar day, the navigation links, the phone tab bar, Jot's line, note, toast and sheet, the wallet door's fields and the watched wallet's actions use `FocusOutline` with the ballpoint, and the web focus ring skips controls marked `data-lk-focus-ring=drawn`.
