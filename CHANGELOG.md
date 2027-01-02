# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [1.5.0](https://github.com/openbudgetfun/openbudget/releases/tag/v1.5.0) (2027-01-02)

Grouped release for `openbudget`.

### Features

- **Decide what is worth telling people.** The server now works out when a bill or a fine is coming up, an envelope went over, transactions wait to be sorted, a bank connection stopped, someone was invited or joined, or it is time for a weekly review. Each person has a switch for each kind, and nobody is told the same thing twice. Nothing is shown or sent yet: the settings and the inbox come next.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #665](https://github.com/openbudgetfun/openbudget/pull/665)

### Refactoring

- **Draw checkboxes with Skribble 0.6.** `leptoskit_skribble` is now 0.6.0 and `skribble_core` 0.3.0, which draw a small tick clear of the edge. The app drops its own copy of that tick and keeps its own edge colours, so a ticked box looks as it did but for a slightly steadier, slightly smaller tick.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #661](https://github.com/openbudgetfun/openbudget/pull/661)

### Testing

- **Ask the outside-app eval which item is meant.** The eval now also changes the only payment that fits, changes "the latest" of many, and asks for a new amount on "my savings goal" when there are two. The first two have to be done without a question, the third has to be asked about.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #655](https://github.com/openbudgetfun/openbudget/pull/655)

### Maintenance

- **Keep recurring and Money Guide tests stable across calendar changes.** The recurring test now checks the salary label for the month it lands in. Company tax replays use the fixture’s 2026 date so a later host year cannot prevent the guide from reading the requested reports. The coral colour keeps the same RGB value with an unambiguous Rust literal.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #675](https://github.com/openbudgetfun/openbudget/pull/675)
- **Declare the Apple push key references.** `monosecret.toml` has an isolated `push` profile naming the three 1Password references for LeptosKit Cloud's Apple push key. Nothing reads it yet: OpenBudget does not send push notifications.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #662](https://github.com/openbudgetfun/openbudget/pull/662)
- **Say why a signed iPhone build failed.** The `ios-store` workflow now names the reason a signed build failed instead of only saying that it did. It prints recognised errors made of an allow-listed set of words, masks everything else, and still never prints or uploads the raw build log. The iOS store tests now run in CI.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #663](https://github.com/openbudgetfun/openbudget/pull/663)
- **Run the iOS store tests on a Mac.** The iOS store tests now run with the older Bash that macOS ships, and the report of a failed signed build keeps a few more of Xcode's own words.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #664](https://github.com/openbudgetfun/openbudget/pull/664)
- **Let the recovery rehearsal expect the first look at each budget.** The rehearsal starts the app on restored data, and the app's hourly job may note which categories are over budget before the rows are counted. The check now accepts those notes, for budgets that are not archived and for this month, and still refuses anything else.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #666](https://github.com/openbudgetfun/openbudget/pull/666)

### Continuous integration

- **Sign the Windows downloads.** With the repository variable `WINDOWS_DOWNLOAD_SIGNING_ENABLED` set to `true`, a release signs the Windows app, its installer and uninstaller, and the `openbudget` command for both kinds of Windows computer with Microsoft Artifact Signing. GitHub signs in to Azure without a stored password. If signing fails, the release gets no files rather than unsigned ones. It is off until the Azure account exists: see `docs/store/desktop-signing.md`.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #656](https://github.com/openbudgetfun/openbudget/pull/656)

## [1.4.0](https://github.com/openbudgetfun/openbudget/releases/tag/v1.4.0) (2026-12-30)

Grouped release for `openbudget`.

### Features

- **Record what each connected AI app last did and suggested.** Connected AI apps now show when they last asked OpenBudget for something. The time shown before came from the sign-in layer, which only saw an app connect or renew its access. It stays empty until the app's first call. Each suggestion now keeps the connection that made it and the app's name, so the app can say who a suggestion came from. The Settings screens do not show this yet.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #623](https://github.com/openbudgetfun/openbudget/pull/623)
- **Lay out every email in `crates/mail`.** `openbudget-mail` renders every email with `leptoskit_email` and has no database, so its tests build without the server. `cargo run -p openbudget-mail --example gallery` writes all of them to one page with invented data. The logos are `assets/email-lockup.png` and `assets/email-lockup-night.png`; emails already sent keep loading them, so neither may be renamed or removed.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #632](https://github.com/openbudgetfun/openbudget/pull/632)
- **Add a client for banks reached with a pasted SimpleFIN setup token.** SimpleFIN Bridge and Lunch Flow give people a one-time setup token for banks OpenBudget has no direct connection to. The backend can now claim such a token, read accounts and posted payments as exact minor units, and plan how far back to ask for history. It calls only the exact HTTPS hosts named in the new `SIMPLEFIN_ALLOWED_HOSTS` setting, follows no redirects, and keeps the token and credentials out of errors, logs and `Debug` output. The setting is unset by default, which leaves the feature off, and no route or screen uses the client yet.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #622](https://github.com/openbudgetfun/openbudget/pull/622)

#### Turn a pasted SimpleFIN setup token into banks that keep up to date

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #644](https://github.com/openbudgetfun/openbudget/pull/644)

`simplefin/connect` spends a one-time setup token and keeps what it was exchanged for sealed under the new `SIMPLEFIN_TOKEN_ENCRYPTION_KEY`. The bank accounts it covers join the shared list of linked bank accounts. The provider does not say what type each one is, so a person says it when they make an account for one, and has to confirm before one updates an account they already have. Up to two years of history arrives first, and new payments follow every six hours, within twelve requests a day for each connection. A bank or account that fails is reported on its own and the others go on.

Disconnecting, leaving the budget, or deleting the budget or the account deletes the sealed address, and what was imported stays. The routes stay off until both settings are there, no plan is needed, and no screen uses them yet.

An opening balance made from a bank's figure no longer takes off payments made after the day that figure was true, and Reconcile no longer counts them as part of it.

### Fixes

- **Tell AI apps to ask which payment you mean.** When you ask a connected AI app to change something and your words fit more than one item, such as "the Supermarket payment" when there are many, OpenBudget now tells the app to ask which one first. That does not apply when only one fits, or when you said which, such as "the latest".
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #653](https://github.com/openbudgetfun/openbudget/pull/653)
- **Make AI apps show a delete before it happens.** An AI app connected to OpenBudget can no longer delete something in one step. The first request shows exactly what would go and deletes nothing. Only a second request with the code from the first one deletes, and the code stops working after 10 minutes, after one use, or if anything it covers has changed. The same goes for replacing the starting figure that spending cuts are measured from. Every amount an AI app reads now comes with the amount written out in its currency, so it is harder to get the size wrong. Tax categories that do not exist for a budget are refused, and a budget with no tax profile says so.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #646](https://github.com/openbudgetfun/openbudget/pull/646)
- **Count Monzo payments made around midnight.** An account opened from Monzo's balance counts from the earlier of the budget's day and London's, and the balance is dated from before Monzo is asked for it. A payment made after that balance is no longer taken for one it already had, whichever time zone the budget keeps. Found before Monzo was ever released.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #652](https://github.com/openbudgetfun/openbudget/pull/652)
- **Let a self-registered app manage and remove its registration.** `GET`, `PUT` and `DELETE /oauth/register/{client_id}` answered 500 for every app, because the path's client ID was captured twice. They now work, so an app that signs out can also remove itself from connected AI apps.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #616](https://github.com/openbudgetfun/openbudget/pull/616)
- **Build the Windows app again.** The Windows host now names the `gemma`, `purchases`, `document-picker` and `web-browser` plugins that `leptoskit.toml` lists for every platform, as the macOS and Linux hosts already do. Without them `lk build --platform windows` stopped before compiling.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #606](https://github.com/openbudgetfun/openbudget/pull/606)

### Testing

- **Ask the real model the golden questions, and have it use the MCP tools.** The Money guide's golden questions can now be asked of the built-in model by hand, and a new eval has OpenCode do everyday tasks through `/mcp` on a made-up household, graded on the calls, the database and the figures in the reply.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #630](https://github.com/openbudgetfun/openbudget/pull/630)
- **Keep the outside-app eval in step with the safer MCP tools.** The eval asks for a tax category twice: in a household that has filled in its tax details, where the right code has to be suggested, and in one that has not, where nothing may be. A card payment now has to be saved as one linked transfer.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #651](https://github.com/openbudgetfun/openbudget/pull/651)

### Continuous integration

- **Attach the command line to each published release.** After a release is published, GitHub builds `openbudget` for macOS (Apple silicon), Linux (x86-64 and ARM, static) and Windows, and attaches `openbudget-<target>-v<version>.tar.gz` (`.zip` on Windows) with a `.sha256` file beside each one and a build attestation. The run can also be started by hand for an existing release. It never replaces a file that is already attached.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #617](https://github.com/openbudgetfun/openbudget/pull/617)
- **Ship the `openbudget` command inside the desktop apps.** `tools/desktop/package.sh` lays out each desktop app as it is downloaded, with the `openbudget` command inside: in `Contents/Helpers` on macOS and beside the app on Linux and Windows. The `desktop` workflow now starts that package rather than the raw build. The Mac App Store build does not have the command.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #624](https://github.com/openbudgetfun/openbudget/pull/624)
- **Build and start the desktop apps in CI.** The `desktop` workflow builds the macOS, Linux and Windows apps without signing them, starts each one and drives it to the sign-in screen. It fails when a window is blank, a press does nothing or the live server cannot be reached, and it keeps the screenshots. It runs when a desktop host changes and once a week.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #606](https://github.com/openbudgetfun/openbudget/pull/606)

#### Attach the desktop apps to each published release

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #634](https://github.com/openbudgetfun/openbudget/pull/634)

Each release now carries the desktop app beside the `openbudget` command, all attached in one step once every file has been built and installed:

- macOS (Apple silicon): `.tar.gz` with the OpenBudget app, not yet signed by Apple
- Linux (x86-64 and ARM): `.tar.gz` and `.deb`
- Windows (x86-64): `.zip` and an installer that needs no administrator

The command gains Intel Macs, Windows on ARM and a `.tar.gz` for Windows. Checksums move to one `.sha256` and one `.sha512` for each target, named without the archive's extension. The `cli-downloads` workflow is now `downloads`.

- **Sign and notarize the Mac downloads.** With the repository variable `MAC_DOWNLOAD_SIGNING_ENABLED` set to `true`, a release signs the Mac app and the `openbudget` command for Mac with a Developer ID certificate, has Apple notarize them and adds a `.dmg` of the app. If that fails, the release gets no files rather than unsigned ones. It is off until the certificate exists: see `docs/store/desktop-signing.md`.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #640](https://github.com/openbudgetfun/openbudget/pull/640)
- **Build the web app of any branch on request.** The new `web-build` workflow builds a branch's web app and server on GitHub and keeps them for three days, ready to download and run. See Getting started in the README.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #641](https://github.com/openbudgetfun/openbudget/pull/641)

## [1.3.0](https://github.com/openbudgetfun/openbudget/releases/tag/v1.3.0) (2026-12-29)

Grouped release for `openbudget`.

### Fixes

- **Point AI app setup at the MCP address that answers.** The setup guides, plugin manifests and server default sent AI apps to an address that refuses HTTPS. They now use `https://openbudget.fun/mcp`, set once as `server.url` in the MCP `catalog.json`. `scripts/generate-integrations.py` copies it, along with the tool, prompt and resource counts, into the guides, and `--check` fails when one differs. `/.well-known/mcp-connect.json` now reports that OAuth and personal access tokens both work; it said neither did.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #607](https://github.com/openbudgetfun/openbudget/pull/607)
- **Use openbudget.fun as the only web address.** Invite links made in the phone and desktop apps used an address that did not work. They now use `https://openbudget.fun`, and it is the only site whose links the apps open. If an earlier invite did not open, cancel it and send a new one. Desktop checkout now returns to the address the server accepts, and unknown `/.well-known/` paths answer 404 instead of the app's page.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #611](https://github.com/openbudgetfun/openbudget/pull/611)

## [1.2.1](https://github.com/openbudgetfun/openbudget/releases/tag/v1.2.1) (2026-12-28)

Grouped release for `openbudget`.

### Fixes

- **Default the web app's API URL to the origin that served it.** A web build with no `OPENBUDGET_API_URL` or `API_URL` called `https://openbudget-ifiok.leptoskit.dev/` from every domain. On any other domain the browser blocked those requests, because the API answers no CORS preflight. Such a build now calls its own origin. Build-time URLs still win, and server, native and browser extension builds keep the production default. CORS, CSP and credential handling are unchanged.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #603](https://github.com/openbudgetfun/openbudget/pull/603)

### Maintenance

- **Update the release tooling to monochange 0.27.1.** Pin the development shell's monochange CLI to 0.27.1 on its own Nixpkgs input so release validation and planning use the new version without changing other tools, and keep the release versioning fixture running against it.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #602](https://github.com/openbudgetfun/openbudget/pull/602)

### Continuous integration

- **Validate iOS provisioning profiles with typed system plutil reads.** Use `/usr/bin/plutil` directly with typed raw reads for the Apple team, distribution entitlement and expiration date so real provisioning profiles containing dates and binary data validate on macOS runners. Require exactly one matching TeamIdentifier and cover realistic binary-data, date, malformed and mismatched profile fixtures.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #605](https://github.com/openbudgetfun/openbudget/pull/605)
- **Deploy published releases to web production.** After the authenticated release workflow publishes a stable release from a main push, call the existing production deploy workflow with its exact released commit SHA. The deploy job rechecks after approval that the latest published stable release tag still resolves to that SHA, skips a rerun of an already deployed release, refuses to replace a newer manual deploy recorded in the production deployment history, and verifies that the deployment this run created is the only live one. Manual operations, secret sync and rotation, main-only guards, environment protection and serialization are unchanged.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #600](https://github.com/openbudgetfun/openbudget/pull/600)
- **Report missing store signing tokens on the release pull request.** A main-only workflow records whether each enabled signing environment has its service account token, and the `Store signing readiness` check fails the release pull request when that evidence is missing, stale or unsuccessful. It checks presence only, not whether a token works.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #601](https://github.com/openbudgetfun/openbudget/pull/601)

## [1.2.0](https://github.com/openbudgetfun/openbudget/releases/tag/v1.2.0) (2026-12-28)

Grouped release for `openbudget`.

### Maintenance

- **Format the repository to satisfy the format check.** The repository-wide formatter check already fails on `main`. Reformat the existing Markdown, JSON, JavaScript and shell files so commits and CI can pass `format:check` without behaviour changes.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #595](https://github.com/openbudgetfun/openbudget/pull/595)

### Continuous integration

- **Wait briefly for GitHub to list a new release.** After publication, the release gate rechecks an absent release up to ten times, three seconds apart, so GitHub's delayed release list does not fail a successful publication and skip downstream store jobs. Drafts, conflicting releases and API errors still fail immediately.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #596](https://github.com/openbudgetfun/openbudget/pull/596)

## [1.1.0](https://github.com/openbudgetfun/openbudget/releases/tag/v1.1.0) (2026-12-22)

Grouped release for `openbudget`.

### Features

#### Add widgets, dashboards, a gallery and the grammar both ends share

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #572](https://github.com/openbudgetfun/openbudget/pull/572)

`crates/widgets` defines what a widget can read, show and ask for. The server writes the guide an AI reads from it, checks every document against it and reads each pressed button with it; the app draws from the same definitions and says which of them it knows. New endpoints are `widget/*`, `dashboard/*` and `gallery/*`, with a Money guide tool (`make_widget`) and MCP tools (`get_widget_guide`, `list_widgets`, `create_widget`, `update_widget`). Changes go through a preview the server writes and a confirmation the app draws. `OPENBUDGET_GALLERY` set to `review` holds new entries until they are approved, and `off` stops sharing. The migration `widgets_and_gallery` only adds tables.

### Fixes

#### Restore Android store builds with a published CMake package

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #569](https://github.com/openbudgetfun/openbudget/pull/569)

The Play and Solana signing jobs now install CMake 3.31.6 from the stable
Android SDK channel. The previous pin was unavailable on Linux, so setup
stopped before either job could sign a build.

- **Build the macOS and Linux apps again.** Both hosts now name the `purchases` plugin that `leptoskit.toml` lists for every platform. Store purchases stay unavailable there.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #572](https://github.com/openbudgetfun/openbudget/pull/572)
- **Keep what is typed in every text box on the web.** The Money guide's message box and the boxes for sorting tax costs forgot each key as it was typed, because a browser set them back to what was last drawn. They now follow what is typed, and a test looks for boxes that do not.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #572](https://github.com/openbudgetfun/openbudget/pull/572)

#### Verify restored budget counters across server startup

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #575](https://github.com/openbudgetfun/openbudget/pull/575)

The recovery rehearsal now checks that each budget keeps the same change
counts in every area when the server folds pending notes into revisions.

### Continuous integration

- **Keep large GitHub releases within the notes limit.** The release gate links to the full developer and user notes at the released commit when the developer notes exceed 120,000 bytes. To repair the original v1.0.0 publication, dispatch the release workflow on main with `recover_1_0_0` enabled. After publication succeeds, rerun the original failed release job on the tagged push to start store preflights.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #568](https://github.com/openbudgetfun/openbudget/pull/568)

## [1.0.0](https://github.com/openbudgetfun/openbudget/releases/tag/v1.0.0) (2026-12-22)

Grouped release for `openbudget`.

### Store release required

#### Android live receipt scanner host

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #417](https://github.com/openbudgetfun/openbudget/pull/417)

The Android receipt camera plugin has a live scan method alongside its still-photo method. It bundles CameraX and an offline QR decoder, reports document and QR cues, and takes a shot once the paper and print are clear and steady. The scanner returns one bounded JPEG with optional QR text read from the shot. Android requests camera permission before opening either camera method.

#### Build iOS with a CocoaPods-resolvable RevenueCat SDK

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #260](https://github.com/openbudgetfun/openbudget/pull/260)

`purchases_flutter` moves from 11.0.0 to 10.19.0. Version 11 needs
`PurchasesHybridCommon` 20.0.0, which has never been published to the
CocoaPods trunk CDN, so a clean `pod install` could not resolve the iOS
workspace. 10.19.0 is the newest release whose `PurchasesHybridCommon`
dependency (19.17.0) is on trunk, and its Dart API matches every call the
OpenBudget Plus flow makes, so billing behaviour is unchanged.

The iOS project now builds the `Pods-Runner` aggregate target as part of the
shared schemes, so Xcode compiles the plugin frameworks before
`GeneratedPluginRegistrant.m` imports them. The Podfile no longer excludes the
`x86_64` simulator slice, which lets the pods build for the same architectures
as the Runner app.

`ios/Podfile.lock` and `pubspec.lock` are refreshed, which also records the
`package_info_plus` and `solana_kit_mobile_wallet_adapter` pods that were
missing from the stale iOS lockfile.

#### Review interrupted work before mobile updates

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #563](https://github.com/openbudgetfun/openbudget/pull/563)

Request an update hold before sign-in, journal posting or reversal, new
transactions in Jot or the register, recurring changes and store actions.
On compatible phones, review work across all windows before confirming
recovery in Your budgets. Deferring leaves the hold in place. Internal
delivery stays off.

#### Guard interrupted purchases on iOS and Android

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #561](https://github.com/openbudgetfun/openbudget/pull/561)

Serialize store access across windows and record a private claim for the
account before opening a purchase sheet. Method 6 checks the exact attempt
against fresh store evidence. Method 7 reports whether any account has a
pending local claim without opening the store or revealing account details.

#### Keep public phones usable without rollout support

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #564](https://github.com/openbudgetfun/openbudget/pull/564)

Skip update checks for verified, update-disabled public phone builds so
sign-in, editing and purchases work on hosts without the rollout plugin.
Internal builds still require a live grant for protected actions.

#### Document cameras for multi-page scans on iOS and Android

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #429](https://github.com/openbudgetfun/openbudget/pull/429)

The `receipt-camera` plugin gains methods 2 to 4: 2 opens the system document camera and replies with the page count, 3 returns one page's JPEG (at most 1600 pixels on the long side) by index, and 4 forgets the pages. iOS uses VisionKit's `VNDocumentCameraViewController`. Android adds `com.google.android.gms:play-services-mlkit-document-scanner` 16.0.0 and a translucent `DocumentScanActivity` that launches Google's scanner; phones without it (under 1.7 GB of RAM or without Play services) fall back to one photo.

#### Add Google and Apple sign-in through LeptosKit

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #504](https://github.com/openbudgetfun/openbudget/pull/504)

Native builds now include the web-auth plugin. The server exchanges provider codes for rotating OpenBudget sessions and requires the binding held by the initiating app or web tab. Each provider stays hidden until configured.

### Breaking changes

#### Port the app to the entity schema

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #267](https://github.com/openbudgetfun/openbudget/pull/267)

The app now talks to the entity-based protocol end to end. Routes take `:entityId`, every amount is an integer in the currency's minor units, and months are `yyyymm` ints. Realtime refreshes come from `entityStream.watch` and invalidate providers by `ChangeScope`. The plan reads one `budget.getMonth` view, home reads `entity.listSummaries`, and the reports read `report.spending`, `report.monthSummaries` and `report.ageOfMoney`. The app never converts currencies itself: every converted figure comes from the server with its rate, rate date and source.

#### Reset the schema to the entity model

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #267](https://github.com/openbudgetfun/openbudget/pull/267)

Replace budget-owned records with entity-owned accounts, transaction lines and exact minor-unit amounts. Reset local databases before applying the single replacement migration; regenerate clients for the breaking protocol changes.

### Features

- **Add the ISO 3166 country dataset.** Every ISO 3166-1 country now carries reference facts in `openbudget_core/data/countries/<CC>.json` — English name, current currencies, IANA time zones and a `servable` flag — built from IANA tzdata 2026f and CLDR by `tool/bootstrap_country_data.dart`, and inlined as constants by `tool/generate_country_data.dart` (`--check` runs in CI). `Countries.byCode` exposes the dataset; `defaultTimeZone`, `timeZoneChoices` and `defaultFiscalYearEnd` read it. Results are unchanged for GB, US, NG and DE; other countries now default to their own zone and currency instead of `UTC`, and five placeholder sanctions targets (BY, CU, IR, KP, RU) are flagged `servable: false` pending counsel's answer to Q1. Tax-year and indirect-tax fields stay null until the U3–U5 research tasks fill them.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #273](https://github.com/openbudgetfun/openbudget/pull/273)
- **Stream large receipt photos through the native picker and read the kept scan.** Jot and the receipt review accept a JPEG or PNG up to 12 MiB. Files above the one-reply bridge ceiling are copied by an app-owned native picker (iOS document picker, Android SAF) and streamed from app storage to the server's private upload capability; the guest never holds the original. The kept compact scan is downloaded once for AI reading, so the full-size original is not uploaded twice. Small photos, QR consent, PDFs, and editable review keep their existing paths.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #418](https://github.com/openbudgetfun/openbudget/pull/418)

#### Request account deletion in OpenBudget

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #555](https://github.com/openbudgetfun/openbudget/pull/555)

Choose Delete my OpenBudget account in More or Your budgets, then confirm
to send a request to support. Support verifies ownership and reviews shared
budgets before removing an account and associated data.

#### Connect AI apps to the MCP server with OAuth and full budget control

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #419](https://github.com/openbudgetfun/openbudget/pull/419)

`/mcp` now signs in Claude, ChatGPT, Gemini, Grok, Muse and other MCP clients with OAuth 2.1: protected resource and authorization server metadata, client ID metadata documents and dynamic registration, PKCE `S256`, resource indicators, `iss` on every redirect, rotating refresh tokens (non-rotating for Google's redirects) and revocation. People approve a connection at `read`, `propose` or `write` on the app's new `/connect` screen and disconnect it under Settings through `AgentOAuthEndpoint`. The handler speaks stateless MCP `2026-07-28` alongside `initialize` for older versions, adds 33 account, transaction, envelope, goal, schedule and proposal tools gated by level with annotations and `securitySchemes`, and serves the Money guide as server instructions, six prompts and resources for the rules, the never-suggest list, every knowledge card and a per-budget brief. Personal access tokens gain `canWrite` and `createAccessTokenWithLevel`. One migration adds `agent_oauth_client`, `agent_oauth_request` and `agent_oauth_grant`. `integrations/openbudget/` packages the server as a Claude plugin, a portable ChatGPT and Codex plugin and a Gemini CLI extension; `tool/generate_integrations.dart --check` keeps its skill and tool table in step with the server in CI.

#### Create an entity in any country

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #288](https://github.com/openbudgetfun/openbudget/pull/288)

`CreateEntityScreen` replaces its four-country list with a searchable picker over every servable country in `Countries.all`, and a searchable picker over every ISO 4217 currency. Both, and the time zone choice, are one reusable `showObPickerSheet` in `openbudget_ui`: search by name, code or keyword ignoring case and accents, an exact code ranked first, Enter to take the top result, the down arrow into the list, a live result count, and the highlighter, a check and a spoken state on the chosen row. The library carries no strings, so callers pass theirs from `app_en.arb`.

Choosing a country fills the currency (its first bookable one, or USD when none is), time zone and, for a person or sole trader, a read-only tax year row; a company keeps its editable year end. `defaultFiscalYearEnd` now ends an individual's year the day before the country's Gregorian `individualTaxYear` starts, so GB, US, NG and DE are unchanged and Australia ends 30 June; countries with no tax year in the dataset, or a non-Gregorian one, still end 31 December. `CountryInfo.displayName` and `searchAliases` (in `country_display_name.dart`) turn the terse IANA names ("Britain (UK)", "St Lucia") into what people write and find. The year-end row also fixes its swapped day and month.

#### Name receipt failures, show linked documents, mask hidden amounts in place and edit budget settings

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #537](https://github.com/openbudgetfun/openbudget/pull/537)

A refused receipt upload now says why: the link expired, the file was already sent, its size changed, it is too large, or the server refused the budget or role. A busy receipt reader says so and keeps the file staged so reading can be tried again. A save that fails names what failed.

The register shows the documents linked to a transaction and to an account, each with an Open action. With Hide amounts on, screens stay usable and only their figures are masked. Opening originals and invoice PDFs, which can show figures, waits until amounts are shown again. A saved view is still hidden, because the server draws it.

Settings edits the time zone (from the budget's country, with UTC) and a company's fiscal year end, with an Undo. Archiving uses the archive endpoints. The owner can delete a budget after typing its name, with a list of what is deleted. Home reads each budget's overspent, due and pending counts in one summaries request and falls back to one read per budget if that fails.

- **Finish the Plan screen: month tools, templates, quick budget, notes, card payments and the month summary.** The Plan's month tools copy last month's plan and save, apply and delete budget templates. Under the banner, the Plan shows the age of money and opens the ready-to-assign breakdown. The month summary lists the top three priorities by what is still needed, total targets, and "Cost to be me": monthly targets against this month's income. A category's details offer quick budget, built from last month and the three-month averages, and a note editor. Groups move up or down with every category's order sent at once. Open credit cards show what each owes and what was spent this month, each in its own currency. Age of money, templates, quick budget and credit cards each load on their own with their own retry, so one failing read leaves the rest of the Plan in place.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #536](https://github.com/openbudgetfun/openbudget/pull/536)

#### Links, bank linking and fresh screens on every platform

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #532](https://github.com/openbudgetfun/openbudget/pull/532)

- **Links open the app.** `openbudget:` links for invites (`/join`), AI app connections (`/connect`), and the pages bank linking and checkout return to now open the right screen on iOS, macOS, Android, Windows and Linux. Each host queues the link for the guest, and the guest accepts only the app's own scheme and its production and staging origins. A link with credentials, a port, an escape or traversal, a duplicated parameter or an oversized token is ignored, and no link is ever logged. Android also declares App Links for `app.openbudget.app/join` and `/connect`. They take effect once the site serves the release certificate's `assetlinks.json`.
- **Windows host parity.** The Windows runner now installs link opening and the document picker (an rfd dialog parented to the app window). It registers the `openbudget:` scheme for the current user. The new `crates/desktop-host` crate holds the shared desktop pieces, and Linux ships a `.desktop` file that claims the scheme.
- **Bank connections.** A bank whose last sync failed shows the problem the sync reported and how to clear it. The accounts list shows a "needs attention" line that opens the bank sheet. The bank sheet reads its connections again when the person comes back from Plaid's page or another app.
- **Fresh on return.** Accounts, Plan, Recurring and the bank sheet read their data again when the app or tab returns from the background. What is on screen stays in place while the read runs.
- **Recurring no longer blanks.** A failed due-count read now hides only the due banner. Before, it hid the whole Recurring screen.

- **Wallet settings, history and a crypto breakdown in the app.** A watched wallet's page now has a settings sheet to rename the account and choose which EVM networks are read, with networks this server can't read named as such, a look-ahead that ticks networks where the address turned up, and a confirmation before dropping a network that still holds value. A wallet read on several networks lists each network's state, including failed and not-set-up ones. Transactions open on request, page back 50 at a time, can be searched and filtered to those without a category, and take a category, tags and a note. Realised totals per tax year are shown as figures, never advice. Stop watching can keep the account and its recorded values. Reflect gains a Crypto section, by network or by asset, that names currencies with no rate and rates that are old, and is only asked for when the budget watches a wallet.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #518](https://github.com/openbudgetfun/openbudget/pull/518)
- **Ask one question before charting a budget.** The Money guide can draw a budget chart in an Agent UI document, and ask one bounded clarifying question first when a detail such as the month is missing. `ask_budget_question` returns a version 1 `budget_question` view with the question, a plain-text fallback and a model document of `<Button action="ask" value="…">` answers; pressing one sends its value as the next chat message. `ReplyView` gains `on_ask` and `Envelopes::empty()`, so a question document needs no rows, and the document filter now admits the registry's `Button`, `Choice`, `TextField`, `NumberField`, `Toggle` and `Pressable` while rejecting every action other than `ask`. A view still cannot change a budget: proposals remain the only write path. The tool is entity-scoped, hidden from external MCP sessions, retained with the turn by `getMessages`, and bounded to three views per turn with the existing budget view. The prompt teaches the chart, what-if and question paths and keeps chart titles naming the currency and minor unit.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #416](https://github.com/openbudgetfun/openbudget/pull/416)
- **Manage books from a business budget.** Owners can enable double-entry books from More. The Books screens now include account creation and archiving, a period lock, an audit trail, draft deletion and a choice of reversal date. Shared budgets show actions according to the member’s role. Invoices keep the saved draft when issuing fails and explain when email is unavailable.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #527](https://github.com/openbudgetfun/openbudget/pull/527)

#### Keep books and issue invoices from an existing budget

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #519](https://github.com/openbudgetfun/openbudget/pull/519)

Eligible budgets can enable a chart of accounts, post reviewed journals, reconcile imported bank movements with the books and lock completed periods. Businesses can issue numbered invoices with a frozen PDF, send them through configured mail, track payments and see outstanding amounts by currency.

If an email fails, the issued invoice keeps its number and a generic failure message. Provider replies are discarded.

#### Replace the gradient logos with the three-envelope mark

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #255](https://github.com/openbudgetfun/openbudget/pull/255)

The generic gradient "OB" monograms and their contact sheets are gone. The new identity lives as hand-authored SVGs in `brand/`: the mark (three cash envelopes, the middle one full and sealed) in paper, night and one-colour (`currentColor`) versions, a pixel-aligned small mark for 16 to 32 px that follows `prefers-color-scheme`, and the wordmark lockup in each colourway. `docs/branding.md` is now the brand guide: mark, clear space, minimum size, colours from `ObSwatch`, voice, and usage rules.

- `openbudget_ui` adds `ObMark`, a `HookWidget` that paints the mark from the same path data as `brand/mark.svg` (a test keeps them identical), follows the theme or takes an `ObMarkVariant` (`paper`, `night`, `ink`), and can draw the app-icon tile. It depends on `path_parsing` to read the path data.
- `openbudget_scripts` adds `render_brand`, which lays the mark out per platform, rasterises it with `resvg` (now in the devenv shell), and runs `flutter_launcher_icons` and `flutter_native_splash` from those renders. Run it from the repository root.
- `openbudget_app` regenerates every launcher icon (iOS with the iOS 18 dark and tinted variants, an Android adaptive icon with a themed monochrome layer, web, Windows, macOS) and the native and web splash screens on paper and night. The web app gains an SVG favicon and paper manifest colours. These are native resources, so they need a store release rather than a Shorebird patch.
- `AppIconStyle` now offers the mark's colourways (`primary` for paper, `night`, `ink`) instead of the five retired logo variants; a stored retired value falls back to `primary`. The login screen and the App Icon settings screen draw the mark with `ObMark`, and `assets/branding/logos/` is no longer bundled.

- **Fill tax years and indirect tax for Africa, the Middle East and Central Asia.** The 98 servable countries of Africa (including the Indian Ocean and Atlantic territories), the Middle East and Gulf, Central Asia, the Caucasus and the European countries outside the EU/EEA/OECD now carry their individual tax year, default company year end, VAT/GST/sales-tax rates (effective-dated), tax authority, graded sources, `verifiedOn`, `recheckBy` and caveats — task U5 of the tax jurisdictions plan, completing the U3/U4/U5 research pass: every servable ISO 3166-1 country now has research data. Non-Gregorian tax years are modelled with a `calendar` field and caveats: Ethiopia (1 Hamle–30 Sene, 8 July–7 July), Afghanistan (solar year, 21 March–20 March) and Saudi Arabia's Hijri zakat year. Rate changes since 2022 are effective-dated rows, never overwritten: Bahrain 5%→10%, Saudi 5%→15%, Botswana's temporary 12% cut, Kazakhstan 12%→16%, Uzbekistan 15%→12%, Tajikistan 15%→14% (→13% pre-recorded for 2027), Chad 18%→17.5%, Zimbabwe 15%→15.5%, Malawi 16.5%→17.5%, Liberia 10%→12%→13%, Ghana's levy restructuring and Montenegro's 2025 band. Countries with no VAT/GST (the Gulf non-adopters, Iraq, Syria, Libya, Afghanistan, Guernsey, Gibraltar, Greenland, Mayotte, St Helena, Eritrea, the Vatican and the uninhabited territories) use the schema's `none` kind with a source.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #281](https://github.com/openbudgetfun/openbudget/pull/281)
- **Fill tax years and indirect tax for the Americas and Asia-Pacific.** The 101 servable countries of the Americas and Asia-Pacific that task U3 did not cover now carry their individual tax year, default company year end, indirect-tax system, tax authority, graded sources, `verifiedOn`, `recheckBy` and caveats — task U4 of the tax jurisdictions plan, including the non-Gregorian tax years (Nepal's Bikram Sambat, Afghanistan's Solar Hijri) and every rate change since 2022 (Singapore's two GST steps, Indonesia's effective-11% 12%, Malaysia's 8% service tax, India's September 2025 slab reform, Pakistan, Sri Lanka, Laos, Vietnam's alternating 8%/10% windows, Fiji's rise-and-cut, Ecuador, Antigua, the Bahamas, Suriname's new VAT and more). The United States now carries all 51 state base sales-tax rates (with the New Mexico, South Dakota and Louisiana changes dated from primary sources) and Canada all 13 provincial GST/HST/PST/QST rates, including Nova Scotia's April 2025 HST cut. Twenty-nine territories with no broad consumption tax of their own record `kind: none` with caveats; the effective-dates test now covers subdivision rows per ISO 3166-2 code. Africa, the Middle East and Central Asia stay null until U5.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #280](https://github.com/openbudgetfun/openbudget/pull/280)
- **Fill tax years and indirect tax for EU, EEA and OECD countries.** The 44 EU, EEA and OECD members in `openbudget_core/data/countries/` now carry their individual tax year, default company year end, VAT/GST rates (standard, reduced and special tiers, effective-dated), tax authority, graded sources, `verifiedOn`, `recheckBy` and caveats — task U3 of the tax jurisdictions plan. EU rates are primary from the Commission's "VAT rates applied in EU member countries" table; national statutes or authority pages back GB, DE, FI, CH, CA, IS and NZ; the eleven authorities that block automated fetches carry secondary-graded rates and a caveat. Company year-end defaults now come from the data for these countries, so AU, NZ and JP default to 30 June / 31 March / 31 March instead of 31 December; GB keeps its existing 31 March default. Everything else stays null until U4 and U5.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #276](https://github.com/openbudgetfun/openbudget/pull/276)

#### Preview and resume budget imports

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #523](https://github.com/openbudgetfun/openbudget/pull/523)

Bring accounts, transactions, transfers, envelopes and assignments across from YNAB or a budgeting app’s CSV export. A saved preview shows what will be imported and which records already exist. Discarding an unstarted import removes the uploaded files.

Xero CSV imports can bring over customers and sales invoices. Ledger budgets can also import a chart and a dated, balanced opening journal when the accounts can be matched. Bills and credit notes are reported separately and left out.

#### Import budgets from YNAB, Monarch, Copilot, Xero and other apps

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #428](https://github.com/openbudgetfun/openbudget/pull/428)

`openbudget_core` gains `MigrationReader`, which turns another app's data into one `MigrationBundle` (accounts, category groups, envelopes, transactions with split lines, paired transfers, assigned money, goals, contacts and invoices, plus notes on anything changed or left out). It reads YNAB's API plan (`YnabPlanReader`, milliunits, targets, transfers, splits), YNAB's register and plan export (CSV or TSV), Monarch, Copilot, Mint, Rocket Money, Lunch Money and Goodbudget transaction CSVs with each app's sign convention, Xero's contacts, invoices and bills exports (draft: matched by column name, fails loudly), and any other transactions CSV by its column names. Amounts are exact (`parseAmountText`), dates settle their order from the file or the budget's country, and `CsvTable` handles BOMs, quoted newlines and tab, comma or semicolon files.

`DataImportEndpoint` takes files in 300 KB base64 parts (or a YNAB personal access token that is never stored), previews what would come over without writing, and applies in bounded steps that each commit on their own. Every record it makes is linked in `data_import_link`, so a stopped import continues and a repeated one adds only what is new. Reads that fail come back as the import's `error`, and `ynabPlans` returns `YnabPlanList`, because clients do not see exception text. One migration adds `data_import`, `data_import_blob` and `data_import_link`. Xero contacts and sales invoices go to invoicing through `InvoiceImportService.importInvoices` in the same transaction; bills and credit notes are counted and left out. See `docs/data-import.md`.

#### Account deletion and store review blockers

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #325](https://github.com/openbudgetfun/openbudget/pull/325)

`settings.deleteAccount` deletes the caller's entities (cascading to accounts, plan, transactions, books, tax profiles, Plaid connections and wallets) and then the auth user (cascading to sign-in methods, sessions, settings, Money guide rows and billing rows) in one transaction, after asking Plaid to revoke each item through the new `PlaidService.revokeItems`. It throws `ValidationException` while an `active` or `pastDue` entitlement exists, so nobody keeps being charged for a deleted account; a `canceled` plan does not block. No migration: the entity owner foreign key stays `Restrict` and the service deletes entities explicitly.

In the app, `DeleteAccountScreen` replaces its "unavailable" stub with a confirmation flow backed by `accountDeletionProvider`, and `AuthNotifier.forgetDeletedAccount` clears the stored sign-in. Settings opens `LegalLinks.privacyPolicy` and `LegalLinks.termsOfService` through `legalLinkLauncherProvider` instead of a "coming soon" toast, and the two remaining stub rows are removed. The iOS and macOS `Info.plist` files declare `ITSAppUsesNonExemptEncryption` as false (the app only uses HTTPS), and macOS declares the finance category the Mac App Store requires.

#### Share an entity with members who hold roles

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #439](https://github.com/openbudgetfun/openbudget/pull/439)

New `entity_member` and `entity_invite` tables (one migration) let an owner share an entity. `EntityAccess.requireOwned` becomes `requireAccess`, which checks an `EntityPermission` (`read`, `write`, `books`, `manageMembers`, `owner`) against the caller's `EntityRole`: owners hold everything, admins everything but the owner tasks, editors read and write, accountants read and keep the books and tax records, viewers only read. Every call site was sorted into one of those; the default is `write`, so an unsorted site refuses a viewer. `MemberEndpoint` lists people, invites by single-use link or email (SHA-256 token hashes, seven-day expiry, email-bound invites check the signed-in account's addresses), previews and accepts invites, changes roles and removes or lets members leave; only the owner manages admins. `entity.list`, `entity.listSummaries` (now with `role`), the agent's `list_entities` and requested net-worth scopes include shared entities, and each person's assistant proposals stay their own. `EmailSender` gains `sendEntityInvite`; set the optional `appPublicUrl` password to put the app's origin in invite emails.

#### Track fines, penalties and fee notices with deadline reminders and a savings review

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #432](https://github.com/openbudgetfun/openbudget/pull/432)

Adds the `notice` table (one migration), `NoticeEndpoint` (`list`, `create`, `update`, `delete`, `review`) and an hourly `NoticeReminderFutureCall` that emails owners 7, 3 and 1 days before each deadline and on the day, saying what missing it costs. `openbudget_core` gains `NoticeKind`, `NoticeStatus`, `NoticeAction`, `NoticeStage` and `NoticeDeadline`, `defaultNoticeSchedule` (conservative UK day counts; printed dates win), `noticeOutlook`, `remindersDue` and `reviewFinesAndFees`, which reads past payments per currency for what fines and fees cost and what paying early or on time could have kept. The Money guide gets nine sourced GB cards on council and private parking, the 2026 Private Parking Code (announced), speeding notices, overdrafts, card fees and ombudsman complaints, a "Fines, charges and fees" section in its rules, and the `list_notices` and `review_fines_and_fees` tools, also on MCP. `EmailSender` gains `sendReminder`.

#### Ship the first OpenBudget release

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #220](https://github.com/openbudgetfun/openbudget/pull/220)

The first release of the OpenBudget workspace: a Flutter app on Serverpod 4.1 with Riverpod, Hooks, Freezed and GoRouter, released together as the `openbudget` group. It is a `native` release because it adds RevenueCat, `url_launcher`, `package_info_plus` and the Solana Kit wallet packages, so it ships through the stores rather than as a Shorebird patch.

##### Platform

- Flutter 3.47.7, Dart 3.13 and Serverpod 4.1.0, with the protocol and providers regenerated and the module schema migration applied.
- `monochange` replaces knope for changeset-only releases, with a developer stream (`CHANGELOG.md`, GitHub release body) and a user stream (`WHATS_NEW.md` and `archived_flutter/openbudget_app/assets/release_notes/<version>.json`).
- The infrastructure-as-code and spec-driven tooling are gone; CI checks analyze, tests, formatting, Patrol flows, the widget ban, pinned dependencies, secrets and the generated icon catalog.
- `avoid_stateful_widgets` in `openbudget_lints` now rejects `StatelessWidget` as well as the stateful widget types, so every widget is a `HookWidget` or `HookConsumerWidget`.

##### Budgeting

- Endpoints and models for budgets, categories, envelopes, monthly allocations, goals, transactions (splits, transfers, reconciliation, bulk edits, duplicate detection, CSV import), recurring transactions with auto-posting, payees, transaction rules, reports, FX rates with backend snapshots, institutions with multi-region catalog seeding, Plaid connections, and Solana wallet interpretation and valuation.
- Real-time budget stream updates, email authentication through `serverpod_auth_idp`, and auth-aware routing.
- Every budgeting currency the server writes is validated against `CurrencyCode` (`ValidationException` for unsupported codes, normalized codes stored). The app formats unknown codes as the raw code plus a plain amount and keys aggregations by code, so nothing is silently shown as USD. Wallet asset symbols and Plaid currencies are left untouched.

##### Design

- `openbudget_ui` is rebuilt on the Skribble hand-drawn design system: palette roles resolve through the Skribble theme, a generated `OpenBudgetIcons` catalog of `SkribbleIcon` artwork, and `Ob*` cards, panels and buttons. Every screen is restyled with readable text and every existing action kept.

##### Tax

- `openbudget_core` gains a tax engine contract and rule packs for the United Kingdom (including Scottish rates and student loans), the United States federal system, Nigeria and Germany, for individuals, sole traders and limited companies.
- The server stores tax profiles and categorisation, converts amounts between currency minor units, and builds country reports with bands, return references, opportunities and rule-source metadata.
- The app adds the tax overview, profile form and category sheet, with provider, widget and Patrol coverage.

##### OpenBudget Plus

- `entitlement` table, `EntitlementService` and `BillingEndpoint.getEntitlement`. Each rail records its own subscription row; access holds through `currentPeriodEnd` and the period ending last wins. `BillingPlan` fixes $20 a month with $5 of built-in agent usage.
- Stripe Checkout and billing portal sessions with signed webhooks, RevenueCat App Store and Play Store webhooks, and the Solana Subscriptions Delegation Program rail with a wallet ownership challenge, on-chain verification and an hourly collector that charges 20 USDC per 30-day period. Confirming a Solana subscription never charges twice, and a failed first payment grants nothing.
- The app's `/plus` screen offers RevenueCat on mobile, Stripe on web and desktop, and Solana USDC on web.

##### Agent

- `AgentEndpoint` runs a tool-calling assistant on OpenCode Zen (`deepseek-v4.1-flash`) or the user's own OpenAI-compatible provider, metered at published prices against the included allowance. Bring-your-own keys are stored with AES-256-GCM, and provider URLs that resolve to internal addresses are refused.
- The assistant never writes data: propose tools record pending `AgentProposal`s that the user applies or dismisses, claimed atomically so a proposal applies once.
- A Streamable HTTP MCP server at `POST /mcp` exposes the same tools to external agents through revocable personal access tokens (`AgentTokenEndpoint`), stored as SHA-256 hashes and rate limited per token. The app adds an Agent access screen to create, copy once and revoke them.
- The app adds the assistant chat, proposals and provider screens.

##### Errors and release notes

- Every server exception is a Serverpod serializable exception declared in `openbudget_server/lib/src/exceptions/*.spy.yaml`, so clients match on types such as `ValidationException(message:)` and `EntitlementRequiredException` instead of a generic 500.
- The app reads the bundled release notes, shows them once after an update, and keeps them available from Settings.

- **Generic chart of accounts for countries without a tax pack.** `LedgerChartTemplate.forBooks` now falls back to a country-neutral, IFRS-style starter chart for sole-trader and company books in any country without a chart of its own, instead of returning nothing, so ledger mode works everywhere the later country batches add. The generic charts carry every system role the ledger machinery needs (including `bankClearing`) with no country-specific tax accounts beyond a generic indirect-tax control account, and the existing GB, US, NG and DE charts are byte-for-byte unchanged, pinned by snapshot tests.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #284](https://github.com/openbudgetfun/openbudget/pull/284)

#### Guardrail data in core and neutral tax opportunities (G1)

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #297](https://github.com/openbudgetfun/openbudget/pull/297)

`openbudget_core` now carries the Money guide's guardrail data: per-country
regulatory perimeters, the never-suggest list, signpost triggers and
disclaimer keys for GB, US, DE and NG. `TaxOpportunity` and
`TaxOpportunityView` gain `grade`, `announced`, `signpostOnly`,
`needsEvidence`, `ruleYear` and `assumptions`, and opportunity titles are
neutral noun phrases. Opportunities built on secondary or inferred figures,
or on announced rules, carry no computed saving.

- **Restore books, members, accounts, the plan and recurring schedules on the native backend.** The native backend now answers every household method the earlier server did. That covers books (archive, restore, delete by name, and a version 2 export), people and invites, accounts and valuations, Plan groups, categories and goals, monthly plans with copy and templates, recurring schedules (get, skip one occurrence, count due), and settings with a reporting currency. Each call checks the caller's role on the book before it reads or writes. An id from another person's book is refused. Amounts stay in integer minor units in the book's currency. Recurring schedules post once an hour from the server's background job, and running the job twice never posts an occurrence twice. The app's client gains the matching calls.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #524](https://github.com/openbudgetfun/openbudget/pull/524)

#### Imagined futures

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #435](https://github.com/openbudgetfun/openbudget/pull/435)

`openbudget_core` estimates take-home pay for GB, US, DE and NG (`estimateTakeHome`, `grossForTakeHome`) and projects an imagined future beside today with `imagineFuture`: the month's budget line by line, cash and net worth by year, and when each big cost is met or the pay before tax it needs in time. Eight sourced ideas turn answers into changes. The server adds the `imagine` endpoint (start, future, takeHome, list, save, delete), the `imagined_scenario` table with one migration, and the `list_imagine_ideas`, `imagine_future` and `estimate_take_home` guide and MCP tools.

#### Seed the native institution catalogue and rank it by location

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #507](https://github.com/openbudgetfun/openbudget/pull/507)

The native `institution.list` endpoint (also reachable as `institution.search`)
now seeds the full Serverpod institution catalogue into a fresh database,
updates it idempotently without duplicate rows, and returns institutions ranked
by location popularity markers, digital-first status, and name. Optional search
queries match institution names or websites.

#### Parse typed money amounts in integer minor units

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #252](https://github.com/openbudgetfun/openbudget/pull/252)

Typed amounts were converted with `double.tryParse` and `(value * factor).round()`, so every entry round-tripped through binary floating point before it reached the ledger.

- A new `parseMoneyInput` / `moneyInputError` pair in `archived_flutter/openbudget_app/lib/src/utils/money_input.dart` wraps core's integer-only `parseMinorUnits`, with an explicit `allowNegative` flag that accepts a single leading `-`.
- All typed-amount sites in the app now use it: expense and income, split expense, edit transaction, transfers, recurring create/edit, add/edit account, the reconcile and loan-target dialogs, and CSV import. Invalid or over-precise text shows the field's validation error (`amountInvalidFormat`) instead of silently becoming 0 or a rounded figure.
- Reverse conversions that put minor units back into an editable field use `formatMinorUnits`, replacing the `/ factor` + `toStringAsFixed` copies of `_pow10` in the transaction dialog, account dialog, recurring dialog, loan-target dialog, budget amount keypad hint and goal dialog.
- CSV import still skips rows whose amount cannot be represented exactly, and still accepts negative bank amounts. Fields that only ever accepted positive amounts (expense, income, transfer, split, recurring, edit account, loan target) continue to refuse negatives; account balances, the reconcile statement balance and imported rows still accept them.
- `ObTextField` gained an optional `errorText` so amount fields can surface the new validation message.

#### Add branded sales invoices with emailed delivery and import of past invoices

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #426](https://github.com/openbudgetfun/openbudget/pull/426)

- `openbudget_core` gains `invoicing/`: integer-only invoice totals (per-line or per-invoice VAT rounding, tax-inclusive prices), gap-free number series, derived status (sent, part paid, paid, overdue), the reminder schedule, expected income for forecasts, and the UK VAT invoice rules (full and simplified forms) with their HMRC sources.
- `openbudget_server` adds the `contact`, `invoice_profile`, `invoice`, `invoice_line`, `invoice_payment` and `invoice_delivery` tables (one migration), the `invoice` endpoint, an A4 PDF renderer kept in private storage by SHA-256, public PDF and logo links by unguessable token, an hourly reminder future call, and `InvoiceImportService` for invoices from earlier tools. Emails go to the Kit backend, signed the Standard Webhooks way; set the `invoiceMailUrl` and `invoiceMailSecret` passwords to turn them on.
- The Kit backend serves `POST /api/mail/v1/invoices`: it checks the signature, lays the email out with `leptoskit_email` in the business's colour and logo, and sends it as a LeptosKit-shaped signed webhook or over SMTP (`OPENBUDGET_MAIL_*`, `OPENBUDGET_SMTP_URL`).
- The Kit app adds More > Invoices and `openbudget-serverpod-client::invoice`.

#### Wire native iOS Google and Apple sign-in

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #254](https://github.com/openbudgetfun/openbudget/pull/254)

- The iOS Runner target now ships a `Runner.entitlements` file with the Sign in with Apple capability, applied to every build configuration.
- The Google reversed-client-id URL scheme is read from `ios/Flutter/Secrets.xcconfig` (gitignored, with a committed example) so no client id is committed, and the URL schemes in `Info.plist` expand it.
- The login screen decides social availability through a pure `socialSignInAvailability` function: iOS shows Apple from the native entitlement alone and Google when both Google client ids were supplied, while web and Android keep requiring the Apple service id and redirect URI.
- `config/dart_defines.local.json` (gitignored, example committed) carries the client ids, and the devenv `flutter:app` command passes it to `flutter run`, `build`, `test` and `drive` when it exists.
- Native Google sign-in on iOS and Android only shows when `GOOGLE_SERVER_CLIENT_ID` is also supplied, so the ID token is addressed to the web client that Serverpod's Google provider verifies.
- `server.dart` reads the social provider passwords through tested helpers, and `config/passwords.example.yaml` documents every key.
- The Runner target excludes `x86_64` on the simulator, matching the pod targets' existing `EXCLUDED_ARCHS`, so the simulator build links the arm64-only pod frameworks.

#### Every ISO 4217 currency can be a base currency

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #272](https://github.com/openbudgetfun/openbudget/pull/272)

`CurrencyCode` is generated from `openbudget_core/data/iso4217.json`, the ISO 4217 List One published by SIX on 2026-09-17, and grows from 27 members to 166. Every active code with a published minor unit is included with its published exponent, including the two funds (CLF, UYW) the standard gives four decimal places. The 26 ISO codes and BTC that shipped before keep their names, symbols and exponents exactly.

The 13 codes ISO 4217 publishes without a minor unit are recorded in the data file and rejected: precious metals, units of account, the testing code and the no-currency code cannot hold an amount, so `XXX` is still not a currency. `dart run tool/generate_currencies.dart --check` runs in CI's lint job, beside the generated icon check.

The FX service no longer sends a currency filter to currencyapi.com: the provider rejects a filter naming a code it does not list, and it prices 155 of the 166 codes. It now answers with every currency it prices, and the parser keeps the supported ones. The 11 unpriced codes still work as a base currency, and a cross-currency write falls back to the existing manual-rate path.

#### Book entry pages carry each entry's size

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #427](https://github.com/openbudgetfun/openbudget/pull/427)

`Journal` gains `baseTotalMinor`, a non-persisted field that `LedgerService.listJournals` fills with the sum of each journal's base-currency debits, read in one query per page. No migration: the column is not stored. The Kit's Book entries table and phone list show it as an Amount.

- **Expose typed Serverpod calls in the LeptosKit client.** Add calls for register editing and reconciliation, Plan structure and allocations, payee management, account balances and valuations, password reset, Money Guide proposals, and ledger locks and draft posting.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #389](https://github.com/openbudgetfun/openbudget/pull/389)
- **Section hues, sticker cards and shared hand-drawn charts.** `theme.rs` adds `Hue { pen, wash, fill }` with eight named hues, `hue_for(name)` (stable FNV-1a), `Hue::badge()` for small solid chips, `SIDEBAR`, and warm paper and plum night palettes; theme tests check every hue on every surface in both appearances. `components/charts.rs` holds `LineChart`, `BarChart`, `ShareBar`, `sparkline` and `StageStrip` for Reflect and the forecasting screens. `sketch::sticker` draws an offset paper card, `calm::title_in`, `with_squiggle` and `empty_card` give each section its title and empty state, and fields drawn by `sketch_input` and `sketch_editor` are filled with paper. Plan bars are drawn by state (`plan_table::bar_parts`), untouched forms keep their disabled reason for assistive technology without showing it, and `budget_navigation::navigation_row` marks known destinations with their section icon.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #427](https://github.com/openbudgetfun/openbudget/pull/427)

#### Add one file door for dropped, pasted and picked files in the Rust app

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #402](https://github.com/openbudgetfun/openbudget/pull/402)

- **Recogniser.** `services::intake` recognises a file or pasted text locally and deterministically from its first bytes, extension, declared type and, for text, the CSV header and rows (`import_csv::sniff`).
  - It returns a closed `Recognition`: `One`, `Either` (two plausible readings, the likelier first), `TooLarge` (naming the limit) or `Unusable`.
  - A `Reading` is a bank-CSV `Statement`, a `Receipt`, or `NotYet` (statement PDF, screenshot, spreadsheet, OFX/QFX/QIF/MT940/CAMT, HEIC, email).
  - Every source produces the same `Recognition`, so a model-based reader can be added later as one more source without changing the panel.
- **Door state and panel.** `components::intake` keeps the door's state on `Session` and decides what it says and offers through a pure `plan()`. It draws the panel as a new `ledger_layout::Form::Dialog`: a centred 440-point panel from 900 points, and a bottom sheet below that.
- **Hand-offs.** Each hand-off opens an existing review:
  - `RegisterMemory::hand_over_csv` hands a CSV to the import sheet, which starts its review at once or opens on column matching.
  - A new account made for a CSV continues to its import.
  - `receipt_entry::hand_over` opens the receipt review with the file chosen; nothing is uploaded.
  - Closing the import or new-account sheet drops a pending CSV.
- **Browser listeners and per-screen drops.** The browser's drag, drop, paste and file-input handling lives only in `intake/browser.rs`, behind the web gate, and a source test enforces it.
  - It replaces the register's and the receipt page's own window drop listeners.
  - Those screens now register as waiting for a CSV or a receipt, and take that kind of file straight from a drop or a paste.
- **Overlay.** The drop overlay follows a drag-depth count, so it does not flicker, and it ignores drags that hold no files. It refuses drops outside a budget and says why.
- **Native hosts.** Native hosts get the picker and the camera. LeptosKit has no window file-drop event at the pinned revision.

#### Jot's capture offers on phones

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #411](https://github.com/openbudgetfun/openbudget/pull/411)

On phones, `jot::capture` opens the pad with `Pad::capture` set and the line focused. While the line is empty, the pad's half sheet (`Form::Fit`) shows `jot-capture` under it instead of the suggestion rows:

- "Take a photo" (`jot-capture-photo`): `Act::Photo` runs `intake::pick(Source::Camera)`, which opens the native receipt camera, or a web file input with `capture=environment`
- "Choose a file" (`jot-capture-file`)
- "Add a transaction by hand"

Typing replaces the offers with the note; clearing the line brings them back. There is no drawn viewfinder: the app cannot show a live camera feed in a sheet without the `camera` and `permissions` LeptosKit plugins, so it does not pretend to.

Focus goes back to the tab through `budget_shell::focus_add_tab`, as the Add sheet already did. Rows on a phone no longer show the ↵ mark.

There is no Speak control. The file door's `Place` gains `personal`, and a receipt in a personal budget now says `jotReceiptPersonal`. A business budget without Books keeps the earlier sentence. The Camera Lucide glyph is added to `Icon`.

#### Jot covers and moves money from a sentence

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #411](https://github.com/openbudgetfun/openbudget/pull/411)

The cover and move sentences from `openbudget_intake::sentence` now produce a `Kind::Move` note. The planner lives in `jot/note/moving.rs` and works from this month's Plan, the way the Plan's own Cover sheet does. Each covered category gets one `Transfer`, from Ready to assign or from a category.

- **Source:** a source that isn't named is taken from Ready to assign when it has enough. Otherwise it comes from the category with the most to spare.
- **What the note shows:** every affected category, before and after (`Affected`), with a tick box on each covered category (`Act::Tick`). The source is a blank (`Field::Source`) with its own chooser (`note::sources`).
- **The primary action:** `Act::Move` hands a `plan_money::Change` to the Plan through `Jot::take_request`. The Plan applies it with `Money::apply`, so it uses the existing `budget/moveMoney` calls, notice, Undo and ⌘Z. When the Plan for that month isn't on screen, it opens.
- **Marks on the Plan:** the pad publishes the note's marks into `Jot::marks` only when they change. `plan_table::table` takes them and draws them while the note is open: each affected available figure gets a ballpoint hachure box (`plan-pending`), and the status line is replaced by the mark (`plan-mark`).
- **On phones:** the note opens as a `Form::Fit` sheet capped at about half the screen. The Plan asks for the first marked category to scroll to the top (`Reveal`, `ScrollAlign::Start`).
- **Fresher figures:** opening Jot now reads the month again, so a move is worked out from current figures.
- **Note primary button:** it is now drawn as wide as its words, so the quiet actions sit beside it. `SketchPrimary`'s `w-full` was winning over `w-auto` on the web.
- **Phone move sheet:** the actions are pinned in the sheet's footer.

#### Model reading through Jot and the file door

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #412](https://github.com/openbudgetfun/openbudget/pull/412)

- `services::reader` wraps `openbudget-reader-client`: submit, then poll every two seconds, with the session's token and one renewal on 401. `refusal` maps every `ProblemCode` to one of ten `Refusal`s through a match with no catch-all.
- The web origin is the app's own. Native builds read `OPENBUDGET_KIT_URL` at build time; without it, reading reports "not switched on here".
- Consent is kept per device: `localStorage` on the web, `leptoskit_plugin_store` on native. Nothing is submitted before it.
- `Jot` gains `read: Option<ModelRead>`, one read at a time with a serial so a stopped read's answer is dropped. `Pad::reading` chooses between the read's note and the line's.
- New note kinds `Consent`, `Working` and `Review`, built in `jot/note/reading.rs`. Model output reaches the screen only as the add note's blanks (an `Entry` built from the `Intake`), plain words (control characters removed, length capped), or a CSV handed to the door's existing import review. `Change` is matched exhaustively; model `summary` text is never shown.
- The door keeps the incoming `Material` (PDF, PNG, JPEG or pasted text) and offers `Act::Read` for statement PDFs, screenshots, receipts without Books and pasted text.
- The service's sentence path now uses `openbudget_intake::shorthand::read`, built on the app's `sentence::read`, in place of its own parser. `Date` gains `new` and `naive`.

#### Jot: a local sentence reader and the note it draws

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #411](https://github.com/openbudgetfun/openbudget/pull/411)

`openbudget-intake` gains `sentence::read`, a deterministic reader with no network calls. It turns one line into a `Reading`: an entry (amount, currency, flow, category, payee, account, date and anything it is unsure of), a place to go, a request for the form, a cover or move (read but not yet acted on), a question, something OpenBudget can't do, or text it can't read. It reads only the currencies the budget holds. A clear currency that no account holds becomes `Unclear::Unheld(code)`.

The app's `components/jot` builds a `Note` from a reading (`note.rs`, pure and tested without a screen) and draws it (`view.rs`):

- as a floating pad at 600px and wider
- as a full sheet on phones

The line sits in three places:

- in the sidebar under the switcher, replacing "Add transaction" and its import icon
- as the rail's first item
- as the phone tab bar's centre tab, replacing Add

⌘K, Ctrl+K and `/` open it. The budget search palette and the phone header's search are removed, and the Mac menu's Search opens Jot.

Adds go through `register::save` via a `HandOver` that the register form also accepts (`RegisterMemory::hand_over_entry`). Undo deletes the transaction. `Jot::revision` tells the Plan and the register to read their figures again.

Jot's controls draw their own focus outline in ballpoint ink. `theme.rs` removes the host focus ring from them.

- **Add files by dropping them onto the Mac app.** Drag a bank CSV or receipt onto the OpenBudget window to open the same review as dropping it into the web app.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #405](https://github.com/openbudgetfun/openbudget/pull/405)

#### Connect the Kit reader to the shared AI allowance

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #410](https://github.com/openbudgetfun/openbudget/pull/410)

Reserve and settle managed reader attempts through the private Serverpod usage
route. Report entitlement, allowance, and settlement failures to the caller.

#### Add a signed-in document reader API to the Rust app

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #408](https://github.com/openbudgetfun/openbudget/pull/408)

Provide a typed client and expiring jobs for reviewable transaction candidates from
sentences, text, images and text-layer PDFs. Model processing requires the shared
Serverpod allowance integration.

#### Watch wallets from the file door in the Rust app

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #406](https://github.com/openbudgetfun/openbudget/pull/406)

- **Client.** `openbudget-serverpod-client` gains typed `wallet` calls: `wallet_supported_networks`, `preview_wallet`, `connect_wallet`, `list_wallets`, `wallet_for_account`, `sync_wallet`, `list_wallet_holdings`, `list_wallet_network_states` and `disconnect_wallet`. It also adds `ServerException::WalletPreviewRateLimited`. A network name the client does not know reads as `WalletNetwork::Unknown`, so it never fails the payload.
- **Recognition.** `services::wallet_address` recognises Solana, Bitcoin (Base58Check, Bech32 and Bech32m), XRP Ledger (classic and X-address), EVM (EIP-55 when mixed case) and Tron addresses. Every check runs locally and follows the server's `WalletAddressParser`. Recovery phrases, private keys and 32-byte hex values become `Recognition::Secret`, which keeps only their kind. Typos, testnet addresses, extended public keys and tagged X-addresses become `Unusable::Address`.
- **Door.** `components::intake::wallet` adds the lookup:
  - It asks `supportedNetworks` first. A chain with no reader, or one without its key, is never previewed.
  - It then checks `list` for an address the budget already watches, and only then calls `preview`.
  - It shows each state: looking, found, empty, already watched, not set up, offline, unreachable, rate limited, unreadable, adding and add failed.
  - Opening the door from Watch a wallet focuses an address field. The field clears a secret on the change that brought it, and looks up a whole pasted address at once.
- **Wallet account.** `account_register::wallet` replaces the register for `crypto`/`valuations` accounts. It shows the total, converted with `fx_quote` when a rate exists and named in USD when none does, holdings with exact quantities, missing-price and old-price markers, Read again (`sync`), the address (shortened, in full on demand, copyable on the web) and Stop watching (`disconnect` with `deleteAccount`).
- **Ways in.** Pasting an address anywhere the file door listens, Watch a wallet in the sidebar, on the Accounts overview and in the phone Add transaction sheet, and the file door's own Choose step on a phone. The wallet account reads its budget with `entity` when the session has not seen it yet, so a wallet opened straight from its address still converts to the budget's currency.
- **Grouping.** The sidebar and the Accounts overview list watched wallets in their own group, marked as outside the budget, so their value no longer joins a currency subtotal.
- **Icons.** Adds the Skribble icons `Wallet`, `Refresh` and `Copy` (`Copy` is web only).

#### Add the landing page as `openbudget_site`

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #256](https://github.com/openbudgetfun/openbudget/pull/256)

A new workspace package renders the openbudget.app landing page with Jaspr in static mode. The page is set in the app's Skribble faces on the paper and night colourways from the brand guide. Its envelope desk is a small working budget: visitors drag or tap envelopes to fill them, watch full ones seal, and switch currencies to see the headline change. The desk runs on `web/site.js` (9 KB, no dependencies) and reads as a picture without JavaScript.

- `lib/site_config.dart` holds every outbound link. A download without a URL renders as a "Coming soon" stamp; giving it a URL makes the stamp a link on the next build.
- `dart run tool/build.dart` runs `jaspr build` with the sitemap domain from the config. It removes the `packages/`, `.dart_tool/` and `.build.manifest` files build_runner leaves beside the pages, and fails unless `index.html`, `404.html` and `sitemap.xml` exist. The output is about 250 KB.
- `dart run tool/render_images.dart` draws the favicon, the social card and the home-screen icon from `brand/`.
- The package README documents development, the build, and a Cloudflare Workers static-assets deploy with the `cf` CLI. Nothing deploys automatically.
- CI runs the site's `jaspr_test` suite alongside `openbudget_core`'s Dart tests.

#### Double-entry books in the app

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #250](https://github.com/openbudgetfun/openbudget/pull/250)

Business budgets can now keep double-entry books. The More screen shows a Books entry for sole-trader and company budgets: envelope budgets get a one-way "enable books" confirmation that seeds the chart of accounts, and ledger budgets open the Books screen. Books has three tabs — journals (newest first with draft/posted/reversed status chips), the chart of accounts grouped by account type with archived marks, and a trial balance with an as-of date picker, per-account debit/credit totals and a balanced indicator. The journal editor validates live against the shared core rules while typing (debit total, credit total, difference), saves drafts, posts behind a "posted journals are permanent" confirmation and deletes drafts; posted journals open read-only with a reversal action that asks for a reversal date. A lock-date setting on the Books screen calls `setLockDate` to freeze closed periods. Amounts travel as integer minor units and render with the app's currency formatting.

Draft journals now reopen with their stored lines: the editor loads them through the new `listJournalLines` read, prefills account, side and amount per line and re-saves the same draft via `journalId` instead of creating a second one, with loading and retry states while they load. The journal detail screen lists every journal's lines — posted, reversed and drafts opened read-only — with account, debit/credit per line and totals, so drafts no longer show the "lines can't be shown here yet" note. The Books screen reads the persisted lock date back through the new `getLockDate` read (or "No lock date set") instead of keeping it only for the current session, and saving a lock date refreshes it.

#### Double-entry ledger foundation: core model, posting service and trial balance

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #248](https://github.com/openbudgetfun/openbudget/pull/248)

`openbudget_core` gains a pure-Dart ledger module: the five account types with their normal balances, the stable system-role set (bank, AR/AP, VAT control, payroll liabilities, directors' loan, retained earnings, opening-balance equity, suspense, rounding, realised/unrealised FX, owner drawings), draft-journal validation (at least two one-sided positive lines, exact-decimal FX conversion with the per-currency exponent, balance in the functional currency and per transaction currency for single-foreign-currency journals), trial-balance computation with a hard error on imbalance, and starter charts of accounts for GB/US/NG/DE companies and sole traders (SKR04-style German numbers marked unverified).

`openbudget_server` adds the `ledger_account`, `journal`, `journal_line`, `ledger_period_lock` and `ledger_audit_event` tables, an `accountingMode` field on `Budget`, and a `LedgerEndpoint` with ownership checks on every call: `enableLedger` (validates the budget's tax-profile entity kind is soleTrader or company and seeds the chart from the jurisdiction template), account listing/creation/archival, draft save/edit/delete, posting, reversal (posted journals are immutable — corrections are reversal journals), journal listing with date filters, `setLockDate` (posting or reversing on or before the lock is rejected) and `trialBalance(asOf)`. Every post, reversal, lock change and mode switch writes an audit event row. One Serverpod migration ships with this change; generated client protocol is committed.

#### Ledger reads and integer-only amount parsing

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #250](https://github.com/openbudgetfun/openbudget/pull/250)

`openbudget_server` adds two ledger reads, `listJournalLines(journalId)` and `getLockDate(budgetId)`. Both check ownership and require a ledger budget, and need no migration. `openbudget_core` adds `parseMinorUnits` and `formatMinorUnits`, which parse and render plain amounts with integers only and refuse input with more decimals than the currency has. The tax screens' `double`-based helpers are replaced by them, so a tax form now rejects `12.345` for a two-decimal currency instead of rounding it. `LedgerValidationIssue` gains `lineIndex`, the zero-based line an issue refers to.

- **Add the shared LeptosKit client foundation.** Add the initial shared LeptosKit client shell and platform hosts alongside the existing Flutter app. The shell does not yet connect to Serverpod or offer sign-in or budgeting.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #339](https://github.com/openbudgetfun/openbudget/pull/339)

#### Native LeptosKit 0.5 backend, Monthly Spending Cuts, and CI benchmarks

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #478](https://github.com/openbudgetfun/openbudget/pull/478)

- Replaced Serverpod completely with a unified native Rust LeptosKit backend (`openbudget-db`, `openbudget-core`, `leptoskit_auth`, `leptoskit_idp`, `leptoskit_mcp`, `leptoskit_agent_ui`, `leptoskit_email`, `leptoskit_wire`) and renamed `openbudget-serverpod-client` to `openbudget-api` speaking LKW v1 columnar binary + LZ4 by default.
- Added Monthly Spending Cuts ("Saved from spending") across core, DB, API, UI (`/budgets/:entity_id/more/cut-spending`), and MCP (`review_spending_cuts`, `propose_set_spending_cut_target`, `set_spending_cut_target`, `cut_spending` prompt) designed to work in tandem with email-enabled AI apps without OpenBudget ever connecting to Gmail or reading email.
- Added automated Before/After performance, wire-size, and bundle-size benchmarks (`openbudget-bench`) with emoji reports and CI regression locks (`benchmarks/baseline.json`).

- **Goals screen in the Rust app.** A Goals route under More, also shown as the last step of setting up a budget, reads templates, saved goals and income ideas from the `goal` endpoint. It sends template answers in minor units, keeps "Do you enjoy this?" answers and replans, saves a goal only when asked, remembers the person's kind of work, and opens cited sources. Money guide cards can set a goal. The serverpod client gains the goal views and calls.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #434](https://github.com/openbudgetfun/openbudget/pull/434)

#### Life goals planned from the budget's own spending, with income ideas and guide tools

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #434](https://github.com/openbudgetfun/openbudget/pull/434)

`openbudget_core` gains `src/goals/`: seven goal templates (travel, investing, a savings target, a home for family, a first home, a safety net and a custom goal), `planGoal` for the monthly saving a goal needs against the budget's spare money, trims to flexible spending that ask about enjoyed lines last and least, FCA projection-rate illustrations at 2%, 5% and 8%, `suggestGoals` from spending habits, ten cited income ideas, and median pay by kind of work and industry (ONS ASHE 2026 for the UK, BLS OEWS May 2025 for the US).

`openbudget_server` adds the `goal` endpoint (`start`, `plan`, `list`, `save`, `delete`, `incomeIdeas`, `answer`, `setSector`). A saved goal is a `life_goal` row backed by an envelope under a "Goals" category with a target-by-date envelope goal. "Do you enjoy this?" answers reuse `life_preference` through a new `questionKey` column. The Money guide gets `list_goal_templates`, `plan_goal`, `list_goals`, `get_income_ideas` and `propose_set_goal` (a new `setGoal` proposal kind), and its prompt says never to compare the person with others or name an investment product. One migration, `life-goals`.

- **Serve `/mcp` from the app server with LeptosKit.** The MCP server now runs in `openbudget_kit` on LeptosKit's `leptoskit_mcp`, which handles protocol versions, `server/discover`, level-filtered tool lists, step-up challenges, browser origins, body limits and auditing. Serverpod keeps the OAuth authorization server, personal access tokens and every tool, prompt and resource, which the app server reaches through a token-authenticated JSON-RPC gateway at `POST /agent/v1/mcp-gateway` (`AgentMcpGateway`, replacing `AgentMcpHandler`). The gateway re-checks the token and its level on every call and answers `caller/get` so the app server can verify bearer tokens. `tool/generate_integrations.dart` also writes `openbudget_kit_backend/src/mcp/catalog.json`, and `--check` keeps it in step. Deployments route `/mcp` and `/.well-known/mcp-connect.json` to the app server and set `OPENBUDGET_MCP_PUBLIC_URL` to the same URL as `mcpPublicUrl`; `OPENBUDGET_MCP_ALLOWED_ORIGINS` on the app server replaces the `mcpAllowedOrigins` password.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #431](https://github.com/openbudgetfun/openbudget/pull/431)
- **Show views and what-if forecasts to AI apps over MCP.** Three read-level MCP tools let AI apps show interfaces: `get_view_guide` (also the resource `openbudget://guide/views`), `show_view`, and `forecast_what_if`, which projects windfalls, bonuses, raises, new costs and investments against today's path (`forecastScenarios` in `openbudget_core`) and returns a ready-made chart view. `imagine_future` results also come back with a saved view of the imagined future (`ImagineView`). The app server renders views into the MCP Apps widget `ui://openbudget/view` with LeptosKit's `AgentUiViews`, so Claude, ChatGPT, Gemini and Grok show them in the chat. Views are saved in a new `agent_view` table for 90 days and open in the app at `/views/<id>`, which hosts the same widget in a sandboxed frame and draws through `POST /api/views/v1/<id>/render` with the person's sign-in. The app's CSP gains `frame-src 'self'`, and the app server reads `OPENBUDGET_API_URL` for views.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #438](https://github.com/openbudgetfun/openbudget/pull/438)
- **Measure Money guide accounting skill retrieval.** The guide retrieves sourced bookkeeping workflows for the current book and can use published rules from primary-source cards where a tax engine is unavailable. The live eval can run selected accounting suites on OpenCode Go with DeepSeek V4.1 Flash. It verifies that cited sources reached the model and saves the results with the provider, revision, and skill evidence.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #468](https://github.com/openbudgetfun/openbudget/pull/468)

#### Render Money guide citations, disclaimers and the conversations-left estimate (G11)

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #321](https://github.com/openbudgetfun/openbudget/pull/321)

The assistant feature now presents itself as the Money guide (`docs/money-guide.md`, section 3). The `assistant*` ARB keys keep their names; their values and the Plus copy say "Money guide", and a widget test scans every assistant screen for a visible "assistant" label.

- Replies keep the server's `AgentEvent.citations` and `touchesTaxOrInvestment`, and stored messages read `citationsJson`, as `AssistantSource` values on `AssistantTimelineItem.assistant`.
- `parseCitedReply` numbers `[^key]` markers in order of first appearance, reuses a key's number, drops markers with no source and lists uncited sources last.
- Marks render as `TextSpan`s on a spot-ink wash, padded with no-break spaces so they wrap with their word, with a tap recognizer, a "Source N: title" semantics label and a 44-point near-miss target. Tapping one, or the "N sources" button, opens `AssistantSourcesSheet`.
- `SourceGradeChip`, `SourceLinkText` and `openSourceLink` move out of `universal_tax_panel.dart` into `tax/widgets/source_widgets.dart`, so the tax panel and the sources sheet share one badge and link style.
- Flagged replies show `assistantDisclaimer` under the message; the usage meter shows `assistantConversationsLeft` when `AgentUsageView.conversationsLeft` is set.

- **Add citations to the generated agent protocol.** The generated Serverpod client gains the `AgentCitation` model, `AgentEvent.citations` and `AgentEvent.touchesTaxOrInvestment`, and `AgentMessage.citationsJson` and `AgentMessage.touchesTaxOrInvestment`, for the Money guide's server-checked citations.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #317](https://github.com/openbudgetfun/openbudget/pull/317)

#### Resolve and store Money guide citations (G9)

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #317](https://github.com/openbudgetfun/openbudget/pull/317)

`AgentService` resolves every `[^key]` in an assistant reply against the tool results stored in the conversation: a `search_knowledge` card's `citeAs`, or a tax tool result's `citeAs`. A pure `CitationCatalogue` in `money_guide/citation_resolver.dart` strips keys it cannot resolve, including a real card id the model never retrieved, before the reply is stored or sent. The reply arrives whole, so the stored text, the streamed `textDelta` and the history the model sees next are the same string and no key can be split across chunks.

`agent_message` gains `citationsJson` and `touchesTaxOrInvestment` (one migration, `money-guide-citations`), and the `textDelta` `AgentEvent` carries `citations` and `touchesTaxOrInvestment`. A reply touches tax or investment when it cites a card whose perimeter is not `general`, or a tax report or summary.

`get_tax_report` now returns `citeAs` as `report-<startYear>`, and `get_tax_summary` returns `citeAs` as `summary-<startYear>` with the pack's authority pages in `sources`. A universal-layer summary carries neither, so it cannot be cited.

- **Add conversationsLeft to the generated usage view.** The generated Serverpod client gains `AgentUsageView.conversationsLeft`, an estimate of how many typical Money guide conversations the remaining allowance covers, for the conversations-left line of the app.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #319](https://github.com/openbudgetfun/openbudget/pull/319)

#### Keep Money guide calls under the context ceiling (G10)

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #319](https://github.com/openbudgetfun/openbudget/pull/319)

`ContextBudget` in `money_guide/context_budget.dart` builds the history of every model call. When the history passes 32,000 estimated tokens it replaces the bodies of tool results older than the last two turns with `{"elided": true, "tool": "...", "citeAs": "..."}`, once per crossing, so the provider's prompt cache breaks once and not on every call. The stored rows are never rewritten and the compaction is replayed from them on each call, so no migration is needed and the citation catalogue still resolves every key an elided result carried.

No call carries more than 40,000 estimated tokens. A user message longer than 4,000 estimated tokens is refused before any call. If a call is still over the ceiling after compaction, tool results are elided oldest first for that call only, and if it cannot fit even then the turn stops with a "conversation too long" error and no call is made.

`AgentUsageView.conversationsLeft` is the remaining allowance divided by the median cost of the user's newest 20 metered conversations, rounded down. It is null below three conversations, for bring-your-own providers, and when the typical conversation costs nothing. `AgentUsageService.view` takes an optional `now` so tests can pin the subscription period.

- **The Money guide knowledge base: card format, generator and index.** Knowledge cards now have their format and tooling (`openbudget_server/knowledge/`, docs/money-guide.md sections 4.1 and 4.2). `dart run tool/generate_knowledge.dart` parses the Markdown front matter, validates every card — sources, the 300-word limit, the guardrails wording lint, and that every `{{figure:id}}` placeholder exists in the country pack for each listed tax year — and writes the cards as Dart constants under `lib/src/money_guide/knowledge/`; `--check` fails when the committed constants drift, and CI runs it in the lint job. A pure-Dart BM25 index ranks cards with the title/keyword/body weights of section 5.2 and filters by country, tax year and entity kind. Five sourced sample universal cards ship with it.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #296](https://github.com/openbudgetfun/openbudget/pull/296)

#### Bring the Money guide to the native server

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #535](https://github.com/openbudgetfun/openbudget/pull/535)

- `agent/chat` and `agent/chatComplete` run guide turns again: the included
  Zen provider for Plus and Private plans, or the person's own provider with a
  key sealed at rest. Nothing configured means the guide refuses to run.
- Usage is held before each model call and settled or released after it,
  within the $5 allowance per plan period. Stale holds are released hourly.
- `agent/getUsage`, `agent/deleteConversation` and the provider settings
  methods (`save`, `get`, `clear`) are back. A saved key is never returned.
- Proposals are claimed once and applied in one transaction; a failed effect
  leaves the proposal pending. Goal and preference proposals are saved by the
  planning module's own writers, exactly as `goal/save` would save them.
- The guide's goal, imagine, purchase and notice tools answer through the
  planning module, `search_transactions` reads the register's own query (date
  range, text, lines and base currency again), and `get_spending_summary`
  is built from the spending report.
- The guide's tax report, summary, calendar and category tools read the tax
  screen's own methods. A report or summary lists its sources and can be
  cited, and the calendar lists the next ten deadlines. Tax coding proposals
  are applied through the tax writer, which checks the code and writes the
  audit.
- The system prompt, knowledge cards, citations and the context budget match
  the earlier server byte for byte.
- `openbudget-api` gains `guide_chat`, `guide_usage`, the provider settings
  calls and `delete_agent_conversation`.

- **Add the Money guide prompt.** `MoneyGuidePrompt` replaces `AgentPrompt` in `openbudget_server/lib/src/money_guide/money_guide_prompt.dart`. Every model call now opens with two system messages: the static rules of `docs/money-guide.md` section 7.2, identical for every entity so provider prompt caching is shared, and a generated entity brief. The rules cover guidance-not-advice framing, sourced-facts-only with `[^key]` citations, jurisdiction states, the never-suggest list, wording, signposting and propose-only changes. The brief carries the country, entity kind, base currency, tax year, the state of each tax section (`full`, `preview` or `universal`) from the pack manifest, the rules version, the guidance perimeter and professional, the recorded residence and US-person answers, the indirect-tax rates of a country without a pack, and the ids and titles of the knowledge cards the model may read. It never carries the entity name or any identifier. Golden snapshots pin the brief for GB, US, DE, NG and Kenya.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #316](https://github.com/openbudgetfun/openbudget/pull/316)
- **Add Money guide read tools (G7).** `get_spending_summary`, `get_tax_calendar` and `get_tax_summary` are registered in `AgentToolRegistry` and exposed over MCP. `get_spending_summary` aggregates up to 12 months of income and spending per envelope and category group with totals, monthly averages and a spending trend. `get_tax_calendar` returns the next pack deadlines (capped at 10) or the universal tax-year end. `get_tax_summary` returns the U8 tax-ready summary totals for any country with `citeAs`. All three carry the `guidance` block and enforce ownership. `get_crypto_tax_summary` is left out pending C9.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #311](https://github.com/openbudgetfun/openbudget/pull/311)
- **Add search_knowledge and the guidance block (G6).** The Money guide now has a `search_knowledge` tool backed by the G2 BM25 index, registered in `AgentToolRegistry` and exposed over MCP. Results carry `citeAs`, resolved card bodies and a `guidance` block. Entities in a country without a pack get a universal hint from `get_tax_report` instead of an error, and the MCP `instructions` carry the short guardrail rules. Every tax and knowledge tool result now carries a `guidance` block with the disclaimer key, scope statement, jurisdiction state, rules version and signpost targets.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #308](https://github.com/openbudgetfun/openbudget/pull/308)

#### Connect AI apps and manage sign-in natively

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #557](https://github.com/openbudgetfun/openbudget/pull/557)

AI apps can now connect. The `leptoskit_idp` authorization server now
serves discovery, token, revocation and registration endpoints, knows the
`openbudget.read`, `openbudget.propose` and `openbudget.write` scopes, and
hands sign-in to the `/connect` screen, where the person picks an access
level. The approval call also accepts a list of budgets; the app's connect
screen does not offer that choice yet, so a connection made there reaches
every budget the person can read. A connection limited to some budgets is
refused every other budget by the shared membership checks that tool calls
and resource reads go through, and a connection with no stored budget choice
reaches nothing. Approving a lower access level than an app holds
disconnects it first, so its earlier tokens stop.

`/mcp` accepts only personal access tokens and tokens issued for it, checks
both on every request, and stops a revoked token, a disconnected app or a
disabled account at once on every server. Malformed
`OPENBUDGET_AGENT_OAUTH_APP_SCHEMES` or `OPENBUDGET_OAUTH_TRUSTED_PROXY_HOPS`
values stop the server from starting.

Personal access tokens are limited to ten unrevoked per person, named with 1
to 60 characters, and listed without their secret; revoking someone else's
token is "not found". Saved views are kept 90 days, at most 200 per person,
with size limits, and disappear when their budget is no longer readable.

Removing or demoting a budget member takes effect at once for every write
and every AI app call, on every server; only the app's read-only requests may
use the ten-second membership cache.

People can list their signed-in devices, sign one out, sign out other
devices or everywhere, and see which sign-in methods their account has.
Signing out everywhere or resetting the password also revokes every personal
access token and disconnects every AI app; signing one device out does not.
Apple's notices that someone withdrew consent or deleted their Apple account
sign the linked account out everywhere. A deleted Apple account is also
unlinked and its personal access tokens and AI apps end. Notices more than a
day old are refused, and each notice is applied once.

Emailed registration and password-reset codes are kept in the database, so
they survive a restart and work on any server. Only keyed hashes of the
codes are stored, and the address only as a keyed hash and encrypted. Each
code works once, expires after 15 minutes and allows five guesses, even when
the guesses arrive together. A new code replaces the address's earlier
unused codes of the same kind, and an address gets 20 wrong guesses per kind
in a day across all its codes. Registering with an address that already has
an account sends a note saying so, with no code, and never changes that
account's password.

- **Read-only wallets run on the native backend.** Watching a blockchain address now runs fully on the native server: connect, preview, read again, scan networks, network states, holdings with spam verdicts, transactions with category, tags and memo, tax-year summaries and stop watching. Solana (Helius), Bitcoin (Esplora) and the XRP Ledger have readers; prices come from CoinGecko and DefiLlama with asset ids only, never an address. A server with no reader key refuses the read and changes nothing. Bitcoin extended public keys are sealed at rest. An hourly job reads free-plan wallets once a day and revalues the rest from one price sweep. In the app, a holding can be hidden from a wallet's value or counted again, and hidden holdings can be listed.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #515](https://github.com/openbudgetfun/openbudget/pull/515)

#### Crypto breakdown report for net worth (W6.4)

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #306](https://github.com/openbudgetfun/openbudget/pull/306)

`report.cryptoBreakdown(entityId, grouping, {currencyCode})` returns a
`CryptoBreakdownView` of `CryptoBreakdownRow`s: what an entity's wallets are
worth today, by chain (`byChain`, one row per network) or by asset (`byAsset`).
Only counted holdings are summed: priced, with a spam verdict of `clean` or
`allowedByUser`. Each wallet's value in one currency is converted once with
the daily FX the net worth report uses and shared over its holdings by largest
remainder, so the rows, the total and net worth's figure for the same wallets
agree to the minor unit and no double touches a sum. By asset, natives and the
catalogue's canonical tokens merge across networks (all USDC is one row);
every other token is one row per network and asset, with the top eight listed
and the rest as "Other". A currency with no rate is reported in
`missingCurrencyCodes` and left out, never guessed. A foreign entity is
`Forbidden`. No migration: the views are not tables.

#### Add combined and historical net worth reports

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #267](https://github.com/openbudgetfun/openbudget/pull/267)

`NetWorthService` now returns one coherent current view and a chart-ready
history for the caller's entities. Every account is converted exactly once and
the same converted atoms feed the asset, liability, entity and currency
breakdowns, so rounding never makes the totals disagree. A missing quote leaves
the currency out of the totals and lists it instead of pretending a 1:1 rate.

History rebuilds balances from live transactions and valuations at up to 400
day, week or month points, with one batched fact query per source and one FX
query for the whole range. `ReportEndpoint` also serves spending, month summaries and age of money,
and `entity.listSummaries` gives the home screen every entity in one call.

- **Add `ObChainStamp` for wallet chains.** `ObChainStamp` letters a chain's name on a perforated postage stamp, beside `ObCurrencyStamp`. Each `ChainFamily` prints in one fixed spot ink (Bitcoin tangerine, EVM lilac, Solana teal, Tron pink, XRP Ledger sky, and the later families spread over the six inks), follows the day and night print runs, and is drawn with the Skribble pen, with no chain logos. A stamp is `inked` or an outline, with an optional detail line ("zpub", "+ 6") and a value line in tabular figures. `ObChainStampToggle` is the pickable variant: it inks while selected, has a 48 point touch target, and announces the chain and whether it is selected. State words for screen readers come from `ObChainStampWords`, so the app can localise them.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #304](https://github.com/openbudgetfun/openbudget/pull/304)
- **Add shared seams for porting the remaining server features.** `BackendState::secret` reads server-held provider settings (billing rails, bank links, wallet data sources, enclave keys) under the same signing-key gate as sign-in providers. `secret_box` seals tokens, wallet descriptors and AI provider keys with AES-256-GCM in the stored shape earlier rows used, so recovered rows still open with the same key. `billing`, `plaid` and `wallets` get empty modules with RPC dispatch, a router hook for webhooks and a background hook started by the server, and the budgeting dispatcher falls through to `register`, `household` and `reports` extension modules. Nothing changes for a client yet: each new endpoint still answers not found until its module lands.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #507](https://github.com/openbudgetfun/openbudget/pull/507)
- **Restore payees, rules and the register's sort and filter tools.** Manage payees and transaction rules under More: search, add, rename, merge and delete payees, set a payee's default category, and switch rules on or off. A payee's rule now fills in the category on new entries and imports without replacing one already chosen. The register gains flags, income, spending, flagged and reconciled filters, sorting, a date range, hiding reconciled rows, deleting several rows at once, CSV export of the rows on screen, a possible-duplicate warning on entry and a typed exchange rate for foreign-currency entries.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #516](https://github.com/openbudgetfun/openbudget/pull/516)
- **Link bank accounts through Plaid.** Start Hosted Link from Add account, refresh balances and posted transactions, and disconnect a bank while keeping imported history.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #511](https://github.com/openbudgetfun/openbudget/pull/511)
- **Compare private purchase decisions.** Save sourced variants and seller snapshots, compare dated payment schedules, and explicitly project one choice into a private project. Native tables store owner-scoped decisions and immutable catalogue references.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #477](https://github.com/openbudgetfun/openbudget/pull/477)
- **Restore life goals, imagined futures, purchase plans and notice tracking.** Plans now use the budget’s recent income and spending. Saved goals have dated envelope targets, and imagined futures compare take-home pay, cash and net worth. Home and car comparisons include ownership costs. Tracked notices retain printed dates and steps, and reviews show fees and savings separately for each currency.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #517](https://github.com/openbudgetfun/openbudget/pull/517)
- **Bring privacy mode back on the native server.** The Private plan's sealed conversation with the Money guide works again. `/private-ai/v1/chat/completions` and `/v1/audio/transcriptions` forward only requests that carry an EHBP key, and only to the `*.tinfoil.sh` enclave an attestation bundle the relay fetched named, on addresses that resolve publicly. The relay sets the model, a one-completion and 8,192-token output cap and usage metrics, adds the provider key from `TINFOIL_API_KEY`, and passes on nothing the caller sent as a credential, cookie or forwarding header. It checks the plan before reading the body and gives the body a minute to arrive. Each call holds allowance on the Money guide's usage ledger (at most four at once) and is charged the cost the enclave reports, or the reported tokens at ceiling rates, or the whole hold when a success reports nothing, the report names another model, or the answer is lost after sending, times out or is too large. A request that never left, or an error answer without usage, releases its hold, even if the caller has left. A reply is passed back even when its charge cannot be recorded at once; the charge is retried, and a new `usage-hold-charge` job charges privacy and reader holds that expired unsettled at their whole amount. `/private-ai/attestation` is fetched once for concurrent callers, cached for five minutes, remembers a failure for thirty seconds and is only served when the provider is configured; relay answers are never served as a page. `privateAi.status`, `setEnabled`, `guide` and `runTool` read the plan, the stored switch and the budget role; `runTool` runs only the guide's tools, bound to the guide's budget, with arguments up to 64 KiB, and privacy mode leaves out the tool that stores a preference in the person's words. `settings.update` turns privacy mode on only with the plan and the provider, as `setEnabled` does. The document reader now meters on the same ledger, so a plan has one allowance: AI document reading needs an active plan and is refused for people who use their own AI provider, as the earlier server did. A guide turn takes its hold before its provider call and is still settled if its caller leaves. Without the provider key or the Private plan every route refuses and the app says privacy mode is not available on this server or plan.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #549](https://github.com/openbudgetfun/openbudget/pull/549)
- **Run the private Money guide on the device through a pinned Tinfoil bridge.** The web app vendors Tinfoil's browser SDK (`tinfoil@1.4.0`, built by `openbudget_kit/tools/private-ai/build.sh`) as `assets/private-ai/tinfoil-bridge-1.4.0.js`, loaded only when privacy mode is used. The Kit server forwards `/private-ai/*` to Serverpod's relay (`OPENBUDGET_PRIVATE_AI_URL`, else the MCP gateway origin), passing only the headers the relay needs and capping bodies, so the browser stays on its own origin and the page's script policy stays `'self'`. With privacy mode on, the Money guide reads `privateAi.guide`, sends sealed non-streaming requests, runs each tool through `privateAi.runTool`, strips citation keys no tool offered and keeps the conversation in the page only. Settings gains a privacy mode sheet that verifies the enclave on the device before turning the mode on.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #441](https://github.com/openbudgetfun/openbudget/pull/441)

#### Privacy mode: a sealed relay to an attested enclave

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #440](https://github.com/openbudgetfun/openbudget/pull/440)

A new Private plan (`openbudget_private_monthly`, $30 a month, the same $5 model allowance) adds privacy mode. Entitlements gain a `planId` (one migration, `private-ai`, which also adds `user_settings.privateGuide`); Stripe checkouts carry the plan as subscription metadata through the new `billing.createStripeCheckoutForPlan`, and store products use the plan id as their product id. The web server mounts `/private-ai/v1/chat/completions`, `/private-ai/v1/audio/transcriptions` and `/private-ai/attestation`: the relay forwards only EHBP-sealed bodies to a `*.tinfoil.sh` enclave, adds the `tinfoilApiKey`, pins the model, the output cap and one completion by header, holds allowance by body size, and settles the cost the enclave reports in `X-Tinfoil-Usage-Metrics` as an `enclave` usage record (the whole hold when a reply hides its usage). `PrivateAiEndpoint` reports status, switches the mode, hands a device the guide's rules, brief and tools, and runs one tool at a time for it. While the mode is on, `AgentService.chat` refuses, so no guide conversation is stored. See `docs/privacy-mode.md`.

#### Add private receipt inbox endpoints for personal budgets

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #415](https://github.com/openbudgetfun/openbudget/pull/415)

Clients can stage a direct upload, keep a verified original, and page or download kept receipts through the Serverpod receipt API. Keeping the same upload again returns its saved record. Owners can still list and download kept originals after archiving a budget.

The additive migration records the upload purpose and when an original was kept. The inbox only lists receipts explicitly kept through the new endpoint.

#### Add owner-private project drafts and dated cash forecasts

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #471](https://github.com/openbudgetfun/openbudget/pull/471)

The project editor and Money Guide share a dated minor-unit calculation. Read starting cash with `project_baseline`, simulate or reopen with `forecast_project` and save a revision with `save_project`. The migration stores draft inputs separately from temporary agent views.

- **"What if I bought…" screen in the Rust app.** The Kit client gains `purchase.rs` (plan requests and views, preference CRUD) and the `rememberPreference` proposal, which Money Guide shows as "Remember this". A new route `/budgets/:entity_id/more/what-if` (linked from More at every width) plans a home or up to five ways of paying for a car, shows the checks, the month before and after, and colourful hand-drawn charts of net worth, equity across growth cases and rent against buy, with assumptions, sources and signposts. The charts use the shared `components::charts`, with markers for when cash runs out, the rent-or-buy break-even and negative equity.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #425](https://github.com/openbudgetfun/openbudget/pull/425)

#### Purchase plans for homes and cars, remembered preferences, and guide tools

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #425](https://github.com/openbudgetfun/openbudget/pull/425)

`openbudget_core` gains `src/purchase/`: amortisation (repayment, interest-only, part-and-part, rate reversion, overpayments, balloons), LTV bands, England and Northern Ireland SDLT, equity under low, expected and high growth, readiness checks, rent against buy, car finance costing with depreciation and a preference-weighted value judgement, and a month-by-month what-if with cuts and income needed. The server adds the `purchase` endpoint (`planHome`, `planCar`, `housePriceTrend`, preference CRUD), a UK HPI reader, the `life_preference` table (one migration), the `rememberPreference` proposal kind, five Money guide tools, prompt rules for big purchases, and four GB home cards plus a universal car finance card. The UK perimeter now reserves mortgage advice and credit broking.

- **Share the managed AI allowance with the reader.** Add a service-authenticated reader metering route. Reader and chat attempts reserve against the same per-user allowance, and settlement records server-priced token usage once in the period that admitted the call.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #409](https://github.com/openbudgetfun/openbudget/pull/409)

#### Keep full-size receipt photos as compact, readable scans

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #418](https://github.com/openbudgetfun/openbudget/pull/418)

Phone cameras routinely produce 5 to 8 MB JPEGs, which the old 4 MiB receipt cap rejected and the server kept whole. The receipt API now accepts up to 12 MiB. When a new photo is kept in the personal inbox or attached to a book entry, the server normalises it with libvips: EXIF orientation is baked into the pixels, the long edge is capped at 2400 px, and the image becomes one WebP at quality 80. The compact WebP is written to its own private object and the row records that object in a new nullable `storagePath`; the staged upload is removed only after the row commits. A rollback or a stop before that commit leaves the staged upload exactly as it arrived and retriable, and a retry reuses the same compact path instead of accumulating copies.

Small photos, images already within the durable bounds, and PDFs keep their exact uploaded bytes. Existing receipts are untouched: the migration adds `storagePath`, `optimized` (default false) and `originalSizeBytes`, and `InboxReceipt` and `ReceiptSummary` expose the size metadata so the app can say "optimized scan" and show the before/after size without pretending an old original changed. The server also shrinks the image it hands to Tesseract, so reading a 12 MP frame no longer feeds the original to OCR; a durable WebP is decoded to a transient PNG because Tesseract builds vary in native WebP support. The reader's decoded-file limit rises to 12 MiB and still normalises model input to 1600 px.

`vips` is now part of the devenv shell and the server image. WebP quality 80 at 2400 px was chosen after a CORD-based benchmark through the production extractor: it matched JPEG quality 82 on every total, date and QR field and halved the bytes. JPEG remains an explicit format option for comparison.

#### Keep receipts and documents, attach them, and suggest their transactions

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #529](https://github.com/openbudgetfun/openbudget/pull/529)

Any budget can upload a receipt or document, keep it in Documents, rename it, delete it, and attach it to transactions and accounts. A budget with books can save a reviewed receipt as a draft journal, or attach it to an existing journal. Each upload is checked against the size and file type it was started with before anything keeps it. A large photo is kept as a smaller JPEG, and the change is recorded.

A PDF's printed text is read on the server. Nothing leaves the server. The reading fills the supplier, date, currency and amounts only when the receipt prints them clearly. It also suggests at most three transactions with the same amount, a similar name or a close date. Photos and scanned pages are not read yet. For those, you enter the details yourself.

#### Read receipt photos and scanned pages on the server

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #533](https://github.com/openbudgetfun/openbudget/pull/533)

When the server has `pdftoppm` and `tesseract` installed, it reads receipt photos and scanned PDF pages itself, the same way the earlier server did. Nothing is sent to another service. The server image now includes both tools. Without them, photos and scanned pages still ask you to enter the details yourself, and the server logs once at startup that this reading is off. A PDF page that already has printed text is still read without either tool.

Deleting a transaction now also removes its document attachments. The documents stay in Documents.

The API client can now list the documents attached to a transaction or an account. A refused upload now reports its status, such as an expired upload link or a file that was already uploaded, instead of a network failure.

- **Restore native reports and daily exchange rates.** Spending, monthly summaries and age of money use base-currency transaction lines. Net worth and wallet breakdowns show which currencies could not be converted and flag stale quotes. Daily rates can be refreshed from CurrencyAPI, with historical lookups for missing days.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #509](https://github.com/openbudgetfun/openbudget/pull/509)

#### Scan pages into one PDF, keep it in any budget, and attach it to transactions and accounts

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #429](https://github.com/openbudgetfun/openbudget/pull/429)

The receipt inbox becomes Documents and is open to every budget, business ones included. `receipt_attachment` gains `title`, `pageCount`, `read` and `readDate`; `inbox_receipt` gains `title`, `pageCount` and `linkCount`. A new `document_link` table attaches one document to many transactions or accounts (deleting either side removes the link), and the new `document` endpoint renames, deletes, links, unlinks, lists and suggests. `suggest` reads the document once with the existing receipt reader and ranks this budget's standard transactions by exact amount and currency, supplier name and date, returning at most three. `receipt.keepInInbox` takes an optional `title` and `pageCount` (1 to 40, PDFs only). One migration: `scanned-documents`.

The Rust app writes the PDF on the device with the new `openbudget-scan` crate (JPEG pages embedded as-is, `/Rotate` from EXIF and user turns, 40 pages, 12 MB, 7 MB on native hosts for the bridge). The Kit reader worker reads an image-only PDF as up to four page images, so a scanned letter or receipt reads like a photo. The Serverpod client gains `document` calls.

#### Send notice and invoice reminders again, on one job runner

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #528](https://github.com/openbudgetfun/openbudget/pull/528)

The native server now runs its timed work through one runner: each job has a name, an interval, a jittered first run, a time limit, and a failure that is logged by name without personal data and never stops the others. On PostgreSQL a run holds an advisory lock named after the job, so two instances never run the same job at once.

Notice deadline reminders (parking, fines, fees) are emailed to the budget owner's confirmed address again: 7, 3 and 1 days before a deadline and on the day, from 08:00 in the budget's time zone, at most once a day per notice, never once the notice is paid, cancelled, deleted or its reminders are off. Invoice reminders go to customers three days before the due date, on the day and one, two and four weeks late, once per step, never for a draft, paid or void invoice or one without a customer address. Without a mail service that really delivers, nothing is sent and nothing is marked as sent. A repeated send after a crash carries the same webhook id, so a Standard Webhooks receiver delivers it once.

Expired metering reservations are pruned 30 days after they expire, as before. The wallet refresh, Solana collection and Plaid revoke retry now run on the same runner.

#### Make the Seeker dev runner safe to start and stop

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #266](https://github.com/openbudgetfun/openbudget/pull/266)

`devenv shell dev:seeker` now discovers the attached Android device (or uses `SEEKER_DEVICE_ID` when several are ready), starts the local stack, and probes the API port from the phone before choosing Tailscale, LAN, or USB forwarding. The runner lives in `openbudget_scripts`, so its address selection, device selection, endpoint fallback, stale-state cleanup, PID ownership checks, and early launch failures are unit tested.

- An explicit `OPENBUDGET_API_URL` is preserved and must be reachable from the device.
- Stale PID files, stale FIFOs, and stale flags are cleared before a new launch, and a failed Flutter launch prints the tail of its log before cleaning up.
- `dev:seeker` serializes concurrent start, stop, and restart per checkout, while status and reload stay available.
- `dev:seeker:stop` stops only the Flutter runner and FIFO holder this checkout can verify, removes only the `adb reverse` mappings it created on the recorded device, reuses preexisting mappings instead of overwriting them, and leaves shared Postgres, Redis, and Serverpod processes alone.
- Hot reload and hot restart write through a timeout-guarded control pipe, so a FIFO with no reader reports an error instead of hanging.

- **`listBankTransactions` says which bank lines already have a book entry.** `TransactionView.bookedJournalId` (not persisted) carries the id of the posted or draft journal made from each imported bank line, filled only by the Books bank list. A reversed journal no longer counts.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #460](https://github.com/openbudgetfun/openbudget/pull/460)
- **Books bank list suggests a hand-booked entry that is probably each unbooked line.** `BankJournalService.list` fills the new non-persisted `TransactionView.suggestedJournalId` and `suggestedJournalReference` fields. It matches a posted, unlinked, unreversed entry that moves the bank's book account by the line's exact base amount within 7 days, preferring the nearest date. Each entry is suggested for one line at most. Nothing is linked or changed.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #462](https://github.com/openbudgetfun/openbudget/pull/462)
- **`listJournals` returns each journal's debit and credit account names.** `Journal` gains `debitAccountNames` and `creditAccountNames` (not stored), filled by `listJournals` in one extra query per page, so the entry list can show the accounts an entry uses.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #450](https://github.com/openbudgetfun/openbudget/pull/450)
- **Entry list pages say which entries want a receipt.** `listJournals` fills the new non-persisted `Journal.receiptExpected`. It is true when a debit line uses an expense account, or an asset account with no system role that no budget account links to (equipment rather than the bank). Income, transfers between bank accounts and loan repayments are false.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #465](https://github.com/openbudgetfun/openbudget/pull/465)

#### Reprint the identity and design system as a vivid Skribble zine

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #261](https://github.com/openbudgetfun/openbudget/pull/261)

The brand and the shared design system move from warm paper and indigo to a two-colour print look: a cream page, white sheets, one deep violet ink and saturated spot inks (hot pink, teal, sunflower, cobalt, tangerine, lilac) printed slightly off-register. Every text pairing is checked against WCAG 2.2 AA in `ob_palette_test.dart`.

- `brand/` has a new mark (an open hot-pink envelope with a gold coin and a teal overprint) in paper, night (chalk halo), one-colour and small versions, plus lockups lettered in Skribble Black. `render_brand` regenerated every platform icon and splash screen on the cream tile, which is a native change.
- `openbudget_ui` rewrites `ObSwatch`, `ObPalette` (adds `onHighlighter`, `overprint`, `printShadow` and six `spots`) and `OpenBudgetTheme`: Skribble display and Skribble Linear Playful text faces, firm inked rough outlines, sticker buttons that press into a hard print shadow (`ObStickerBorder`), highlighter-swipe navigation indicators (`ObMarkerBorder`), and the expressive Skribble roughness.
- New flourishes, all silent to screen readers and still under reduced motion: `ObScribbleUnderline`, `ObPostmark`, `ObSeal`, `ObCurrencyStamp`, `ObInkBurst`, `ObSpotDoodle`, and `ObInkPageTransitionsBuilder` (an ink wipe on Android, web and desktop; the native slide with an inked edge on iOS and macOS). `useObFlourish` and `obMotionAllowed` gate them on `MediaQuery.disableAnimations`.
- Reworked components: `ObCard` (`raised` stickers), `ObAmount`, new `ObHeroAmount`, `ObHighlighter`, `ObSectionHeader`, `ObStatePanel`, `ObLoadingPanel`, `ObToneChip`, `ObEnvelopeGauge` (wax seal and ink burst when full, torn flap when overspent), new `ObListRow` and `ObIconBadge`, and `ObMark` on the new paths.
- New `ObFieldIcon`: a Skribble icon that centres itself in a text field's 48pt icon slot. A bare `SkribbleIcon` stretches to fill that slot but draws in its top-left corner, on the field's outline; `ObTextField` now centres any icon it is given.
- `openbudget_site` keeps its envelope desk and doodles, takes the same palette tokens, and adds orchestrated entrances, sticker buttons, spot-ink envelopes, seal bursts and an "All assigned" postmark, doodles that draw in, scroll-linked moments, and a hand-drawn GitHub mark beside every GitHub link. All motion respects `prefers-reduced-motion`.

#### Serve public privacy, support and account-deletion pages from the app server

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #505](https://github.com/openbudgetfun/openbudget/pull/505)

The root server now answers unauthenticated GET requests for `/privacy`, `/support`, `/delete-account` and the `/account-deletion` alias, with or without a trailing slash. The pages are server-rendered HTML with no JavaScript, use the print-run brand styling in light and dark mode, and carry a per-response nonce CSP and security headers.

Copy names OpenBudgetFun as the app and KickJump Limited as its operator, and follows what the backend actually supports: account deletion is requested by email to `support@kickjump.co` from the account address, requires review and identity verification, and email alone deletes nothing. The pages describe the data a request can cover and the shared-budget and retention questions to discuss, without promising timelines, automatic revocation or backup behaviour. Existing app, auth and backend routes are unchanged.

#### Caveats and named figures as data

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #293](https://github.com/openbudgetfun/openbudget/pull/293)

Every `TaxRuleSet` now carries `TaxRuleCaveat` rows (id, grade P/S/I, plain-language text, the sections or rule keys it touches, `recheckBy`) and a `figures` map of `TaxFigure` (id, value with unit, source, grade, `verifiedOn`) — the headline numbers knowledge cards will quote (personal allowance, basic-rate band, VAT registration threshold, standard deduction, Grundfreibetrag, rent relief cap and more). The "Unverified and changing" lists of the uk-personal-tax, uk-company-tax, uk-vat-payroll, us-federal-tax, nigeria-tax and germany-tax skills are ported onto the GB, US, NG and DE packs; no figure value changed, each is only named and given its source and grade. Reports carry only the caveats they touched (`TaxReport.caveats`, plus `TaxReportLine.figureId` on lines presenting a named figure), which flow through `TaxReportView` as `TaxRuleCaveatView` and `TaxFigureView`. `dart run openbudget_core:tax_freshness` now reports overdue caveats alongside countries through the existing re-check seam. No migration: the new fields are view-only.

- **Build the signed tax summary export download.** `tax.createExportLink(entityId, startYear)` returns an absolute URL to a new Relic route, `GET /tax/export/<token>.zip`, which serves the tax-ready summary as a ZIP of `summary.csv`, `lines.csv` and `README.txt`. The link is an HMAC-SHA256 token over the owner's user id, the entity id, the year and an expiry — ten minutes, no table, and no name, email or entity name in the URL — with the signing key derived from the existing Serverpod service secret (`openbudget.tax-export.v1` context) and signatures compared in constant time. The download re-verifies the signature, expiry and the entity's stored owner, then rebuilds the summary through `TaxSummaryService` (now via `buildForExport`, which keeps the per-line provenance and accepts a `SystemEntityOwner` for the web session). Amounts are decimal strings at the currency's exponent, and every refusal answers a bare 404 with the reason only in the server log. `TaxSummaryService.defaultStartYear` resolves a link without a year through the same period rule as `getSummary`, and the shared tax-line query gained the payee and envelope names for the lines.csv columns. The `archive` package is a new direct dependency of `openbudget_server`.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #294](https://github.com/openbudgetfun/openbudget/pull/294)

#### Add the filing calendar (C5)

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #307](https://github.com/openbudgetfun/openbudget/pull/307)

`TaxRulePack.deadlines(period, profile)` derives the filing and payment dates a tax year creates, as `TaxDeadline` values with a stable rule id, a neutral title, the period covered, a source and citation, an evidence grade, a profile-dependence flag and, when a weekend or holiday moved it, the date before. GB, US, NG and DE take their dates from the four country skills: the US pack moves a date to the next business day under § 7503 (federal holidays plus DC Emancipation Day), the DE pack reuses its § 149 and § 108 AO logic, and the GB and NG packs move nothing. Dates the profile or the books do not hold stay out, and the contract test lists each one with its reason.

`tax.listDeadlines(entityId)` returns the entity's deadlines from today to a year ahead, with days left. It enforces ownership, gives an empty list for a country without a pack and uses the entity's own facts and the pack's defaults when no profile is saved. The tax overview shows the next dates in an Upcoming list (`TaxUpcomingSection`, behind `taxDeadlinesProvider`). The generated protocol and client carry the new `TaxDeadlineView`. The US and NG manifests now report the filing calendar as partial.

- **Tax freshness tool and weekly re-check workflow.** `dart run openbudget_core:tax_freshness` lists every country whose tax reference data has reached its `recheckBy` date, with the verified-on date and the overdue day count (`--as-of YYYY-MM-DD` overrides the day; `--json` feeds automation; the exit code is 0 either way — overdue data is a work queue, not a build failure). A new scheduled workflow (`tax-freshness.yml`) runs the tool weekly, opens or updates one labelled GitHub issue per overdue country, and closes issues whose country is no longer overdue. It never runs on pull requests and is never a required check. Task C2 extends the report to rule-set caveats.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #287](https://github.com/openbudgetfun/openbudget/pull/287)
- **Show a preview banner on the tax overview.** While a country pack is `preview`, the tax overview leads with a notice that the figures have not yet been checked by a tax professional. A `reviewed` pack hides it. The copy is localised.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #277](https://github.com/openbudgetfun/openbudget/pull/277)
- **Carry the tax rule version and coverage in the client protocol.** `TaxReportView` gains `rulesVersion`, `maturity` and `coverage`, matching the server view, so the app can show a pack's review state without recomputing it.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #277](https://github.com/openbudgetfun/openbudget/pull/277)

#### Add the tax pack manifest and rule-set contract

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #277](https://github.com/openbudgetfun/openbudget/pull/277)

`TaxRulePack` now declares a `TaxPackManifest` (maturity plus a coverage value for every `TaxSection`) and a per-year `TaxRuleSet` carrying the revision, sources and `verifiedOn` date. `TaxRuleSet.versionFor` produces the `gb-2026-r1` style version recorded on reports. The GB, US, NG and DE packs each ship a manifest, all `preview`, and reports carry `rulesVersion`, `maturity` and `coverage`.

The new `tax_pack_contract_test.dart` iterates every `TaxJurisdiction` and checks the manifest sections, the rule-set metadata, unique versions and the report fields for every supported year and entity kind.

- **Record the tax rule version on reports and tax proposals.** `TaxReportView` carries `rulesVersion`, `maturity` and the per-section `coverage` the pack declares. Tax proposals created through the assistant's registry store the `rulesVersion` of the entity's current tax year in `AgentProposal.rulesVersion`, so an applied change can be traced to the figures it was made under.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #277](https://github.com/openbudgetfun/openbudget/pull/277)

#### Build tax-ready summaries for every country

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #291](https://github.com/openbudgetfun/openbudget/pull/291)

`tax.getSummary(entityId, startYear)` now returns a `TaxSummaryView` for any entity and year, from `TaxSummaryService.build` (docs/tax-jurisdictions.md, section 8.7). A pack country uses its pack's tax year and reports totals under the pack's own category codes; any other country uses the universal tax year, and a company uses its own financial year. The view carries a header (period, base currency, rules version or verified-on date, disclaimer key), income, expense, relief and tax-paid totals by category after business-use share, VAT/GST collected and paid by rate and by quarter from the lines' sales-tax fields, wallet disposals with their stored FIFO estimates, method and caveats, FX notes with the exact rate facts each converted line used, and the count of uncategorised lines. No table or migration is added. Wallet figures keep their stored P&L currency and are never converted.

- **Prepare tax records from Plan and the register.** Tag categories and transaction lines, review estimates for the UK, US, Germany and Nigeria, and see the dates, sources and assumptions behind them. Budgets elsewhere can review recorded income, expenses, sales tax and digital assets. People with books access can download a short-lived evidence ZIP.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #530](https://github.com/openbudgetfun/openbudget/pull/530)
- **Universal tax categories (task U6).** The country-neutral tax category catalogue of `docs/tax-jurisdictions.md` section 8.6 now lives in `openbudget_core/lib/src/tax/universal/`: 44 codes prefixed `universal.` across income (gains and digital-asset disposals split into proceeds and cost), 17 business expenses, 7 reliefs, 4 tax-paid kinds and 4 out-of-scope kinds, each with an ARB label key. `TaxRulePack` grows `mapUniversalCategory`, implemented for GB, US, NG and DE with per-kind tables that map each universal code onto the pack's own code or leave it deliberately unmapped (kinds must match, so a relief never lands on an expense line — the contract test enforces this). The server accepts universal codes on every entity regardless of country, `tax.listCategories` for an entity whose country has no rule pack returns the universal catalogue without requiring a tax profile, and `tax.getReport` maps universal codes through the pack before computing: unmapped universal entries count as uncategorised and the report carries a caveat naming the count. Includes a Kenyan end-to-end server test (create, tag lines and envelopes, list categories) and a GB sole-trader test proving `universal.expense.software` lands on SA103F box 23. App-localisation labels are generated; the in-app universal panel is task U11 and the full country picker U10, so no screen changes yet.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #285](https://github.com/openbudgetfun/openbudget/pull/285)

#### Universal tax panel and summary export (U11)

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #301](https://github.com/openbudgetfun/openbudget/pull/301)

`TaxOverviewScreen` now shows `UniversalTaxPanel` for any entity whose country has no tax rule pack, replacing the "no tax rules" dead end. The panel reads the tax year and indirect-tax rates straight from `Countries.byCode` (rates formatted from the integer `ratePerMillion`, graded by their source, with the secondary-source badge), links to the authority, and shows the `tax.getSummary` totals. `TaxExportCard` calls `tax.createExportLink` through the new `TaxExport` notifier and opens the signed URL with `url_launcher` behind the `TaxUrlLauncher` seam, on pack and non-pack entities alike. `TaxRepository` gains `getSummary` and `createExportLink`; the year switcher, caveat card and disclaimer bar move to shared widgets. No server, migration or native changes.

#### Add a crypto wallet (W6.2)

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #309](https://github.com/openbudgetfun/openbudget/pull/309)

The add-account screen's Solana-only "Connect wallet" step becomes
`AddWalletStep` (`features/accounts/widgets/add_wallet_step.dart`): one paste
field that runs the core `WalletAddressParser` as the person types and shows
the detected chain as an `ObChainStamp`. An EVM address is looked ahead at
through `wallet.preview` and offered as a picker of chain stamps, with the
networks that hold priced assets pre-selected; the home network (Ethereum) is
always read, because the server requires it. A `zpub`, `ypub` or `xpub` connects
as a Bitcoin HD wallet. A private key, `0x` plus 64 hex digits or recovery phrase
(including three or more words in a row) empties the field on the device, shows
the refusal in an `ObStatePanel.problem`, and sends nothing. The refused text is
never put in a provider state.

`AddWalletFlow` (Riverpod, `features/accounts/providers/add_wallet_provider.dart`)
holds the preview, the picked networks and the connect, with Freezed states in
`models/add_wallet_state.dart`. While the server reads the new wallet the screen
shows "Reading Ethereum, Base and Arbitrum One…"; a wallet whose every network
failed gets a retry through `wallet.sync`. The app passes a localised
`accountName` ("Ethereum wallet (0x5a…eAed)", "Bitcoin wallet, zpub"), and
success stamps an `ObPostmark`. `WalletActions.connect` now takes
`scanNetworks` and refreshes the account list, and `supportedWalletNetworks`
reads `wallet.supportedNetworks` so an unavailable chain is said so up front.
The unused Solana-only wallet strings are removed.

#### Parse wallet addresses across every launch chain

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #274](https://github.com/openbudgetfun/openbudget/pull/274)

`openbudget_core` gains `WalletAddressParser.parse`, a pure-Dart parser that never throws and never touches the network. It covers Solana, Bitcoin (including `xpub`, `ypub` and `zpub` recognition from SLIP-132 version bytes only), EVM with EIP-55 checksums, Tron in Base58Check and 42-digit hex forms, and XRP Ledger classic and X-address forms.

The result is a Freezed sealed type: a match with one or more candidates, a refusal with a user-facing reason, or an invalid hint such as a checksum failure. A candidate carries the shared `ChainFamily` and the `WalletNetwork` values it can be read on, derived from `WalletNetworkRules`, so the parser adds no chain type of its own. Inputs are refused before anything leaves the device: recovery phrases, WIF and extended private keys, raw 64-byte keys, `0x` plus 64 hex digits, testnet Bitcoin, TON and X-address forms, multisig `Ypub` and `Zpub`, and X-addresses carrying a destination tag. `crypto` and `pointycastle` join the core dependencies.

- **Add an Esplora Bitcoin provider for single addresses.** `EsploraClient` reads single Bitcoin addresses from mempool.space with Blockstream as fallback, throttling to five requests a second per host, honouring `Retry-After` on 429 and failing over between hosts. `BitcoinWalletProvider` maps confirmed plus mempool balance (`chain_stats` and `mempool_stats`, funded minus spent txo sums) to one satoshi quantity with eight decimals, and is registered for the Bitcoin family without a secret. Extended keys (`xpub`/`zpub`) are reported as not yet supported.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #295](https://github.com/openbudgetfun/openbudget/pull/295)

#### Wallet holdings grouped by chain (W6.3)

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #305](https://github.com/openbudgetfun/openbudget/pull/305)

`WalletHoldingsSection` replaces the private `_WalletHoldingsSection` and
`_HoldingRow` in `account_detail_screen.dart`. It is a `HookConsumerWidget`
under `features/accounts/widgets/`, fed by `buildWalletHoldingsView` (Freezed
`WalletHoldingsView`, `WalletNetworkSection`, `WalletAssetGroup` and
`HiddenHolding` in `features/accounts/models/`). It draws one section per
network with an `ObChainStamp`, the counted subtotal and "Read 2 hours ago"
from `wallet.listNetworkStates`, groups staked and unclaimed positions under
their asset with `ObToneChip`s, marks `cached` prices, shows a failed network's
note and `lastError`, and folds `suspected`, `hiddenByUser` and `unpriced`
holdings into a collapsed Hidden group.

`walletNetworkStatesProvider` and `WalletActions.setHoldingVerdicts` (which
calls `wallet.setHoldingVerdict` per holding and refreshes the holdings) are
new. `WalletActions` is now `keepAlive`: as an auto-disposed notifier it was
already unmounted when its post-await `ref.invalidate` calls ran, so neither
`sync` nor the new verdict calls refreshed anything.

A holding counts only when `priceQuality` is not `unpriced`, it has a
`valueMinor`, and its verdict is `clean` or `allowedByUser`, the same rule the
server's valuation uses.

- **Sync wallets per network and add the preview and network endpoints.** A wallet sync now commits per network: holdings are replaced only for the networks the provider read, a failed network keeps its stored quantities and is re-priced from cache, and `wallet_network_state` records when each network was last read and why the last read failed — in plain words, with no URL, key or address. The sync is `synced` when at least one network read and `failed` (last facts kept) when none did, and `WalletSyncResult` reports `readNetworks` and `failedNetworks`. `connect` validates addresses through the shared core parser (refusing private keys, recovery phrases and testnet forms before anything is stored) and takes `scanNetworks` for EVM wallets. New endpoint methods: `wallet.preview` (rate limited to 20 reads an hour per user), `wallet.supportedNetworks`, `wallet.setScanNetworks` and `wallet.listNetworkStates`.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #292](https://github.com/openbudgetfun/openbudget/pull/292)

#### Take the wallet schema multichain

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #279](https://github.com/openbudgetfun/openbudget/pull/279)

Wallets, holdings and on-chain transactions now carry their `WalletNetwork`, holdings carry a `position` (available, staked, unclaimed rewards) and a `spamVerdict`, and the new `wallet_network_state` table keeps per-network read state and history cursors for the multi-network sync. EVM wallets get `scanNetworks`, and HD wallets get a sealed descriptor slot. Existing Solana wallets, holdings and transactions are backfilled with their wallet's network by the migration — no data is dropped — and `PriceSource` adds `coingecko` and `defillama` for the next price work.

#### Share the `WalletNetwork` model with the chain catalogue

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #275](https://github.com/openbudgetfun/openbudget/pull/275)

Moves `WalletNetwork` from the server to `openbudget_core` with every launch value from `docs/multichain-wallets.md` section 7.1 (Bitcoin, seven EVM networks, Tron, the XRP Ledger, Hyperliquid, Dogecoin, Litecoin, Cardano, TON, Sui and Aptos beside Solana), so the server, the client and the app share one definition. Values are stored by name, so no database migration is needed; existing Solana rows and serialisation are unchanged.

Core gains `ChainFamily` (one integration per family, Hyperliquid kept its own family per the plan's validation table), the `WalletNetworkRules` extension (family, testnet flag, native symbol and decimals, display name, EVM chain id, catalogue entry) and a `ChainCatalog` of canonical assets per network — the native coin plus USDT, USDC, DAI, WETH and WBTC where a citable canonical deployment exists. Every token contract is cited from its issuer's or chain's own documentation; price ids are deliberately left for W2.1. `wallet.connect` now rejects networks that have no reader yet instead of silently accepting any future value.

- **CoinGecko and DefiLlama price service (W2.1).** Adds CoinGecko `/simple/price` and `/simple/token_price/{platform}` clients (chunked at 515, pro host with `x-cg-pro-api-key` when `coingeckoProApiKey` is set, otherwise demo host with `x-cg-demo-api-key`) and a DefiLlama `prices/current` client (no key). `PriceService` resolves `(network, assetId)` pairs through the `asset_price` cache (15-minute expiry), then CoinGecko, then DefiLlama, writing the cache. CoinGecko native and platform ids are pinned into the core chain catalogue (marked unverified until the manual `--check` tool confirms them). `PriceSource` already carries `coingecko` and `defillama`. Both CoinGecko keys are documented in `passwords.example.yaml` with environment fallbacks.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #299](https://github.com/openbudgetfun/openbudget/pull/299)
- **Resolve wallet providers through a per-family registry.** `WalletProvider` now takes one `WalletReadRequest` — the wallet's home network, the networks to read, the address and, for HD wallets later, the sealed descriptor — and returns per-network results: holdings carry their `network` and `position`, and the snapshot reports which networks it read, which failed with a plain-words reason, and which history cursors it reached. A new `WalletProviderRegistry` maps each `ChainFamily` to its provider factory and reports a family as unsupported while its secret is missing, following the password-plus-environment fallback pattern. Solana's provider is the first registration and behaves exactly as before, and a regression test pins that no provider call happens inside the sync's database transaction.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #289](https://github.com/openbudgetfun/openbudget/pull/289)
- **Add the hourly wallet refresh future call.** `WalletRefreshFutureCall` registers as `wallet-refresh-hourly` beside `fx-refresh-hourly`. Each run reads due wallets by plan (free every 24 hours, Plus every 6 hours, oldest due first, capped per run) and revalues every other wallet from cached prices with no provider call. Manual syncs are throttled to one per 5 minutes per wallet using the wallet row's timestamp, consistent across server instances, and the preview rate limiter keeps its clock seam.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #314](https://github.com/openbudgetfun/openbudget/pull/314)

#### Wallet settings on account detail

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #310](https://github.com/openbudgetfun/openbudget/pull/310)

A wallet account gets a "Wallet settings" sheet (`WalletSettingsSheet`) that renames the account, edits the networks an EVM wallet reads, and disconnects it. The chain editor reuses the add-wallet picker's `ObChainStampToggle` stamps (inked when read, outline when not) with each chain's value from the holdings; dropping a chain that holds value asks in the page what leaves net worth before it calls `wallet.setScanNetworks`. "Look for assets on other chains" runs `wallet.preview` again through `WalletLookAhead`, picks the chains it finds, and says so when nothing new turns up.

Account detail now shows the settings button and the holdings for wallet accounts that track by value, which is every account the server creates for a wallet; before, only the transaction branch drew them. `AccountActions` is kept alive so its invalidations land, and renaming refreshes `accountDetailProvider`. The add-wallet refusal card uses a lock for secrets, and `addAccountSuccessAddAnother` reads "Add another".

#### Reading a wallet again when its networks change

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #310](https://github.com/openbudgetfun/openbudget/pull/310)

`wallet.setScanNetworks` now reads the wallet at once when the set of networks changed: an added network shows its holdings, a removed one loses its holdings, and the account valuation follows, before the call answers. A read that fails on every network is recorded per network and does not undo the change. The commit also deletes the `wallet_network_state` row of a network that left the scan set, so it no longer shows as a stale section. No migration. The generated client carries the updated documentation.

#### Wallet spam classifier, verdicts and valuation rules (W2.2)

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #302](https://github.com/openbudgetfun/openbudget/pull/302)

`WalletSpamClassifier` runs on every wallet read for every chain family and
marks bait-named, impersonating and unlisted outlier tokens `suspected`. User
verdicts (`hiddenByUser`, `allowedByUser`) survive every sync; only the
classifier moves a holding between `clean` and `suspected`. A wallet's
valuation sums priced holdings whose verdict is `clean` or `allowedByUser`,
and cached prices older than seven days leave the holding `unpriced` and
uncounted. `wallet.setHoldingVerdict` lets a user hide, allow or clear an
override, handing control back to the classifier.

The client protocol gains `SpamVerdict` on wallet holdings; core gains nothing
new beyond the shared enum already present.

- **XRP Ledger provider.**
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #300](https://github.com/openbudgetfun/openbudget/pull/300)

### Fixes

#### Paid plans charge each period once and trust only what they can prove

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #526](https://github.com/openbudgetfun/openbudget/pull/526)

- **USDC on Solana.** Each subscription period has one stored payment. The signed transfer is saved before it is sent, so an unclear result is answered by checking that signature, never by sending again. A lease keeps two collectors off the same period, and a plan's status changes only for the period it names.
  - A wallet's subscription belongs to the first account that paid with it.
  - The text to sign names the account, wallet, app origin, plan, mint, amount, recipient and expiry. Challenges are refused once they expire and are deleted hourly.
  - Node replies are checked for shape, account type and the echoed signature.
  - A first payment that failed for certain can be tried again at once.
- **Stripe.** The plan comes from the subscription's price (`STRIPE_PRICE_ID`, `STRIPE_PRIVATE_PRICE_ID`). Checkout binds the account to its customer before payment, and a completed checkout never replaces that customer.
- **RevenueCat.** Only products listed in `REVENUECAT_PRODUCT_PLANS` grant a plan. Sandbox purchases are refused unless `REVENUECAT_ALLOW_SANDBOX` is set.
- **Webhooks.** Each provider event id is stored once, and an event older than the last one applied is ignored.
- **Settings.** Checkout and the billing portal accept return URLs only on the app's own origin. They need `STRIPE_WEBHOOK_SECRET`. Provider URLs must use HTTPS unless they point at the local machine. A rail with only some of its settings stays off.
- **Provider replies.** Stripe and Solana node replies are read only up to 8 MiB.
- **Errors.** Database errors are answered with a general message and logged on the server.

#### Open the monthly plan after creating a budget

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #514](https://github.com/openbudgetfun/openbudget/pull/514)

Household setup can create starter categories inside the selected group.
The monthly plan now returns the totals and goal progress the app expects,
including when you open a budget before adding any categories.

#### Bulgaria defaults to the euro

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #290](https://github.com/openbudgetfun/openbudget/pull/290)

New Bulgarian entities silently fell back to US dollars: `BG.json` still listed the lev (BGN) from the CLDR release-46 currency map, but `CurrencyCode` is generated from the ISO 4217 List One published by SIX on 2026-09-17, which no longer carries BGN, so the code could not parse and entity creation picked USD instead. Bulgaria replaced the lev with the euro on 1 January 2026 at the fixed rate BGN 1.95583 = EUR 1 (European Central Bank); the country file now lists EUR, with the source and a caveat recorded, and historical BGN amounts stay out of scope for the `currencies` field.

A regression test in `openbudget_core/test/countries/` now fails CI when any servable country's first currency is not a `CurrencyCode`, so the next stale code cannot ship.

#### Store country tax rates exactly and reject duplicate sources

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #283](https://github.com/openbudgetfun/openbudget/pull/283)

The country dataset's `IndirectTaxRate` now stores `ratePerMillion` (an exact integer in millionths of the taxed amount: 1% is `10 000`) instead of `basisPoints`, whose whole-hundredths-of-a-percent grid silently rounded fractional rates. Québec's 9.975% QST, Minnesota's 6.875%, Missouri's 4.225%, New Jersey's 6.625% and New Mexico's 5.125%/4.875% are exact again, and the caveats that apologised for the rounding are gone.

44 country files listed the same source more than once (112 duplicate entries, all identical in grade and retrieval date); each now keeps one entry, with the rate rows' `source` indices remapped. `CountryInfo.fromJson` rejects a repeated caveat or a repeated source and rejects unknown tax-year calendars, naming the country in each error — so the generator, CI's `--check` and the tests all fail loudly on the next duplicate.

`individualTaxYear.calendar` is now the `TaxYearCalendar` enum instead of a free string. Its JSON names are CLDR calendar identifiers (`gregorian`, `persian`, `ethiopic`, `islamic`, `islamic-umalqura`, …) plus `bikram-sambat` for Nepal, whose calendar has no CLDR identifier; `docs/tax-jurisdictions.md` section 8 documents the field and the schema.

#### Fix the German tax rule pack

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #246](https://github.com/openbudgetfun/openbudget/pull/246)

- Filing deadlines roll forward to the next working day under § 108 Abs. 3 AO (VZ 2025 advised: 1 Mar 2027; VZ 2026 self-filers: 2 Aug 2027) and the Art. 97 § 36 Abs. 3 EGAO transition deadlines are honoured.
- Kirchensteuer takes the Bundesland from the tax profile (8 % in Bayern and Baden-Württemberg, 9 % elsewhere); profiles saved with only the old flag keep the 9 % assumption.
- Joint assessment gives each employed spouse their own Arbeitnehmer-Pauschbetrag and their own Anlage N, doubles the Basisrente Höchstbetrag, and subtracts statutory pension contributions from the Basisrente headroom.
- Children add Kinderfreibeträge with the Kindergeld Günstigerprüfung, and Solidaritätszuschlag and Kirchensteuer are computed on the tax recalculated with Kinderfreibeträge (§ 3 Abs. 2 SolzG, § 51a Abs. 1 EStG).
- Sole traders declare Freiberufler (Anlage S, no Gewerbesteuer, no § 35 credit) or Gewerbetreibender (Anlage G, Gewerbesteuer with the § 35 credit) in the profile.
- The Kleinunternehmer test now checks prior-year turnover of at most €25,000 and current-year turnover of at most €100,000 (§ 19 UStG from 2025), instead of the current year against €25,000.
- Homeoffice claims are capped at €6 per day and €1,260 per year in whole days, a separate Arbeitszimmer category exists, and the two claims exclude each other because they may not overlap in time.
- Company report lines reference Anlage GK and Anlage ZVE instead of KSt 1, the Homeoffice line cites Anlage N Z58/Z59 (Kz 335/336) versus Arbeitszimmer Z57 (Kz 325), and German categories carry their ELSTER Kennzahlen keyed by (form, year, section, Kz).
- The Entfernungspauschale is an Anlage N profile input computed from the year's schedule (2025 tiered 0.30 to km 20 then 0.38, 2026 flat 0.38 from km 1, capped at €4,500).

All tax arithmetic stays in integer cents; every new figure is versioned per year with a source comment.

#### Fix the UK tax rule pack

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #245](https://github.com/openbudgetfun/openbudget/pull/245)

Corrects the defects found while auditing the GB pack against the domain skills, with each fix backed by the skills' test vectors.

##### Personal tax

- The personal allowance taper now uses adjusted net income: gross relief-at-source pension contributions and gross Gift Aid donations recorded on the books reduce the taper base instead of only total income.
- Student loan repayments round down to whole pounds (SA110 boxes 3 and 3.1), the repayment base follows the SA110 working sheet (savings and dividends count only above £2,000, gross pension contributions reduce it), and a profile can now hold an undergraduate plan and a postgraduate loan at the same time. Profiles that stored the postgraduate loan in `studentLoanPlan` still parse.
- Payments on account are now the statutory rule: two instalments of 50% of the year's Income Tax plus Class 4, net of tax collected at source, excluding Capital Gains Tax, student loans and the High Income Child Benefit Charge, skipped under £1,000 or when more than 80% was collected at source. The thresholds and instalment share are rule data, and the instalments fall due with the return (31 January and 31 July two years after the year starts), not on half the balance.
- SA103F references where the trading allowance applies: the allowance deducts at box 73 and the taxable profit is box 76, the figure that flows to the SA100 (was box 16.1 and box 64).

##### VAT

- Business-use apportionment applies to input tax only. Output VAT is owed on the whole sale, so sales entries with a private-use percentage no longer reduce the VAT charged.

##### Company tax

- Corporation Tax runs on the company's accounting period, not the 6 April tax year. `GbTaxProfile` gains an accounting-period end date (default 31 March), and profits are apportioned by day across the 1 April financial years the period straddles, each part charged with its own year's rates. The FY2027 hold at 19%/25% is stated instead of the stale assumption text.
- The profile also carries an associated-companies count, and each one divides the £50,000/£250,000 limits; short periods pro-rate the limits by days (CTM03930/CTM03935).
- Capital allowances: the Annual Investment Allowance is capped at £1,000,000 and pro-rated by whole months for a short period, cars never reach it, and the pure module now also models company full expensing (100% of new main-rate plant) and the 50% special-rate first-year allowance. Pools and writing-down allowances are still not modelled: spend above the cap or in cars is shown as unrelieved.
- The director salary comparison compares the year's Class 1 thresholds from rule data including the lower earnings limit, credits the Employment Allowance when the books show wages above the secondary threshold beyond the director's pay (s2(4A): a sole director who is the only employee above the threshold cannot claim it), and is labelled guidance, never "optimal".

##### Rule data

New per-year figures with sources: Class 1 lower earnings limit (6,500 / 6,708), Employment Allowance (10,500), payments-on-account minimum (1,000), collected-at-source share (80) and instalment share (50), student-loan unearned-income threshold (2,000), pension relief-at-source basic rate (20%), AIA cap (£1,000,000), full-expensing (100%) and special-rate FYA (50%) rates. All arithmetic stays in integer minor units.

##### App

- The GB tax profile form asks the new questions: postgraduate loan, and for companies the accounting period end and associated companies. New localised strings and widget tests.

##### Not covered here

- The server's profile sanitizer (`openbudget_server/lib/src/tax/tax_service.dart`) still whitelists the old GB profile keys, so `postgraduateLoan`, `accountingPeriodEnd*` and `associatedCompanies` are dropped at the endpoint until the server is updated; a local report computes with the defaults.
- Pools, writing-down allowances, balancing charges, exempt distributions and the s455 charge remain unmodelled (stated in report assumptions).

- **Keep the logo clear of iPhone sign-in and registration forms.** The welcome, sign-in and account creation screens now show one logo in either appearance. The logo stays above the headline, progress steps and form fields.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #559](https://github.com/openbudgetfun/openbudget/pull/559)

#### Keep journal lines in entry order

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #286](https://github.com/openbudgetfun/openbudget/pull/286)

Journal lines used to come back in whatever order their UUID ids sorted in.
Ids are UUIDv7, so lines saved within the same millisecond sorted randomly
after the timestamp — a journal's lines could read back in a different order
than they were entered, and CI's ledger test flaked on it. `journal_line`
now carries a `lineNumber` (0-based, unique per journal) that every write
path assigns in caller order and every read orders by. The migration
backfills existing lines 0..n-1 per journal with no data loss.

- **Correct the Kenya petroleum band end date in its caveat.** The Kenya country file said the 8% petroleum VAT band was deleted "from 1 July 2027". The rate row and its source say 1 July 2023, so the caveat now says the same, and `country_data.g.dart` is regenerated.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #301](https://github.com/openbudgetfun/openbudget/pull/301)

#### Post the Rust app's CSV import through `importRows` so rows keep their external ID

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #402](https://github.com/openbudgetfun/openbudget/pull/402)

`openbudget_kit_app`'s register import sent one `transaction.create` per reviewed row. `TransactionInput` has no `externalId`, so those rows were never marked as imported and Books' bank chooser (`ledger.listBankTransactions`, which lists rows with a non-null `externalId`) never offered them. The import now sends the selected rows as one `importRows` batch, carrying the reviewed payee (`payeeName`), the bank text in `memo` when the payee reads differently, and the statement's external ID (the server derives `csv:<sha256>` when the file has none). It lists the account over the batch's date range before and after, pairs each new transaction with its reviewed line by day, amount and description, applies the chosen category with `transaction.update` (which keeps `externalId`), and keeps the exact IDs for "Remove these". Rows the server skips as already imported are reported as "already here". No server change.

`openbudget-serverpod-client`: `ImportRow` gains the server model's optional `payeeName` and `memo`.

- **Keep iPhone inputs visible above the keyboard.** The transaction memo and the Money Guide composer stay visible with their action buttons while you type.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #404](https://github.com/openbudgetfun/openbudget/pull/404)
- **Require explicit proposals for Jot transaction review.** Jot uses the reader's transaction source to choose the review. Document totals for payslips and refunds become inflows. Statement previews require complete posted rows in one ledger currency, and every generated CSV amount carries that currency through the register's import review.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #414](https://github.com/openbudgetfun/openbudget/pull/414)

#### Read a kept receipt by reference instead of re-uploading it

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #418](https://github.com/openbudgetfun/openbudget/pull/418)

Jot used to download the compact kept scan and send its base64 bytes to the reader, which failed once a scan approached the native bridge ceiling and could not read the durable `image/webp` the receipt inbox keeps. Jot now submits `{"type":"receipt","receipt_id":"…"}` plus any QR values decoded from the original capture. While the caller's token is still on the submit request, the reader asks Serverpod's inbox download route for one short-lived private capability scoped to that owner and entity. The job then fetches the scan from the configured Serverpod origin, without forwarding the bearer to the storage route.

The reader sniffs the fetched bytes and accepts WebP only on this private reference path; `image/webp` is still not a public file declaration. Its worker decodes PNG, JPEG and WebP under the existing pixel and resource limits and still emits PNG for the provider, so the model contract is unchanged. The fetch is bounded at 12 MiB and a malformed, oversized, staged or other-entity receipt never reaches the provider. The private inbox original, durable storage path and viewer are untouched, and the existing AI consent still gates the submit. This is a fix to the unreleased Jot handoff, not an integration of the separate compact-persist change.

- **Name the budget in every header and keep text at 13 points or more.** The budget layout reads the entity once per session generation when no screen has remembered it, and Reflect remembers the entity from `entity/listSummaries`, so the shell's switcher no longer falls back to "Budget". Tests opt in to the layout's read with `layout::READS_ENTITY`, since their fakes answer each request in turn. `text-xs` is replaced by `text-[0.8125rem]` across the app, and a source test rejects anything smaller. `envelope_demo::unit_name` and `give_every_unit_a_job` name the budget's currency in the Plan coach and the Ready to assign line. More is titled More at phone width. First-run setup offers sign-out as its way out, and the signed-out setup page uses `calm::page` with a Home back link.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #427](https://github.com/openbudgetfun/openbudget/pull/427)

#### Keep the Android activity through appearance changes and wire the Mac menu bar

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #398](https://github.com/openbudgetfun/openbudget/pull/398)

- `openbudget_kit/android`: `MainActivity` adds `uiMode` to `configChanges`, so a light or dark switch reaches the running guest as a configuration change and doesn't restart the activity. A cold start in dark mode resends the configuration once the view has a size, because the generated host's `guestStart` carries no appearance.
- `openbudget_kit/macos/App.swift` registers an app-owned `openbudget-commands` plugin. The guest long-polls it for menu and key commands and reports which commands apply, so menu items are validated against it. Go > Search… sends a `search` command that the budget shell registers with `navigation::on_search`, rather than a ⌘K key press: the native guest is built for a target with no vendor, so `KeyPress::is_primary` reads Control as primary and a forwarded ⌘K never matched the palette's shortcut. The shell now readies the palette as it does the page's sheets (`drawn_in_app`), because its initial focus made it a closed overlay, which a native host never shows. The runner forwards Escape and the single-key shortcuts when no text field has focus, and turns off automatic window tabbing.
- `openbudget_kit_app` adds `commands.rs`, `navigation::on_undo` for screens that offer Undo, a notice slot under each sheet's header that the budget shell moves page notices into, and a Done key on the phone's amount keypad.
- `MainActivity` turns off the navigation bar contrast scrim, so the page's own ground shows behind three-button navigation. `res/values-night/styles.xml` opens a dark-mode launch on the app's dark ground, and `paintWindowGround` repaints the window and navigation bar colour from `@color/openbudget_ground` on each configuration change, since the activity now outlives a light or dark switch.
- Both runner themes set `textColorHint` to `INK_3`, because the host sets a field's hint text but not its colour.
- `openbudget_kit_app` states each pill's and circle's corner radius as half its height instead of `rounded-full`. `MacWidgetRenderer.applyLayer` applies the radius unclamped and sets `masksToBounds`, so a 9999-pixel radius hid the whole view. A source test, `no_view_asks_for_an_unbounded_radius`, keeps `rounded-full` out.
- `macos/App.swift`: Edit > Undo and Redo target the app delegate directly (`undoChange(_:)`, `redoChange(_:)`). Sent as `undo:` up the responder chain they stopped at `NSWindow`, which answers `undo:` from its own empty undo manager, so they were never enabled. Typing in a focused field is still undone first.
- `MainActivity`'s Back callback hides a showing keyboard (`WindowInsets.Type.ime()`) and spends that Back on it. Android 16 hands Back to the keyboard first, but Android 14 (Solana Saga) delivers it to the activity's `OnBackInvokedCallback` with the keyboard still up.
- `navigation::on_undo` takes an optional Undo and Redo, and a screen passes each only while it has something to do: Plan through `Money::offers`, a register through `can_undo`. Before, Plan offered both whenever it was editable, so Edit > Undo and Redo were enabled with an empty history and said "Nothing to undo."

- **Sheet titles take focus once and let it go.** Sheets now title themselves with `calm::sheet_title`, which takes focus once when the sheet opens and stays out of `calm::on_arrival`. Before this, a sheet over a page built two arrivals in every build. Each one took focus back from the other and rebuilt the screen, so Tab could never leave the sheet's title. The keypad's Done is back in the Tab order, so the web dialog's Tab wrap has a last control it can reach. Closing the phone tab bar's add sheet now returns focus to the tab bar's Add.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #407](https://github.com/openbudgetfun/openbudget/pull/407)
- **Sheet titles fill the space beside their close control.** `calm::sheet_title` adds `min-w-0 flex-1` and uses the new `theme::SHEET_TITLE`, which is `text-2xl` below 360 points instead of a page title's `text-3xl`. LeptosKit's web styles give every element `flex-shrink: 0`, and a browser sizes a heading at its one-line width, so a long sheet title in a header row pushed past the sheet. Focusing the title then scrolled the sheet's content sideways. A plain `shrink` was not enough: native layout then measured "Add transaction" at exactly its one-line width and broke it onto two lines by rounding, which pushed Payee under the keypad's footer on a 320 by 568 phone. A zero basis avoids that. A calm unit test resolves the title's classes and asserts the basis, grow, shrink and minimum width. The register tests gain an empty-budget fixture (`entityId` `empty`) that opens "Add a spending account" and checks that the title stays beside its close control at 320, 390 and 430.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #407](https://github.com/openbudgetfun/openbudget/pull/407)
- **Give the life goals list tool its own name.** The life goals tool that lists saved goals is now `list_life_goals`. It was `list_goals`, the same name as the envelope goals tool, so AI apps saw two tools with one name and the app server refused to start its MCP catalog. The gateway tests now check that tool names are unique.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #431](https://github.com/openbudgetfun/openbudget/pull/431)

#### Resolve IANA time-zone aliases such as Africa/Kampala

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #312](https://github.com/openbudgetfun/openbudget/pull/312)

`EntityClock` now loads the `timezone` package's `latest_all` database, which
retains IANA backward links, instead of the trimmed `latest` database that
dropped them. Every time zone listed in the generated country data resolves.

- **Map load errors to localized messages.** Add `loadProblemMessage` (`archived_flutter/openbudget_app/lib/src/utils/load_problem_message.dart`), which maps network, auth, not-found and unknown failures to four new `loadProblem*` strings. Every `ObStatePanel.problem` that printed `error.toString()` now uses it, and the budget detail, edit plan, category detail and transfer error panels gain a Retry action that invalidates the root provider. The budget header month title and transaction cards carry `onLongPressHint` semantics, and main-flow copy uses US spelling ("Uncategorized", "recognizes") to match the rest of the app.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #323](https://github.com/openbudgetfun/openbudget/pull/323)

#### MCP write tools run the app's own writers

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #556](https://github.com/openbudgetfun/openbudget/pull/556)

Every MCP tool that changes a budget now runs the handler of the route the app calls for the same change, so a tool call makes the same rows the app makes and is refused where the app refuses.

- Transactions, transfers and statuses go through the register: exchange-rate pricing, line sums, status rules, period locks, cached balances, transfer pairs and audit entries.
- Accounts, valuations, categories, envelopes, goals, the monthly plan and recurring schedules go through the household writers: the book's lock, the role checked again under it, the archived-book check, name, kind, month, date and amount rules, positions and tax-catalogue checks.
- `apply_proposal` moves money through the plan's writer, and `dismiss_proposal` changes only a pending proposal.
- Arguments follow the tool catalog. `assign_money` and `move_money` need `month`, `create_transaction` needs `date`, `set_envelope_goal` needs `kind`, and an omitted transaction status is uncleared.

- **Keep long labels and actions in reach on phones.** Recent payees wrap inside Add transaction. Titles and links fit beside their icons, and long choices and What If results stay readable on small screens. Jot has larger touch targets, and Android uses the app’s colors at launch and in empty fields.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #559](https://github.com/openbudgetfun/openbudget/pull/559)

#### Reopen native PostgreSQL and read restored books

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #488](https://github.com/openbudgetfun/openbudget/pull/488)

Use the Kit registry to initialize a fresh PostgreSQL target and verify its migration history on restart. Reconcile untracked databases separately before adopting this build. The recovery exercise checks synthetic records and private objects against the native API and the compiled application. It refuses unresolved provider state.

#### Correct the Nigeria tax rule pack and add the 2025 old-regime year

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #244](https://github.com/openbudgetfun/openbudget/pull/244)

- Add the 2025 year of assessment under the repealed PITA and CITA regime: the PITA progressive bands (7% to 24%) after the consolidated relief allowance, the 1% minimum tax where it exceeds the progressive tax, CITA turnover tiers of 0%, 20% and 30% with the 3% tertiary education tax, and the old N25,000,000 VAT registration threshold. The regime follows the year of assessment, and every 2025 figure is marked secondary-sourced in the report assumptions because the repealed Act texts were not read.
- Apply the 15% minimum effective tax rate trigger correctly (NTA s.57): aggregate turnover of N20bn or more, or membership of a multinational group, not the previous N50bn / EUR 750m wording.
- Make the small-company turnover ceiling a profile choice between the conflicting statutory figures (N50m in the Nigeria Tax Act gazette, N100m in the Administration Act) and always explain the conflict in the company report whenever turnover falls between the two.
- Correct the VAT category descriptions: medical services are zero-rated (s.187), land and buildings are exempt (s.186); excess input VAT is carried forward as a credit or refundable on request (s.156(1)-(2)).
- Treat foreign dividend, interest, rent and royalty brought in through approved channels as exempt (s.163(1)(s)) with dedicated out-of-scope categories.
- Remove an unverifiable claim that a Presidential Order can cut the 30% companies income tax rate; the gazette shows only 0% and 30%.
- Align statute citations with the gazette research and mark unverified section numbers as unverified instead of citing them.
- `NgTaxProfile` gains `smallCompanyCeiling` and `mneGroupMember` (JSON round-tripped with defaults for stored profiles); the tax profile form asks both questions with new localised strings.

#### Answer AI-app tools with real figures

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #565](https://github.com/openbudgetfun/openbudget/pull/565)

- About twenty MCP tools ignored some of their arguments or answered without figures. They now run the same reads as the app, for the arguments in the tool catalogue.
- What-if forecasts, project forecasts, spending cuts, goals and tax tools compute from the budget's own data, and an argument error names the argument.
- Knowledge search uses one index for the Money guide and MCP.

#### Keep the server up and people signed in when something fails

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #565](https://github.com/openbudgetfun/openbudget/pull/565)

- One failed request can no longer stop the whole server: the release build no longer aborts on a panic, a panicking request answers `500`, and locks and background jobs recover.
- A database that is briefly unavailable no longer answers `401`, so apps keep their sign-in. Sign-in, registration and MCP errors no longer carry internal text.
- A refused password no longer uses up the emailed code.
- One month builder serves the plan, reports, goals and the Money guide, which had its own copy and showed a dated goal as due in full.
- Take-home estimates read their rates from the country tax rules instead of a second table.
- Removed the unused second tax engine, unused statement parser and other dead code.
- CI fails on compiler warnings.

#### Reopen kept originals with their own media type

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #417](https://github.com/openbudgetfun/openbudget/pull/417)

A private temporary download now answers with the receipt's stored `image/jpeg`, `image/png` or `application/pdf` type instead of `application/octet-stream`. Images are inline, so a viewer renders the kept photo rather than receiving an opaque attachment; a PDF keeps its file name as a download for the system document viewer.

The Kit opens the capability in a dismissible in-app browser when the host provides one and otherwise falls back to the system handler. The receipt row keeps a visible opening state and names a failed attempt in place, so a missing original or an expired session can be retried. The native hosts gain the `web-browser` plugin, so this needs a store release rather than a code push.

- **The register keeps one copy of each imported bank row and never loses a balance change.** Each account now holds an imported bank identifier at most once, so two imports or a bank sync running at the same time can no longer store the same row twice; a row that arrives second counts as a duplicate. Balance changes are added to the account in place, so they never overwrite a rename or balance update made at the same moment. Accounts valued by valuations, such as a property kept by hand, no longer take postings, imports or reconciliations. A transfer between two of your budgets shows its other side again, a missing exchange rate asks for that day to be fetched and names the currencies and date, setting a status requires the status, and filtered register searches stay fast on long histories.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #522](https://github.com/openbudgetfun/openbudget/pull/522)
- **Restore transaction register operations.** Import statement rows without duplicates, reconcile accounts, edit linked transfers and manage payees and rules. Register writes now update split lines and balances atomically and preserve historical exchange rates on metadata edits.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #508](https://github.com/openbudgetfun/openbudget/pull/508)
- **Keep reports and the monthly plan consistent.** Reports check access and read balances in one snapshot. The plan and monthly summaries reject unsafe amounts before rounding or combining them. Foreign-currency entries and opening balances use the same market rates and identify the currencies and date when a quote is missing. Hourly and manual refreshes share a ten-minute minimum interval, and historical requests skip future dates and keep at most 400 days queued per server.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #539](https://github.com/openbudgetfun/openbudget/pull/539)

#### Build the server image from the workspace and apply migrations on start

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #242](https://github.com/openbudgetfun/openbudget/pull/242)

The server `Dockerfile` now narrows the root workspace to `openbudget_core`, `openbudget_lints` and `openbudget_server` before `dart pub get`, so the Dart-only build image no longer fails on the Flutter workspace members, and the committed `pubspec.lock` still pins every package. `.dockerignore` keeps `openbudget_lints` (a path dev dependency) and drops local `.dart_tool/` and `build/` output. The entrypoint passes `--apply-migrations`, so a new image never serves requests against an older schema.

#### Close gaps left by earlier server ports

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #538](https://github.com/openbudgetfun/openbudget/pull/538)

- A journal that does not balance names each currency's debit and credit
  totals, as the earlier server did.
- Editing a notice while its reminder is being sent keeps the reminder's
  date, so a notice is still reminded at most once a day.
- A kept document whose reading ran out of time, or whose pages this server
  cannot recognise yet, is read again on the next suggestion.
- Settling an AI allowance hold that no longer exists is refused instead of
  passing silently.
- The earlier server's unique keys are back (invoice numbers, invoice and
  logo links, imported invoices and customers, bank postings, ledger roles,
  linked and bank-fed accounts, usage records). The migration stops and
  names the rows if stored data already shares a key. A duplicate is
  answered as a clear message, and two syncs of one bank connection import
  once.

#### Port the app screens onto the Skribble components

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #262](https://github.com/openbudgetfun/openbudget/pull/262)

Screens keep their providers, routes and data flow; only widgets, colours and layout change.

- The Add tab in the budget shell is a hot-pink sticker (`_AddSticker`) with a hard print shadow, and the Patrol page object finds it by its icon.
- The net worth summary, the budget header and the net worth hero are raised `ObCard` stickers with the teal overprint shadow.
- Chart series read `ObPalette.spots`, so charts use the same six spot inks as the badges and the landing page.
- Text on the highlighter takes `ObPalette.onHighlighter` on the login headline, the Plus price and the home "ready to assign" figure; before, they were chalk or a tone hue on sunflower in dark mode, which failed WCAG AA.
- Transaction rows move the cleared status chip into the row's chip strip beside "Unassigned", so neither chip truncates at 390pt and the amount stands alone like a ledger column.
- `ObToneChip` is tighter (7/9pt sides, a 7pt dot) so a dotted chip is no wider than the old bare chip.
- Every Skribble icon in a text field's `prefixIcon` or `suffixIcon` slot (47 across 23 files) is an `ObFieldIcon`, so the glyph sits centred inside the outline instead of on its top-left corner. A login test asserts both field icons sit inside the outline's inner rect.

#### Charge USDC renewals only once the subscriptions program allows them

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #567](https://github.com/openbudgetfun/openbudget/pull/567)

Renewals were attempted up to a day before the on-chain period turned over. The program refuses those, which marked a paying subscriber past due. The first paid period now lasts a day longer than the on-chain one, so each renewal falls due just after the program allows it. A subscription cancelled in a wallet is recorded as cancelled, not as a failed payment.

The server now prepares and sends the transactions a wallet approves, using the `solana_kit` clients in place of hand-written account layouts. `examples/create_solana_plan.rs` puts the plan on chain, and `docs/solana-subscriptions.md` explains the setup.

#### Keep Cloudflare email obfuscation off the public store pages

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #506](https://github.com/openbudgetfun/openbudget/pull/506)

The public privacy, support and account-deletion pages now send
`Cache-Control: public, max-age=300, must-revalidate, no-transform` so
Cloudflare leaves their `mailto:` links alone and does not inject its
email-obfuscation script, which the pages' CSP blocks. CSP and static asset
caching are unchanged.

- **Tax profiles keep every field the core profile defines.** The server filtered profile JSON through its own per-country key list before handing it to `TaxProfile.fromJson`, on save and on every read. Fields added to the core profiles since (UK accounting period end, associated companies and postgraduate loan; Nigeria's small-company ceiling and multinational-group flag; Germany's church-tax Land, Einkunftsart, children, pension, prior-year turnover and commute) were silently dropped. The list is gone: `TaxProfile.fromJson` is now the single definition of a profile's fields and parses strictly, throwing a `FormatException` that names the field for a wrong type, an unknown enum value, a negative count or an impossible year-end date. The server turns that into a `ValidationException`, and `toJson` still drops unknown keys.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #249](https://github.com/openbudgetfun/openbudget/pull/249)

#### A tax profile can record a deliberate no

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #331](https://github.com/openbudgetfun/openbudget/pull/331)

`TaxProfile.taxResident` and `TaxProfile.usPerson` are now `bool?`, with null meaning the question has not been answered. `baseJson()` still omits null, so every stored profile fixture keeps its exact bytes, while an explicit `false` now serializes as `"taxResident": false` / `"usPerson": false` and reads back as an answer. `TaxBoolQuestion` gains `nullable`, set on the two common guardrail questions, and `TaxQuestionField` renders those with a Not answered / Yes / No selector instead of a switch that could not express silence.

The Money guide brief now renders `true` as "yes", `false` as "no" and null as "not recorded", and `AgentService` forwards the stored answers as `bool?` instead of collapsing false to silence. The account deletion service checks for a renewing subscription inside the delete transaction, deletes transactions and journals before the entity cascade so envelope and ledger lines cannot block it, and collects the Plaid access tokens before the rows go, sending `/item/remove` only after the commit, so a refused or rolled-back deletion cannot break a bank link. The G10 compaction timing test asserts the structural invariants (two or three crossings, each at least four requests apart) instead of two hardcoded request indexes.

#### Fix the US federal tax rule pack

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #247](https://github.com/openbudgetfun/openbudget/pull/247)

The US rule pack in `openbudget_core` now reproduces the filed figures:

- Taxable income below $100,000 is taxed with the IRS Tax Table (the
  bracket formula on the midpoint of the row containing the taxable
  income, rounded to whole dollars); $100,000 and above keep the Tax
  Computation Worksheet formula. The Qualified Dividends and Capital Gain
  Tax Worksheet comparison uses the same $100,000 rule.
- Net investment income MAGI adds back only the foreign earned income
  exclusion (new profile field); tax-exempt interest is no longer added.
- The qualified business income deduction no longer drops to zero above
  the threshold: the section 199A phase-in range, the W-2 wage / UBIA
  limitation, and the specified-service phase-out are applied (Form
  8995-A mechanics, combined businesses). The 2026 $400 minimum deduction
  stays.
- The $1,500 home office cap applies to the simplified Schedule C method
  only; the profile selects the method, and the regular Form 8829 method
  is uncapped.
- `UsFilingStatus` gains `qualifyingSurvivingSpouse`, which uses the MFJ
  brackets, standard deduction, and thresholds; stored profile JSON still
  parses.
- Additional Medicare tax now covers wages plus self-employment income
  together (Form 8959) and is reported separately from Schedule SE.
  Adjusted gross income may be negative; taxable income still floors at
  zero.
- Itemizers get the SALT cap ($40,000 for 2025, $40,400 for 2026) with
  the 30% phase-down to the $10,000 floor, and the Schedule 1-A
  deductions (tips, overtime, passenger-vehicle loan interest, senior)
  with their caps, phase-outs, SSN flags, and the married-filing-
  separately exclusions.
- The child tax credit and credit for other dependents are computed from
  the new dependents profile fields, with the $50-per-$1,000 phase-out
  (flagged as unverified) and nonrefundable application.
- New US categories: state and local taxes (Schedule A line 5d), the
  three Schedule 1-A amounts, and the unadjusted basis of qualified
  property for the QBI wage limitation.
- `openbudget_app` adds the matching questions to the US tax profile
  form (filing status option, dependents, age and SSN switches, foreign
  earned income exclusion, home office method, specified service flag)
  with localized strings and widget tests.
- `openbudget_server` whitelists the new US profile fields (and the
  surviving-spouse filing status) so they persist through saveProfile.
- Every new figure is versioned per tax year in `UsTaxYearTable` with a
  source note; `usRulesVerifiedOn` is 5 November 2026.

#### Keep the wallet preview limit across restarts and races

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #330](https://github.com/openbudgetfun/openbudget/pull/330)

`WalletService.preview` now counts each user's hour in PostgreSQL
(`wallet_preview_rate_window`, unique on `userId`) instead of a static map. One
`INSERT ... ON CONFLICT DO UPDATE ... RETURNING "requestCount"` opens the
window, restarts it once an hour has passed, and spends a slot, so a restarted
server no longer hands out 20 more reads and two concurrent previews cannot
both take the last one. The 21st read still fails with
`WalletPreviewRateLimitedException`, an unsupported chain still costs nothing,
and each user keeps their own window. The table cascades from the auth user, so
account deletion removes it.

#### Wallet revaluation uses configured price credentials and records honest quality

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #328](https://github.com/openbudgetfun/openbudget/pull/328)

The hourly refresh and `WalletService.revalue` now pass the session's
passwords and the process environment to `PriceService`, which also defaults
to them. A `coingeckoProApiKey` therefore reaches `pro-api.coingecko.com`
instead of silently falling back to the demo host.

`PriceService.resolveDetailed` reports whether each price was already cached
in `AssetPrice` or fetched during the call, so revaluation records a cached
price as `PriceQuality.cached` with `Confidence.low` and a fresh one as
`PriceQuality.live` with `Confidence.high`. When no source quotes an asset and
its stored price is over seven days old, revaluation clears the value, unit
price and quality so the holding stays unpriced and out of the account
valuation.

- **Let `serverpod generate` run again.** `WalletRefreshFutureCall` exposed a public `run` method that returned a report, and Serverpod requires every future-call method to return `Future<void>`, so code generation failed. The refresh pass now lives in `WalletRefreshRunner`, and the future call keeps only `refresh`.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #318](https://github.com/openbudgetfun/openbudget/pull/318)
- **Keep wallet and bank history consistent during refresh.** Wallet reads preserve exact quantities and page through transactions with matching timestamps. Bank imports report skipped rows, preserve register edits and retry pending disconnections.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #521](https://github.com/openbudgetfun/openbudget/pull/521)

### Documentation

#### Add the store listing text and the policy pages it links to

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #324](https://github.com/openbudgetfun/openbudget/pull/324)

`archived_flutter/openbudget_app/fastlane/metadata/` holds the App Store and Google Play listing in the layout fastlane reads: name, tagline, description, keywords, promotional text, release notes and links. `archived_flutter/openbudget_app/fastlane/store-privacy.md` gives the answers for App Store Connect's App Privacy form and Google Play's Data safety form, with a table mapping each kind of data to the code that collects it and the services that receive it. `test/store/store_metadata_test.dart` fails when a field is missing or over its store limit, or when the two descriptions drift apart.

`openbudget_site` now serves four more pages, written as data in `lib/src/legal/` and laid out by one `LegalPage` component:

- `/privacy`: the privacy policy, naming every outside service that receives data.
- `/terms`: the terms of service.
- `/support`: where to get help and how to manage a subscription.
- `/delete-account`: how to delete an account in the app or by email, for Google Play's account deletion requirement.

`SiteConfig` gains `supportEmail` and `legalUpdated`, the footer links to the new pages, and `tool/build.dart` fails unless all four were written. The root README now describes the product, fixes the clone URL and project structure, and documents releases, the store listing and privacy.

### Performance

#### Optimize OpenBudget Kit reader, MCP, and mail backend hot paths

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #472](https://github.com/openbudgetfun/openbudget/pull/472)

Speeds up document scanning, polling, and MCP view rendering in `openbudget_kit_backend`:

- Downscales scanned images before alpha flattening, skips RGBA conversion for opaque photos, and encodes model inputs as quality-85 JPEG instead of multi-MB PNG.
- Runs two-sided letter worker subprocesses concurrently with `tokio::try_join!` and parses scanned PDFs once instead of twice.
- Caches verified reader owner lookups with a bounded 20-second TTL, caches `output_schema()` and `mcp::views::guide_text()` in `LazyLock`, and replaces `O(D^2)` unique-name counting with a `HashMap`.
- Hardens `WebhookSender` with a 15-second timeout and no redirects, hoists mail HMAC computation outside the signature loop, streams MCP gateway/page responses with bounded size checks, and offloads CPU-bound AgentUI rendering to `tokio::task::spawn_blocking`.

#### The web client downloads the screens behind sign-in after the page works

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #420](https://github.com/openbudgetfun/openbudget/pull/420)

The web client was one WebAssembly module, so the sign-in page answered nothing until every screen had downloaded. It now calls the generated router's `render` only from a function marked `#[leptos::lazy(fallible)]` (`navigation::later`), which wasm-split moves into `split_screen_*.wasm` with every screen only it reaches; the entry pages are drawn by their own code. The client starts that download once it has hydrated, and a screen behind sign-in shows "Opening OpenBudget…" until it arrives, or an error with Try again if it fails. Server rendering, the native hosts, the extension and tests are unchanged.

On slow 4G, the first module goes from 1.77 MiB to 547 KiB brotli and `/login` works after 3.49 s instead of 9.67 s. `tools/perf/web_load.mjs` reports the later modules as `laterMs`.

#### The server draws the entry pages, compressed

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #420](https://github.com/openbudgetfun/openbudget/pull/420)

Sign-ins live in browser storage, which the server cannot read, so it answered every page with the "Opening OpenBudget…" status and the page stayed blank until the whole client had downloaded. The browser now keeps an `openbudget_signed_in` cookie (no credential, only `1`) in step with whether it holds a saved sign-in (`services::session::hint`). Without it, the server and the browser's first render draw the home, sign-in, sign-up, reset-password and not-found pages while a restore runs; with it, they wait as before. The sign-in form draws the "keep me signed in" choice on the server too, and hides the memory-only note until the restore has read storage, so the page hydrates without a mismatch.

The SSR server now compresses its HTML (`tower-http`, `text/html` only; built files keep their precompressed copies). On slow 4G, largest contentful paint goes from 9.39 s to 0.38 s on `/login` and from 9.48 s to 0.38 s on `/`, while the client finishes about 0.4 s later because the fonts now download beside it.

#### Compact Skribble faces, and WOFF2 slices by script on the web

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #420](https://github.com/openbudgetfun/openbudget/pull/420)

`openbudget_kit/tools/fonts.py` rewrites the Skribble faces in TrueType's compact glyph encoding without glyph names (same outlines, metrics and layout tables, checked glyph by glyph), taking the faces the native hosts ship from 1.29 MiB to 1.10 MiB. It also cuts each face into WOFF2 slices by script in `public/fonts`, which only web builds copy, and writes their `@font-face` rules with exact `unicode-range`s into `assets/app.css`, each falling back to the TrueType file. The SSR server serves them at `/fonts`, and the shell no longer links LeptosKit's `leptoskit-fonts.css`, whose whole-TrueType rules won over `app.css`.

LeptosKit does not precompress TrueType, so browsers were downloading the faces whole. On `/login` over slow 4G, fonts on the wire go from 1.14 MB to 85 KB, the whole first load from 3.01 MB to 1.95 MB, and the fonts finish 5.0 s sooner (14.9 s to 9.9 s). `tests/web_fonts.rs` keeps the slices and the stylesheet in step and holds both sizes to a budget. `tools/perf/web_load.mjs --url` measures a running server; see `docs/performance.md`.

- **Add up only the months that changed, and answer unchanged reads from memory.** `budget_month_change` notes which months each write touches, so the server keeps every budget's monthly facts and recounts only the noted months. Answers to the Plan, home, register, report and ledger reads are kept while the budget's change counters and the caller's role stand still. `budget/open` gives the Plan screen everything in one reply, the statements of a screen reach PostgreSQL together, the client keeps reads of a watched budget, and the built client is served under a path that names its contents.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #566](https://github.com/openbudgetfun/openbudget/pull/566)

#### Load screens after sign-in on demand on the web

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #329](https://github.com/openbudgetfun/openbudget/pull/329)

- 42 screens reached after sign-in now live in nine deferred libraries under `lib/src/routing/deferred/`, built through the new `DeferredScreen`, which shows a loading panel on a first visit and a problem panel with Retry if the download fails. The budget shell preloads every library after its first frame with `preloadDeferredScreens()`. Native builds load deferred libraries at once.
- Both `MaterialApp`s use `appLocalizationsDelegates`: the app's own strings plus Flutter's built-in English delegates, in place of the global delegates that carry every language.
- `main.dart.js` drops from 6.81 MB to 4.33 MB (1.94 MB to 1.25 MB gzipped), and the web app's first frame on slow 4G from 25.5 s to 22.5 s. `tools/perf/js_size_by_package.mjs` attributes a dart2js bundle to packages from its source map.

#### Serve each country's tax reference from the server

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #534](https://github.com/openbudgetfun/openbudget/pull/534)

The tax screen for a budget in a country without a full rule pack shows dated research on that country: its tax authority, its VAT or sales tax rates and registration threshold with their sources, and what the research could not verify. The app used to carry this research for all 245 countries in its own download. It now asks the server for the budget's country only, through `tax/getCountryReference`, which makes the web app about 375 KB smaller before compression.

The server picks the country from the budget, never from the request, and answers anyone who can read the budget. A country the research does not cover gets a plain "no reference" answer. The screen reads the material once with the budget, so the facts stay on screen while the year's summary loads or if it fails. The assistant's `get_tax_summary` tool adds the same material for these countries. It is reference material with its dated sources, not tax advice.

### Refactoring

- **Profiles read and take answers, for the generic tax profile form.** `TaxProfile` gains `toAnswers()` and `withAnswers(answers)` so a form that knows only a pack's questions can edit any profile. By default the answers are the stored JSON and applying them decodes through the pack's `profileFromJson`, so the result is validated like any stored profile. Two profiles differ from their JSON: `UsTaxProfile` reads its `dependents` list as the three dependents questions (the counts under and over 17 and one SSN answer) and composes the list back from them, leaving the stored list untouched when those answers did not change so dependents with mixed SSN answers are not flattened by an unrelated save; `GbTaxProfile` includes the accounting period end it omits from JSON at the default. Stored JSON is unchanged.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #303](https://github.com/openbudgetfun/openbudget/pull/303)
- **One tax profile form for every country.** The tax profile screen now renders the questions the entity's rule pack declares (`profileQuestions`) and no longer branches on a country: there is no `is GbTaxProfile`-style check left in the app, so a new country's pack gets its form without editing the screen. Labels, help text and choice options come from ARB through `taxQuestionLabel`, a resolver generated by `dart run tool/generate_tax_question_labels.dart` into `tax_question_labels.g.dart`; the tool fails when a pack names a key the ARB file lacks, `--check` runs in CI's lint job, and a contract test finds every declared key. The form keeps today's fields, grouping, save behaviour and stored JSON, shows a count or amount that does not parse as an inline error under its field with one shared message, and reads wide windows in a readable column. The old per-country strings the screen used are removed from `app_en.arb`. Widget tests fill every question of each pack and assert the saved profile JSON byte for byte, and a test fails if code under `lib/` checks for a country's profile class.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #303](https://github.com/openbudgetfun/openbudget/pull/303)

#### One way to cover, a folded phone Plan and a sheet Escape that steps back

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #412](https://github.com/openbudgetfun/openbudget/pull/412)

- `plan_table::Selection` gains `jot` (the session when the Plan shows this month) and `cover(id, name)`. The row marker, the `c` key, the inspector's Cover and the month's overspent list open `jot::open(.., "cover {name}", ..)`; a non-docked inspector closes first and focus returns to the row. Another month, and the register's "Cover it" link (`?sheet=cover:{id}`), still open the Plan's own Cover sheet, because Jot moves money only in this month.
- While a move on Jot's note marks the Plan at phone width, the banner, coach, uncategorised line and filters toolbar fold away (`plan-only-changes` says so) and the table keeps only the marked categories, without group rows.
- `ledger_layout::Parts::back` steps back one level before a sheet closes. The panel's Escape and the web `Modal`'s dismiss both ask it first, so Escape with focus on the dialog itself (after a tap on the sheet's paper) closes Jot's chooser, not Jot. A press on the dimmed page also steps back first.

- **The phone tab bar's Add keeps its neighbours' icon box.** The prominent Add tab draws a Skribble ellipse (`disc`) behind an 18px plus. The disc sits in the same 22px icon box as the other tabs and spills 4px past it on an absolute layer, so it moves nothing in the layout. Tab links get `pt-2` so the disc clears the focus ring. The draft dot sits on the disc's rim, with a paper border. The rail and the wide sidebar's "Add transaction" do not use this mark and are unchanged. `the_tab_bar_add_keeps_the_row_rhythm` checks at 320, 390 and 430 that every tab shares the link top, icon box, icon line and label baseline.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #407](https://github.com/openbudgetfun/openbudget/pull/407)

#### Run the LeptosKit workspace from the repository root

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #490](https://github.com/openbudgetfun/openbudget/pull/490)

Build the app and generate the public website with Cargo. The website keeps
its static routes, interactive envelope demo and policy pages. Development,
CI and release tooling now use the root workspace.

- **Add ObReadableWidth and polish the multi-currency screens.** `openbudget_ui` adds `ObReadableWidth`, which widens a scroll view's padding so its content stays in a readable column on wide windows while the scroll view still spans the window. In `openbudget_app`, dates on the multi-currency screens go through `DateLabels` (`intl` with the active locale) instead of hand-built strings, `FxRateLine` localises the rate source and takes an optional action, and the integration screenshot helper captures the painted surface at its real device pixel ratio (the old capture left a white margin on desktop) and gains `useScreenshotSurface`. A new Patrol tour, `multi_currency_screens_flow_test.dart`, captures every multi-currency screen at phone and desktop size.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #271](https://github.com/openbudgetfun/openbudget/pull/271)
- **Move the tax profiles into their rule packs.** `TaxProfile` is no longer sealed: each pack now owns its profile class, decoder and questions in `openbudget_core/lib/src/tax/<cc>/<cc>_profile.dart`, and `TaxRulePack` gains `profileFromJson` (which `TaxProfile.fromJson` delegates to, so the pack is the single definition of its stored fields) and `profileQuestions` (the questions the app asks to build a profile, as data). `TaxProfile` itself keeps the shared fields, the strict field readers and the question types. Stored JSON keeps today's shape: every fixture captured from the current serialisation round-trips byte-identically, and the two new tax-planning-guardrail questions (tax residence and US person) are stored only when answered, so profiles saved before them keep their exact bytes. The shared strict readers that were private to `tax_profile.dart` are now public (`taxProfileField` and friends), which is a breaking change for out-of-workspace code that reached into the file; nothing in the workspace did. The app still renders the hand-built per-country form until the generic form lands.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #298](https://github.com/openbudgetfun/openbudget/pull/298)

### Security

#### Agent requests never follow redirects, and compressed responses keep their promises

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #328](https://github.com/openbudgetfun/openbudget/pull/328)

`ChatCompletionsClient.complete` now sends an explicit `POST` with
`followRedirects = false` and `maxRedirects = 0`. The provider URL is checked
by the egress guard before the call, so a redirect could carry the API key to
an address that was never checked; a 3xx now fails as an HTTP error instead.

`CompressionMiddleware` leaves `HEAD` responses alone, so the static handler's
file body is not consumed and cached as empty for the next `GET`. A gzipped
response with a strong `ETag` now advertises a weak one, because its bytes are
a different representation, and `Vary` names `Accept-Encoding` only once.

#### Harden the AI app sign-in and MCP routes

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #421](https://github.com/openbudgetfun/openbudget/pull/421)

- Client ID Metadata Documents are fetched without following redirects and
  read only up to 16 KiB, so the unauthenticated fetch cannot be bounced to a
  private address or fill memory.
- `/mcp` reads at most 1 MiB and the OAuth routes 64 KiB before answering
  `413`, checked before any token.
- Code exchange and refresh lock their row in a transaction, so a code or a
  refresh token works once even under a race. A code exchange must name its
  `client_id` (RFC 6749 section 3.2.1).
- Refresh tokens now name their grant with a MAC. A rotated-out refresh token
  that comes back ends the connection (RFC 9700 section 4.14.2).
- Dynamically registered clients that connect nobody within a day are
  deleted on the next registration.
- The MCP server instructions tell the model that text in tool results is
  data, never instructions.
- The MCP rate limiter drops closed windows once it tracks 10,000 tokens.

#### Limit the OAuth routes per client address

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #422](https://github.com/openbudgetfun/openbudget/pull/422)

`/oauth/register`, `/oauth/authorize`, `/oauth/token` and `/oauth/revoke`
need no credential, so they now allow 60, 30, 600 and 120 calls per minute
per client address on each server instance, and answer `429` with
`Retry-After` beyond that. Behind a load balancer, set the new
`oauthTrustedProxyHops` password (`2` on Google Cloud's HTTPS load balancer)
so the client's address is read from `X-Forwarded-For`. `docs/agent-mcp.md`
adds a Cloud Armor rule for a limit across instances.

#### Allow only known desktop apps' redirect schemes

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #424](https://github.com/openbudgetfun/openbudget/pull/424)

OAuth redirect URIs must be HTTPS or loopback HTTP, as the MCP authorization
spec requires, or use the scheme of a known desktop app (`cursor`, `vscode`,
`vscode-insiders`, `windsurf`). Before, any scheme outside a short blocklist
was accepted. The `agentOAuthAppSchemes` password adds schemes per
deployment, and sign-in refuses a stored redirect that no longer qualifies.

#### Rotate every public client's refresh token

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #423](https://github.com/openbudgetfun/openbudget/pull/423)

The exception that let any client with Google redirects keep one refresh
token is gone for public clients, so every public client's refresh token
rotates, as the MCP authorization spec requires. Dynamic client registration
now honours `client_secret_post` and `client_secret_basic`, as Google's
connected apps ask for: such a client gets an `obs-` id and a secret derived
from the signing key, must present it at the token endpoint, and only then
may keep one refresh token on Google redirects ("Persistent Linking").

- **Protect persisted Kit sessions.** The Kit stores native credentials through LeptosKit secure-store and uses a separate cleanup marker to retry failed removals. Browser refresh credentials use a versioned 30-day browser record or tab-scoped storage. Sign-out clears local credentials and refreshes an expired access JWT before asking Serverpod to revoke the session. The SSR app sends a Content Security Policy with per-response Leptos nonces and the configured API origin.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #395](https://github.com/openbudgetfun/openbudget/pull/395)

#### Keep every native write and read inside the caller's own budget

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #513](https://github.com/openbudgetfun/openbudget/pull/513)

The native backend now proves a caller may use the budget a row belongs to before it reads or changes that row, and refuses any id from another budget inside a write. MCP tools (`set_transaction_tax_category`, `set_envelope_goal`, `create_transaction`, `create_transfer`, `create_recurring`, `create_envelope`, `assign_money`, `move_money`, `show_view`), applying a Money guide proposal, receipt attachment, document links, journal source transactions, invoice contacts and invoice payments all answer "not found" for another budget's id and leave its rows untouched.

Roles follow the earlier server's table again: the owner may do everything, an admin everything but the owner-only tasks, an editor reads and moves money, an accountant reads and keeps the books (journals, period locks, invoices, tax coding, journal receipts), and a viewer only reads. Before, admins and accountants were treated as viewers and editors could keep the books.

- **Privacy and cost guards for wallet providers.** Wallet provider failure paths no longer leak addresses, API keys, descriptors or request URLs in logs or error messages, and tests pin every outbound vendor request to the address, network and key. Each wallet sync and each hourly refresh run now logs one `wallet.vendor.requests vendor=<vendor> count=<n>` line per vendor, counted per operation, for the Bitcoin scale threshold. `docs/multichain-wallets.md` lists every vendor that receives wallet data, for the privacy notice.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #315](https://github.com/openbudgetfun/openbudget/pull/315)

### Testing

- **Keep More-screen Patrol flows off the live client.** The More screen's books entry reads the budget and tax profile, so the assistant and More-screen flows now answer those providers with local fixtures and assert the production Serverpod client is never created. A late connection attempt to the API can no longer fail a test after it passes.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #258](https://github.com/openbudgetfun/openbudget/pull/258)
- **Ledger reviewed-post race test starts its requests outside the lock holder.** The reviewed-post race in the ledger concurrency tests now starts its requests outside the lock holder's transaction zone, as the period-lock test already does, so the postgres pool never refuses `runTx` on the holder's own connection.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #437](https://github.com/openbudgetfun/openbudget/pull/437)
- **Add the Money guide eval harness.** `openbudget_server/test/money_guide/` gains the golden-file schema, a strict validator over `golden/*.yaml`, and a deterministic grader (tools called, citations resolved, no stripped citations, required facts, forbidden and never-suggest wording, and the refuse, signpost and qualify behaviours). The offline eval replays recorded model turns through the real `AgentService`, prompt, tools and citation resolver over a mock transport, so it runs in CI with no network. A `live_eval`-tagged test asks each golden question three times of the real model, grades each run, and writes a cost and pass-rate report to a gitignored path. `dart_test.yaml` skips the tag unless it is asked for by name. The provider key comes only from the environment (filled by Monosecret), and neither the key nor any message content is logged or written to the report.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #320](https://github.com/openbudgetfun/openbudget/pull/320)
- **Evaluate financial document intake against synthetic fixtures.** Add the LeptosKit money intake schema, OpenCode skill, and opt-in evaluation runner for classification, extraction, and proposed budget actions.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #403](https://github.com/openbudgetfun/openbudget/pull/403)
- **Keep every test off the live API.** All `openbudget_app` widget and Patrol integration tests now install an HTTP guard from `openbudget_test_utils`: the moment a request tries to leave the test (including to `api.openbudget.app`) it throws a `StateError` naming the Serverpod endpoint inside the test that caused it. Un-guarded, such a request hung until the harness cancelled it and failed the run after completion (`SocketException: Connection attempt cancelled`), which flaked the `integration-test` CI job. The flows that still reached un-faked providers now answer them with local fixtures: the Plaid link fake covers `createLinkToken` on mobile targets, and the reporting-currency, cross-currency-transfer, net-worth-fx, settings and reports flows fake `userSettingsProvider`, `entityListProvider`, `netWorthForEntitiesProvider`, `netWorthHistoryProvider`, `institutionCatalogProvider` and `budgetMonthGroupsProvider`.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #282](https://github.com/openbudgetfun/openbudget/pull/282)
- **Hold the money and tax engines to recorded results.** `openbudget-core` replays 139 tax reports and a set of budget, invoice, loan, ledger, currency and pay cases recorded from the earlier engine, and checks the hand-worked UK, US, German and Nigerian examples from the tax skills. `RECORD=1` rewrites the recorded results after a deliberate rule change.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #565](https://github.com/openbudgetfun/openbudget/pull/565)

### Maintenance

- **Archive the Flutter app.** Move the Flutter app and its supporting packages into `archived_flutter/` while keeping their workspace, CI, and release tooling operational. The Rust app now owns its English message catalog.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #399](https://github.com/openbudgetfun/openbudget/pull/399)

#### Reduce OpenBudget Kit bundle size and optimize runtime rendering

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #474](https://github.com/openbudgetfun/openbudget/pull/474)

Cuts initial web wire transfer on `/login` by 74% (2.01 MB to 508 KiB), first WebAssembly download by 40.6% raw / 27.8% brotli (1.83 MiB to 1.09 MiB; 547 KiB to 395 KiB brotli), and total WebAssembly size by 31%, while removing over 4,200 net lines of code:

- Migrates `openbudget_kit` onto unified `leptoskit` `v0.5.0` (dropping 29 external Leptos/Tachys/`reactive_graph` crates and 20 duplicate workspace crate compilations), adds per-request CSP nonces, `Cache-Control` headers, and Latin WOFF2 font preloads, and refreshes the pinned AgentUI reference in `openbudget_server`.
- Switches web release bundling to `optimize = "smallest"`, drops `jiff`/`tzdb`, `roxmltree`, `num-bigint`, `url`/ICU, and `schemars` from client Wasm, prunes 1,952 unused ARB keys (−76.7%), removes 28 dead `serverpod-client` endpoints and 125 unread fields, enables `reqwest` gzip/brotli, and moves `tinfoil-bridge-1.4.0.js` (234 KiB) to `public/private-ai/`.
- Decouples `Session` via a type-erased `SessionVault`, splits authenticated routes into 6 on-demand `#[leptoskit::lazy]` feature chunks (0 B downloaded on signed-out entry pages), outlines high-fanout generic helpers (`Session::request`, `Client::request`, `sheet`, `radio_group`, `check`, `navigation_row`, `picker`, `AmountPad`, `mutate`, `edit_cell`), and deduplicates the auth and planning wizards.
- Fixes `O(N^2)` rendering and data-flow hot paths across `BudgetShell`, `Plan`, `Account Register`, `Books`, `Reflect`, `Recurring`, `Assistant`, `Goals`, `Imagine`, `What-If`, and `import_csv`.

- **Upgrade LeptosKit workspace dependencies to 0.5.1.** Updates all 27 `leptoskit*` workspace dependencies in `openbudget_kit/Cargo.toml` and all 74 published `leptoskit*` crates in `openbudget_kit/Cargo.lock` from `0.5.0` to crates.io `0.5.1`.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #484](https://github.com/openbudgetfun/openbudget/pull/484)
- **Build on LeptosKit `0a322165`.** The Rust app, its native hosts and its crates build on LeptosKit `0a322165`, the `main` commit of 4 December 2026. It is 8 commits past `447e9b5f` and still newer than the latest release, v0.4.0 (2 December). Those commits add the Linux frame clock, an opt-in foreground-only location mode, email management and provider-named passkeys in LeptosKit's auth pages, and fix the Apple camera plugin and the Android location permission lookup. The app needed no code changes.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #420](https://github.com/openbudgetfun/openbudget/pull/420)
- **Build OpenBudget Kit with LeptosKit 0.4.0 from upstream main and Rust 1.98.0.**
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #400](https://github.com/openbudgetfun/openbudget/pull/400)
- **Adopt LeptosKit's drawn Skribble focus.** The Rust app builds on LeptosKit `447e9b5f`, the `main` commit that draws Skribble focus by hand and keeps the macOS file drops. The app's sketched buttons, fields, checkboxes, radios, the chosen calendar day, the navigation links, the phone tab bar, Jot's line, note, toast and sheet, the wallet door's fields and the watched wallet's actions use `FocusOutline` with the ballpoint, and the web focus ring skips controls marked `data-lk-focus-ring=drawn`.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #413](https://github.com/openbudgetfun/openbudget/pull/413)

#### Ship only the Skribble faces in use, gzip API responses, and measure it

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #326](https://github.com/openbudgetfun/openbudget/pull/326)

- `openbudget_ui` no longer depends on `skribble_font_recursive`, whose pubspec registers all 129 Skribble faces (60 MB). It ships the 14 faces the theme letters with, trimmed of unused stylistic alternates by `tool/subset_fonts.sh` (2.9 MB, every character kept). Families now resolve as `packages/openbudget_ui/<family>`. Flutter web downloads every registered face before its first frame, so the web app's first load drops from 29.3 MB to 5.4 MB and its first frame on a slow 4G connection from 140 s to 26 s.
- `CompressionMiddleware` gzips endpoint results and web-server files for clients that accept it. Plan and transaction-list bodies shrink about tenfold.
- `appleid.auth.js` is deferred in `web/index.html`, and the app starts Apple sign-in and PostHog setup together instead of one after the other.
- `tools/perf/web_load.mjs` and `openbudget_server/test/benchmark/` measure load size, timings, statements and payloads; `docs/performance.md` records the numbers.
- `openbudget_site/tool/render_images.dart` reads the Gentle faces from the pub cache now that the workspace no longer resolves the full font package.

#### Make git hooks work across linked worktrees

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #278](https://github.com/openbudgetfun/openbudget/pull/278)

`devenv` now installs the prek hook shims with a config path relative to the
repository toplevel instead of an absolute path into whichever worktree
entered the shell last. Commits in any worktree run that worktree's own
`.pre-commit-config.yaml` and hook tools, and deleting one worktree no longer
breaks the hooks of the others. The commit-time analyze gate now runs the
exact command CI's `analyze` job uses.

### Continuous integration

#### Add protected Android review submission after a verified release

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #546](https://github.com/openbudgetfun/openbudget/pull/546)

Keep signing as the default. Owners can separately approve an exact release
for managed Google Play review and for Solana dApp Store submission, including
spend and public availability on approval. Retries use the original signed bytes.

#### Check approved shipped baselines before automatic store review

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #550](https://github.com/openbudgetfun/openbudget/pull/550)

Each protected destination verifies its own owner-approved release request and
archived evidence before signing and submission. Subsequent releases use the
shipped native baseline and any previous guest. Review remains disabled until
the owner pins compatible tools and approves delivery.

#### Gate internal iOS and Android updates on approved release evidence

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #551](https://github.com/openbudgetfun/openbudget/pull/551)

Add disabled internal delivery jobs with separate preparation and signing
runners, exact shipped baselines, private evidence transfer and replay checks.
Activation requires owner-approved internal native targets and pinned tooling.

#### Require owner approval of the release tree for automatic iOS review

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #545](https://github.com/openbudgetfun/openbudget/pull/545)

Keep signing-only behavior by default. The owner can preapprove the exact release tree
and declarations in protected environments. Automatic delivery retains the original IPA
on a pinned private volume and verifies its digest before upload or upload-free resume.

#### Add owner-approved Mac App Store review delivery

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #548](https://github.com/openbudgetfun/openbudget/pull/548)

A verified release can build and submit a sandboxed Mac installer after owner
onboarding and per-release approval. Public release stays manual. The existing
Developer ID download path is unchanged.

#### Verify the Play review outcome before recording completion

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #552](https://github.com/openbudgetfun/openbudget/pull/552)

Check the private SDK receipt against the signed Android bundle, distinguish
pending review from a manual publication hold, and warn when a build is
already live. Recheck owner approval before resolving Play credentials.

- **Version the Rust workspace root separately from private tooling and the site.**
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #480](https://github.com/openbudgetfun/openbudget/pull/480)
- **Include Nest artwork in release bot builds.** Generate the store icons and Play feature graphic when the release bot dispatches CI. Use the dispatched commit for both the checkout and artifact name.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #560](https://github.com/openbudgetfun/openbudget/pull/560)

#### Authenticate MonoChange release merges and resume interrupted store builds

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #544](https://github.com/openbudgetfun/openbudget/pull/544)

Verify the merged bot PR, release record, exact tag and build counter before signing.
Retries reuse a matching publication and skip successful signing jobs. Protected store
environments can opt into the LeptosKit bootstrap plan before resolving credentials.

### Changed

#### Set the OpenBudget 1.0.0 release version

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #503](https://github.com/openbudgetfun/openbudget/pull/503)

Prepare the stable OpenBudget 1.0.0 product release after the historical
changesets, without changing the member crate versions.
