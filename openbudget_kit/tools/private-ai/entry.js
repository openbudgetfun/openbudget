// OpenBudget's bridge to Tinfoil's browser SDK, for privacy mode.
//
// `build.sh` bundles this file and the pinned `tinfoil` package into
// `openbudget_kit/assets/private-ai/tinfoil-bridge-<version>.js`. Do not edit
// the bundled file by hand.
//
// The app passes its own origin's relay URLs, so the browser only ever talks
// to OpenBudget: the attestation bundle comes from `/private-ai/attestation`
// and sealed requests go to `/private-ai/v1/`. The SDK checks the bundle
// against Sigstore's bundled trust root and the enclave's hardware report,
// then seals each request body to the attested key (EHBP). OpenBudget relays
// the sealed bytes and never holds the key that opens them.
import { SecureClient } from "./node_modules/tinfoil/dist/secure-client.js";

const clients = new Map();

function clientFor(base, attestation) {
  const key = `${base}|${attestation}`;
  let client = clients.get(key);
  if (!client) {
    client = new SecureClient({
      baseURL: base,
      attestationBundleURL: attestation,
    });
    clients.set(key, client);
  }
  return client;
}

/// Verifies the enclave and returns what was checked, as JSON.
export async function verify(base, attestation) {
  const client = clientFor(base, attestation);
  await client.ready();
  const document = client.getVerificationDocument();
  return JSON.stringify({
    enclave: client.getEnclaveURL() ?? null,
    codeFingerprint: document?.codeFingerprint ?? null,
    enclaveFingerprint: document?.enclaveFingerprint ?? null,
    securityVerified: document?.securityVerified ?? null,
  });
}

/// Sends one sealed chat completion and returns `{status, body}` as JSON,
/// with the reply already opened on this device.
export async function chat(base, attestation, token, model, maxTokens, body) {
  const client = clientFor(base, attestation);
  await client.ready();
  const response = await client.fetch("chat/completions", {
    method: "POST",
    headers: {
      "Content-Type": "application/json",
      Accept: "application/json",
      Authorization: `Bearer ${token}`,
      "X-Tinfoil-Model": model,
      "X-Tinfoil-Max-Output-Tokens": String(maxTokens),
    },
    body,
  });
  const text = await response.text();
  return JSON.stringify({ status: response.status, body: text });
}

/// Forgets every verified enclave, so the next call attests again.
export function reset() {
  for (const client of clients.values()) client.reset();
  clients.clear();
}
