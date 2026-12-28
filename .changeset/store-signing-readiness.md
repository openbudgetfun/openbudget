---
openbudget: ci
---

# Report missing store signing tokens on the release pull request

A main-only workflow records whether each enabled signing environment has its service account token, and the `Store signing readiness` check fails the release pull request when that evidence is missing, stale or unsuccessful. It checks presence only, not whether a token works.
