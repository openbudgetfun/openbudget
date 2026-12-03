---
openbudget_app: fix
---

# Keep the Android activity through appearance changes and wire the Mac menu bar

- `openbudget_kit/android`: `MainActivity` adds `uiMode` to `configChanges`, so a light or dark switch reaches the running guest as a configuration change and doesn't restart the activity. A cold start in dark mode resends the configuration once the view has a size, because the generated host's `guestStart` carries no appearance.
- `openbudget_kit/macos/App.swift` registers an app-owned `openbudget-commands` plugin. The guest long-polls it for menu and key commands and reports which commands apply, so menu items are validated against it. Go > Search… sends a `search` command that the budget shell registers with `navigation::on_search`, rather than a ⌘K key press: the native guest is built for a target with no vendor, so `KeyPress::is_primary` reads Control as primary and a forwarded ⌘K never matched the palette's shortcut. The shell now readies the palette as it does the page's sheets (`drawn_in_app`), because its initial focus made it a closed overlay, which a native host never shows. The runner forwards Escape and the single-key shortcuts when no text field has focus, and turns off automatic window tabbing.
- `openbudget_kit_app` adds `commands.rs`, `navigation::on_undo` for screens that offer Undo, a notice slot under each sheet's header that the budget shell moves page notices into, and a Done key on the phone's amount keypad.
- `MainActivity` turns off the navigation bar contrast scrim, so the page's own ground shows behind three-button navigation. `res/values-night/styles.xml` opens a dark-mode launch on the app's dark ground, and `paintWindowGround` repaints the window and navigation bar colour from `@color/openbudget_ground` on each configuration change, since the activity now outlives a light or dark switch.
- Both runner themes set `textColorHint` to `INK_3`, because the host sets a field's hint text but not its colour.
- `openbudget_kit_app` states each pill's and circle's corner radius as half its height instead of `rounded-full`. `MacWidgetRenderer.applyLayer` applies the radius unclamped and sets `masksToBounds`, so a 9999-pixel radius hid the whole view. A source test, `no_view_asks_for_an_unbounded_radius`, keeps `rounded-full` out.
