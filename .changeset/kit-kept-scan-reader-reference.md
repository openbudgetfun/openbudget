---
openbudget_app: fix
---

# Read a kept receipt by reference instead of re-uploading it

Jot used to download the compact kept scan and send its base64 bytes to the reader, which failed once a scan approached the native bridge ceiling and could not read the durable `image/webp` the receipt inbox keeps. Jot now submits `{"type":"receipt","receipt_id":"…"}` plus any QR values decoded from the original capture. While the caller's token is still on the submit request, the reader asks Serverpod's inbox download route for one short-lived private capability scoped to that owner and entity. The job then fetches the scan from the configured Serverpod origin, without forwarding the bearer to the storage route.

The reader sniffs the fetched bytes and accepts WebP only on this private reference path; `image/webp` is still not a public file declaration. Its worker decodes PNG, JPEG and WebP under the existing pixel and resource limits and still emits PNG for the provider, so the model contract is unchanged. The fetch is bounded at 12 MiB and a malformed, oversized, staged or other-entity receipt never reaches the provider. The private inbox original, durable storage path and viewer are untouched, and the existing AI consent still gates the submit. This is a fix to the unreleased Jot handoff, not an integration of the separate compact-persist change.
