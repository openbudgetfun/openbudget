---
openbudget_core: feat
openbudget_server: feat
---

# Life goals planned from the budget's own spending, with income ideas and guide tools

`openbudget_core` gains `src/goals/`: seven goal templates (travel, investing, a savings target, a home for family, a first home, a safety net and a custom goal), `planGoal` for the monthly saving a goal needs against the budget's spare money, trims to flexible spending that ask about enjoyed lines last and least, FCA projection-rate illustrations at 2%, 5% and 8%, `suggestGoals` from spending habits, ten cited income ideas, and median pay by kind of work and industry (ONS ASHE 2026 for the UK, BLS OEWS May 2025 for the US).

`openbudget_server` adds the `goal` endpoint (`start`, `plan`, `list`, `save`, `delete`, `incomeIdeas`, `answer`, `setSector`). A saved goal is a `life_goal` row backed by an envelope under a "Goals" category with a target-by-date envelope goal. "Do you enjoy this?" answers reuse `life_preference` through a new `questionKey` column. The Money guide gets `list_goal_templates`, `plan_goal`, `list_goals`, `get_income_ideas` and `propose_set_goal` (a new `setGoal` proposal kind), and its prompt says never to compare the person with others or name an investment product. One migration, `life-goals`.
