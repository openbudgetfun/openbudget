---
openbudget_app: feat
openbudget_server: feat
---

# Ask one question before charting a budget

The Money guide can draw a budget chart in an Agent UI document, and ask one bounded clarifying question first when a detail such as the month is missing. `ask_budget_question` returns a version 1 `budget_question` view with the question, a plain-text fallback and a model document of `<Button action="ask" value="…">` answers; pressing one sends its value as the next chat message. `ReplyView` gains `on_ask` and `Envelopes::empty()`, so a question document needs no rows, and the document filter now admits the registry's `Button`, `Choice`, `TextField`, `NumberField`, `Toggle` and `Pressable` while rejecting every action other than `ask`. A view still cannot change a budget: proposals remain the only write path. The tool is entity-scoped, hidden from external MCP sessions, retained with the turn by `getMessages`, and bounded to three views per turn with the existing budget view. The prompt teaches the chart, what-if and question paths and keeps chart titles naming the currency and minor unit.
