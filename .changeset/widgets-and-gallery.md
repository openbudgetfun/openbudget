---
openbudget: feat
---

# Add widgets, dashboards, a gallery and the grammar both ends share

`crates/widgets` defines what a widget can read, show and ask for. The server writes the guide an AI reads from it, checks every document against it and reads each pressed button with it; the app draws from the same definitions and says which of them it knows. New endpoints are `widget/*`, `dashboard/*` and `gallery/*`, with a Money guide tool (`make_widget`) and MCP tools (`get_widget_guide`, `list_widgets`, `create_widget`, `update_widget`). Changes go through a preview the server writes and a confirmation the app draws. `OPENBUDGET_GALLERY` set to `review` holds new entries until they are approved, and `off` stops sharing. The migration `widgets_and_gallery` only adds tables.
