---
openbudget: feat
---

# Seed the native institution catalogue and rank it by location

The native `institution.list` endpoint (also reachable as `institution.search`)
now seeds the full Serverpod institution catalogue into a fresh database,
updates it idempotently without duplicate rows, and returns institutions ranked
by location popularity markers, digital-first status, and name. Optional search
queries match institution names or websites.
