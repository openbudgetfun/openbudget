---
openbudget: ci
---

# Build and start the desktop apps in CI

The `desktop` workflow builds the macOS, Linux and Windows apps without signing them, starts each one and drives it to the sign-in screen. It fails when a window is blank, a press does nothing or the live server cannot be reached, and it keeps the screenshots. It runs when a desktop host changes and once a week.
