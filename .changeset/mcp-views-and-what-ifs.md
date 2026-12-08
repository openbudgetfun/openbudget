---
openbudget_server: feat
---

# Show views and what-if forecasts to AI apps over MCP

Three read-level MCP tools let AI apps show interfaces: `get_view_guide` (also the resource `openbudget://guide/views`), `show_view`, and `forecast_what_if`, which projects windfalls, bonuses, raises, new costs and investments against today's path (`forecastScenarios` in `openbudget_core`) and returns a ready-made chart view. `imagine_future` results also come back with a saved view of the imagined future (`ImagineView`). The app server renders views into the MCP Apps widget `ui://openbudget/view` with LeptosKit's `AgentUiViews`, so Claude, ChatGPT, Gemini and Grok show them in the chat. Views are saved in a new `agent_view` table for 90 days and open in the app at `/views/<id>`, which hosts the same widget in a sandboxed frame and draws through `POST /api/views/v1/<id>/render` with the person's sign-in. The app's CSP gains `frame-src 'self'`, and the app server reads `OPENBUDGET_API_URL` for views.
