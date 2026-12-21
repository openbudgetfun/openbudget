---
openbudget: perf
---

# Serve each country's tax reference from the server

The tax screen for a budget in a country without a full rule pack shows dated research on that country: its tax authority, its VAT or sales tax rates and registration threshold with their sources, and what the research could not verify. The app used to carry this research for all 245 countries in its own download. It now asks the server for the budget's country only, through `tax/getCountryReference`, which makes the web app about 375 KB smaller before compression.

The server picks the country from the budget, never from the request, and answers anyone who can read the budget. A country the research does not cover gets a plain "no reference" answer. The screen reads the material once with the budget, so the facts stay on screen while the year's summary loads or if it fails. The assistant's `get_tax_summary` tool adds the same material for these countries. It is reference material with its dated sources, not tax advice.
