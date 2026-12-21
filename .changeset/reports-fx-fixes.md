---
openbudget: fix
---

# Keep reports and the monthly plan consistent

Reports check access and read balances in one snapshot. The plan and monthly summaries reject unsafe amounts before rounding or combining them. Foreign-currency entries and opening balances use the same market rates and identify the currencies and date when a quote is missing. Hourly and manual refreshes share a ten-minute minimum interval, and historical requests skip future dates and keep at most 400 days queued per server.
