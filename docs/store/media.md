# Store artwork and screenshots

Use the [Nest brand guide](../branding.md) for every locale. The mobile delivery jobs handle binaries. App Store Connect and Play listing media are separate. Changing a web guest cannot replace an installed launcher icon. Use a fresh native build for this change.

## Prepare the artwork

Download the `store-artwork-<commit>` artifact from the release PR’s CI run. Match the full commit to the reviewed head. A refresh creates a new candidate and invalidates the previous bundle. The artifact contains only artwork. Capture real screens separately.

To regenerate the artwork or capture screens, start with a clean checkout of the exact release candidate. Confirm the release PR includes Nest in `brand/mark.svg` and the app. If it predates Nest, wait for the release PR to refresh. Record its commit, version and build alongside the listing review. Run from the repository root with Node 22.12 or newer, npm and jq.

```sh
export NODE_PATH="$(mktemp -d)/node_modules"
npm install --prefix "$(dirname "$NODE_PATH")" --ignore-scripts --no-save sharp@0.35.5
out="$HOME/Artifacts/OpenBudget/store"
node tools/store/media.cjs export "$out"
```

The output folder includes the version, build number and full commit. The App Store takes the icon from the binary built with `brand/app-icon-ios.svg`. Compare it with `ios-icon.png` (1024 × 1024). Use `play-icon.png` (512 × 512) and `play-feature.png` (1024 × 500) in Play Console. The Android launcher uses the adaptive assets generated from `brand/app-icon-android.svg` and `brand/app-icon-android-mono.svg` on plum. Check the launcher on a clean install.

## Capture each platform separately

Install the matching simulator or emulator build from the reviewed source. Use a dedicated device with fabricated data and notifications disabled. Confirm the build number, app version and source revision. Capture each scene after its animation settles. Keep the app foregrounded and the keyboard closed.

| Scene     | What to look for                                                      |
| --------- | --------------------------------------------------------------------- |
| `welcome` | One Nest beside OpenBudget, the full headline and practice envelopes. |
| `plan`    | A populated example budget with clear totals and no clipped labels.   |
| `goals`   | A saved goal with the confirmation and Nest clear of the controls.    |
| `reflect` | A month without spending, with Nest resting beside the explanation.   |

Open the desired scene first. Set the device identifier from `xcrun simctl list devices booted` or `adb devices`. Run the matching command for each scene, changing the last argument. Use separate output roots for additional devices, appearances and locales.

```sh
node tools/store/media.cjs capture "$out" ios "$SIMULATOR_UDID" welcome
node tools/store/media.cjs capture "$out" android "$ANDROID_SERIAL" welcome
```

The tool checks the installed version and build, rejects blank captures and looks for Nest’s fur and tail on Welcome. It cannot verify the installed commit or identify every screen. Review every full-size PNG before use. Reject wrong screens, personal data, overlays, blank areas, doubled artwork and outdated designs. Keep original device pixels. Never substitute a web preview, paste Nest over an old capture or reuse a screenshot from the other platform.

## Before submission

Replace old media in each active listing, device family and locale. Inspect the rendered previews in App Store Connect and Google Play Console, including inherited screenshots and custom listings. Compare them with the candidate and check the store’s current size requirements. Keep all exports outside Git. Follow [the repository attachment rules](../../AGENTS.md) for PR review. These commands do not upload or publish anything.
