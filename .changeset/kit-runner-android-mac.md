---
openbudget_app: fix
---

# Keep the Android activity through appearance changes and wire the Mac menu bar

- `openbudget_kit/android`: `MainActivity` adds `uiMode` to `configChanges`, so a light or dark switch reaches the running guest as a configuration change and doesn't restart the activity. A cold start in dark mode resends the configuration once the view has a size, because the generated host's `guestStart` carries no appearance.
- `openbudget_kit/macos/App.swift` registers an app-owned `openbudget-commands` plugin. The guest long-polls it for menu and key commands and reports which commands apply, so menu items are validated against it. The runner forwards Escape and the single-key shortcuts when no text field has focus, and turns off automatic window tabbing.
- `openbudget_kit_app` adds `commands.rs`, `navigation::on_undo` for screens that offer Undo, a notice slot under each sheet's header that the budget shell moves page notices into, and a Done key on the phone's amount keypad.
