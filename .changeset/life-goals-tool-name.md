---
openbudget_server: fix
---

# Give the life goals list tool its own name

The life goals tool that lists saved goals is now `list_life_goals`. It was `list_goals`, the same name as the envelope goals tool, so AI apps saw two tools with one name and the app server refused to start its MCP catalog. The gateway tests now check that tool names are unique.
