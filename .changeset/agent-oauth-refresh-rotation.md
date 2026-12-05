---
openbudget_server: security
---

# Rotate every public client's refresh token

The exception that let any client with Google redirects keep one refresh
token is gone for public clients, so every public client's refresh token
rotates, as the MCP authorization spec requires. Dynamic client registration
now honours `client_secret_post` and `client_secret_basic`, as Google's
connected apps ask for: such a client gets an `obs-` id and a secret derived
from the signing key, must present it at the token endpoint, and only then
may keep one refresh token on Google redirects ("Persistent Linking").
