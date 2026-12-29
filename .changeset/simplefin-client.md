---
openbudget: feat
---

# Add a client for banks reached with a pasted SimpleFIN setup token

SimpleFIN Bridge and Lunch Flow give people a one-time setup token for banks OpenBudget has no direct connection to. The backend can now claim such a token, read accounts and posted payments as exact minor units, and plan how far back to ask for history. It calls only the exact HTTPS hosts named in the new `SIMPLEFIN_ALLOWED_HOSTS` setting, follows no redirects, and keeps the token and credentials out of errors, logs and `Debug` output. The setting is unset by default, which leaves the feature off, and no route or screen uses the client yet.
