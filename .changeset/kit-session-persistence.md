---
openbudget: security
---

# Protect persisted Kit sessions

The Kit stores native credentials through LeptosKit secure-store and uses a separate cleanup marker to retry failed removals. Browser refresh credentials use a versioned 30-day browser record or tab-scoped storage. Sign-out clears local credentials and refreshes an expired access JWT before asking Serverpod to revoke the session. The SSR app sends a Content Security Policy with per-response Leptos nonces and the configured API origin.
