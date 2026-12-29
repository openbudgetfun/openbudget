---
openbudget: fix
---

# Let a self-registered app manage and remove its registration

`GET`, `PUT` and `DELETE /oauth/register/{client_id}` answered 500 for every app, because the path's client ID was captured twice. They now work, so an app that signs out can also remove itself from connected AI apps.
