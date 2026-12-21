---
openbudget: feat
---

# Links, bank linking and fresh screens on every platform

- **Links open the app.** `openbudget:` links for invites (`/join`), AI app connections (`/connect`), and the pages bank linking and checkout return to now open the right screen on iOS, macOS, Android, Windows and Linux. Each host queues the link for the guest, and the guest accepts only the app's own scheme and its production and staging origins. A link with credentials, a port, an escape or traversal, a duplicated parameter or an oversized token is ignored, and no link is ever logged. Android also declares App Links for `app.openbudget.app/join` and `/connect`. They take effect once the site serves the release certificate's `assetlinks.json`.
- **Windows host parity.** The Windows runner now installs link opening and the document picker (an rfd dialog parented to the app window). It registers the `openbudget:` scheme for the current user. The new `crates/desktop-host` crate holds the shared desktop pieces, and Linux ships a `.desktop` file that claims the scheme.
- **Bank connections.** A bank whose last sync failed shows the problem the sync reported and how to clear it. The accounts list shows a "needs attention" line that opens the bank sheet. The bank sheet reads its connections again when the person comes back from Plaid's page or another app.
- **Fresh on return.** Accounts, Plan, Recurring and the bank sheet read their data again when the app or tab returns from the background. What is on screen stays in place while the read runs.
- **Recurring no longer blanks.** A failed due-count read now hides only the due banner. Before, it hid the whole Recurring screen.
