---
openbudget: fix
---

# Use openbudget.fun as the only web address

Invite links made in the phone and desktop apps used an address that did not work. They now use `https://openbudget.fun`, and it is the only site whose links the apps open. If an earlier invite did not open, cancel it and send a new one. Desktop checkout now returns to the address the server accepts, and unknown `/.well-known/` paths answer 404 instead of the app's page.
