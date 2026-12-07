---
openbudget_core: feat
openbudget_server: feat
openbudget_client: feat
---

# Imagined futures

`openbudget_core` estimates take-home pay for GB, US, DE and NG (`estimateTakeHome`, `grossForTakeHome`) and projects an imagined future beside today with `imagineFuture`: the month's budget line by line, cash and net worth by year, and when each big cost is met or the pay before tax it needs in time. Eight sourced ideas turn answers into changes. The server adds the `imagine` endpoint (start, future, takeHome, list, save, delete), the `imagined_scenario` table with one migration, and the `list_imagine_ideas`, `imagine_future` and `estimate_take_home` guide and MCP tools.
