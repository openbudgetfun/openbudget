# Two-step verification

Open **Account settings** and choose **Manage verification**. The setting protects your personal account across all budgets. Opening the panel leaves sign-in unchanged.

- Choose **Add a passkey** on a supported device and follow its screen-lock prompt. A passkey can also sign you in directly. OpenBudget verifies the device's user-verification result.
- Choose **Set up authenticator app** and scan the QR code in your authenticator, or enter the setup key manually. Enter a six-digit code to finish. Until then, the app is not a sign-in method.
- Save the recovery codes privately, away from your device. OpenBudget shows them once. Each replaces one second step after a password or a connected provider. Using one ends other sessions. **Get new recovery codes** invalidates the whole old set.

When you sign in with a password, Apple or Google, use any enrolled method offered. If this device cannot use passkeys, use an enrolled authenticator, an unused recovery code or a supported device. Add a backup before you lose access. An email password reset also requires a second step. Email access alone cannot remove verification.

To change methods, return to **Manage verification**. After ten minutes you need to confirm again. Before your first enrollment, sign out and back in if asked. Removing the last method turns verification off and discards unused recovery codes. Removing a passkey here does not delete the copy from your password manager.

## Deployment and testing

Use a stable HTTPS public origin for the relying party. The browser offers passkeys on a secure, same-origin page with WebAuthn support. For local tests, use `localhost` instead of a numeric IP address. The browser extension and builds without a supported passkey host retain authenticator and recovery-code entry.

Native passkeys require the LeptosKit passkeys plugin and trusted app associations. Set the signed app's `native.package_id` and the relevant `native.apple_team_id` or `native.android_certificates` in `leptoskit.toml`. Use the matching package on the backend. Apple targets need the associated domains entitlement for the site's `webcredentials` domain. Check the published Apple and Android association documents under `/.well-known/` before enabling a signed build. A development build without signing associations does not offer native passkeys.

OpenBudget uses the existing LeptosKit Auth tables and the first-party bearer transport. A pending response carries only a short-lived challenge and factor choices. The entry form keeps the challenge in memory. The server defers an enrolled password reset until the same challenge succeeds. Enrollment and step-up replace the session credentials. Keep request and response bodies out of logs, traces and screenshots, especially setup keys, challenges and recovery codes.

Use fabricated accounts and a virtual authenticator with resident keys and user verification for browser tests. Check sign-in both directly and after a password, then disable user verification and verify refusal. Exercise the code, replay, reset and session tests with `mbx test -p openbudget_kit_backend auth`, `mbx test -p openbudget-api` and `mbx test -p openbudget_kit_app entry`.
