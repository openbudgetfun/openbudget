---
openbudget_app: feat
---

# Section hues, sticker cards and shared hand-drawn charts

`theme.rs` adds `Hue { pen, wash, fill }` with eight named hues, `hue_for(name)` (stable FNV-1a), `Hue::badge()` for small solid chips, `SIDEBAR`, and warm paper and plum night palettes; theme tests check every hue on every surface in both appearances. `components/charts.rs` holds `LineChart`, `BarChart`, `ShareBar`, `sparkline` and `StageStrip` for Reflect and the forecasting screens. `sketch::sticker` draws an offset paper card, `calm::title_in`, `with_squiggle` and `empty_card` give each section its title and empty state, and fields drawn by `sketch_input` and `sketch_editor` are filled with paper. Plan bars are drawn by state (`plan_table::bar_parts`), untouched forms keep their disabled reason for assistive technology without showing it, and `budget_navigation::navigation_row` marks known destinations with their section icon.
