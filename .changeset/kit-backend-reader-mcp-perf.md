---
openbudget_app: perf
---

# Optimize OpenBudget Kit reader, MCP, and mail backend hot paths

Speeds up document scanning, polling, and MCP view rendering in `openbudget_kit_backend`:

- Downscales scanned images before alpha flattening, skips RGBA conversion for opaque photos, and encodes model inputs as quality-85 JPEG instead of multi-MB PNG.
- Runs two-sided letter worker subprocesses concurrently with `tokio::try_join!` and parses scanned PDFs once instead of twice.
- Caches verified reader owner lookups with a bounded 20-second TTL, caches `output_schema()` and `mcp::views::guide_text()` in `LazyLock`, and replaces `O(D^2)` unique-name counting with a `HashMap`.
- Hardens `WebhookSender` with a 15-second timeout and no redirects, hoists mail HMAC computation outside the signature loop, streams MCP gateway/page responses with bounded size checks, and offloads CPU-bound AgentUI rendering to `tokio::task::spawn_blocking`.
