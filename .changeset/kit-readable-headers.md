---
openbudget_app: fix
---

# Name the budget in every header and keep text at 13 points or more

The budget layout reads the entity once per session generation when no screen has remembered it, and Reflect remembers the entity from `entity/listSummaries`, so the shell's switcher no longer falls back to "Budget". Tests opt in to the layout's read with `layout::READS_ENTITY`, since their fakes answer each request in turn. `text-xs` is replaced by `text-[0.8125rem]` across the app, and a source test rejects anything smaller. `envelope_demo::unit_name` and `give_every_unit_a_job` name the budget's currency in the Plan coach and the Ready to assign line. More is titled More at phone width. First-run setup offers sign-out as its way out, and the signed-out setup page uses `calm::page` with a Home back link.
