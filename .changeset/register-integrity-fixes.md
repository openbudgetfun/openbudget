---
openbudget: fix
---

# The register keeps one copy of each imported bank row and never loses a balance change

Each account now holds an imported bank identifier at most once, so two imports or a bank sync running at the same time can no longer store the same row twice; a row that arrives second counts as a duplicate. Balance changes are added to the account in place, so they never overwrite a rename or balance update made at the same moment. Accounts valued by valuations, such as a property kept by hand, no longer take postings, imports or reconciliations. A transfer between two of your budgets shows its other side again, a missing exchange rate asks for that day to be fetched and names the currencies and date, setting a status requires the status, and filtered register searches stay fast on long histories.
