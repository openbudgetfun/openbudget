---
openbudget_app: feat
---

# "What if I bought…" screen in the Rust app

The Kit client gains `purchase.rs` (plan requests and views, preference CRUD) and the `rememberPreference` proposal, which Money Guide shows as "Remember this". A new route `/budgets/:entity_id/more/what-if` (linked from More at every width) plans a home or up to five ways of paying for a car, shows the checks, the month before and after, and colourful hand-drawn charts of net worth, equity across growth cases and rent against buy, with assumptions, sources and signposts. The charts use the shared `components::charts`, with markers for when cash runs out, the rent-or-buy break-even and negative equity.
