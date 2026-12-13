# Application backend

The web host mounts `api::router`. The router connects PostgreSQL, applies Kit migrations, mounts Kit Auth and verifies signed-in requests. Domain handlers in `src/api` and MCP calls share a transaction and book authorization boundary. The signed-in account always comes from Kit or a current grant.

The reader and invoice mail services are optional. Leave them unconfigured in the rehearsal. Receipt capabilities, usage metering and invoice workflows are incomplete. See [the parity table](../../docs/cutover.md).

Run [the binary integration test](tests/cutover.rs) from the [workspace](../README.md) with a synthetic local database. It never needs hosted credentials.
