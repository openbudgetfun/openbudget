# OpenBudget

This branch is a **draft Rust cutover**. Keep serving the existing release until the [parity and recovery gates](docs/cutover.md) are closed. A successful build does not establish data compatibility.

[OpenBudget](openbudget_kit/) is one LeptosKit 0.5.0 workspace. The web binary serves the Leptos UI, typed-client API, Money Guide and MCP. Kit Auth and application records share PostgreSQL. The app also has native hosts and a browser extension.

- [Build and test locally](openbudget_kit/README.md)
- [Architecture, readiness and owner runbook](docs/cutover.md)
- [Main branch inventory](docs/port-inventory.md)
- [Recovery rehearsal](openbudget_kit/recovery/)
- [MCP capability list](integrations/openbudget/TOOLS.md)

Older design notes, workflows described in prose, integration manifests and changesets document earlier releases. Use the cutover runbook for this branch. Never test with live accounts, production configuration, or real financial records.
