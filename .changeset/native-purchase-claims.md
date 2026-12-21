---
openbudget: native
---

# Guard interrupted purchases on iOS and Android

Serialize store access across windows and record a private claim for the
account before opening a purchase sheet. Method 6 checks the exact attempt
against fresh store evidence. Method 7 reports whether any account has a
pending local claim without opening the store or revealing account details.
