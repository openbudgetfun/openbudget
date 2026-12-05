---
openbudget_app: perf
---

# Compact Skribble faces, and WOFF2 slices by script on the web

`openbudget_kit/tools/fonts.py` rewrites the Skribble faces in TrueType's compact glyph encoding without glyph names (same outlines, metrics and layout tables, checked glyph by glyph), taking the faces the native hosts ship from 1.29 MiB to 1.10 MiB. It also cuts each face into WOFF2 slices by script in `public/fonts`, which only web builds copy, and writes their `@font-face` rules with exact `unicode-range`s into `assets/app.css`, each falling back to the TrueType file. The SSR server serves them at `/fonts`, and the shell no longer links LeptosKit's `leptoskit-fonts.css`, whose whole-TrueType rules won over `app.css`.

LeptosKit does not precompress TrueType, so browsers were downloading the faces whole. On `/login` over slow 4G, fonts on the wire go from 1.14 MB to 85 KB, the whole first load from 3.01 MB to 1.95 MB, and the fonts finish 5.0 s sooner (14.9 s to 9.9 s). `tests/web_fonts.rs` keeps the slices and the stylesheet in step and holds both sizes to a budget. `tools/perf/web_load.mjs --url` measures a running server; see `docs/performance.md`.
