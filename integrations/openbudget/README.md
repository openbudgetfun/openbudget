# OpenBudget MCP client packages

These manifests describe the public service on main. Keep them unpublished while the Cloud port is under review. The draft server accepts personal bearer tokens. It does not issue OAuth grants for these packages.

For isolated testing, use the local server's own /mcp endpoint and a synthetic account. Keep tokens in a client credential store. Choose read access unless changes are expressly needed. Revoke the token after use.

[Tools](TOOLS.md) covers the current Rust catalog. See [cutover status](../../docs/cutover.md) for capability limits and the OAuth release gate.
