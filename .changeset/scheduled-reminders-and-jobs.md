---
openbudget: feat
---

# Send notice and invoice reminders again, on one job runner

The native server now runs its timed work through one runner: each job has a name, an interval, a jittered first run, a time limit, and a failure that is logged by name without personal data and never stops the others. On PostgreSQL a run holds an advisory lock named after the job, so two instances never run the same job at once.

Notice deadline reminders (parking, fines, fees) are emailed to the budget owner's confirmed address again: 7, 3 and 1 days before a deadline and on the day, from 08:00 in the budget's time zone, at most once a day per notice, never once the notice is paid, cancelled, deleted or its reminders are off. Invoice reminders go to customers three days before the due date, on the day and one, two and four weeks late, once per step, never for a draft, paid or void invoice or one without a customer address. Without a mail service that really delivers, nothing is sent and nothing is marked as sent. A repeated send after a crash carries the same webhook id, so a Standard Webhooks receiver delivers it once.

Expired metering reservations are pruned 30 days after they expire, as before. The wallet refresh, Solana collection and Plaid revoke retry now run on the same runner.
