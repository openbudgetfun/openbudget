---
openbudget_server: feat
---

# Share an entity with members who hold roles

New `entity_member` and `entity_invite` tables (one migration) let an owner share an entity. `EntityAccess.requireOwned` becomes `requireAccess`, which checks an `EntityPermission` (`read`, `write`, `books`, `manageMembers`, `owner`) against the caller's `EntityRole`: owners hold everything, admins everything but the owner tasks, editors read and write, accountants read and keep the books and tax records, viewers only read. Every call site was sorted into one of those; the default is `write`, so an unsorted site refuses a viewer. `MemberEndpoint` lists people, invites by single-use link or email (SHA-256 token hashes, seven-day expiry, email-bound invites check the signed-in account's addresses), previews and accepts invites, changes roles and removes or lets members leave; only the owner manages admins. `entity.list`, `entity.listSummaries` (now with `role`), the agent's `list_entities` and requested net-worth scopes include shared entities, and each person's assistant proposals stay their own. `EmailSender` gains `sendEntityInvite`; set the optional `appPublicUrl` password to put the app's origin in invite emails.
