---
openbudget: fix
---

# Keep the server up and people signed in when something fails

- One failed request can no longer stop the whole server: the release build no longer aborts on a panic, a panicking request answers `500`, and locks and background jobs recover.
- A database that is briefly unavailable no longer answers `401`, so apps keep their sign-in. Sign-in, registration and MCP errors no longer carry internal text.
- A refused password no longer uses up the emailed code.
- One month builder serves the plan, reports, goals and the Money guide, which had its own copy and showed a dated goal as due in full.
- Take-home estimates read their rates from the country tax rules instead of a second table.
- Removed the unused second tax engine, unused statement parser and other dead code.
- CI fails on compiler warnings.
