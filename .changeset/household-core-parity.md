---
openbudget: feat
---

# Restore books, members, accounts, the plan and recurring schedules on the native backend

The native backend now answers every household method the earlier server did. That covers books (archive, restore, delete by name, and a version 2 export), people and invites, accounts and valuations, Plan groups, categories and goals, monthly plans with copy and templates, recurring schedules (get, skip one occurrence, count due), and settings with a reporting currency. Each call checks the caller's role on the book before it reads or writes. An id from another person's book is refused. Amounts stay in integer minor units in the book's currency. Recurring schedules post once an hour from the server's background job, and running the job twice never posts an occurrence twice. The app's client gains the matching calls.
