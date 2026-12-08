---
openbudget_app: feat
---

# Run the private Money guide on the device through a pinned Tinfoil bridge

The web app vendors Tinfoil's browser SDK (`tinfoil@1.4.0`, built by `openbudget_kit/tools/private-ai/build.sh`) as `assets/private-ai/tinfoil-bridge-1.4.0.js`, loaded only when privacy mode is used. The Kit server forwards `/private-ai/*` to Serverpod's relay (`OPENBUDGET_PRIVATE_AI_URL`, else the MCP gateway origin), passing only the headers the relay needs and capping bodies, so the browser stays on its own origin and the page's script policy stays `'self'`. With privacy mode on, the Money guide reads `privateAi.guide`, sends sealed non-streaming requests, runs each tool through `privateAi.runTool`, strips citation keys no tool offered and keeps the conversation in the page only. Settings gains a privacy mode sheet that verifies the enclave on the device before turning the mode on.
