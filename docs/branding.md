# OpenBudget Brand Guide

OpenBudget looks like a two-colour zine about money. Use cream paper, white sheets, deep violet ink and flat spot colours. Draw interface details with the Skribble pen. Envelopes fill with ink, full ones are sealed with wax, and the one number to act on gets a highlighter swipe.

## The Mark

Nest is the OpenBudget squirrel. The curved orange tail wraps around a gold coin, with the front paw resting on its edge. Keep the sleeping pose for app icons, headers and sign-in screens. Envelopes represent budget categories. Retire the pink envelope and teal shadow from every product logo, including favicons, social cards and store listings. Nest is the character’s name. The product name stays OpenBudget.

Choose one mark per placement. Keep both appearances in the same layout slot. Native views must render a single drawing because they can lay out both copies of a pair hidden with browser CSS. When the product name is already visible, make the logo decorative. Give a standalone home link the accessible name “OpenBudget home”.

| File                     | Use                                                    |
| ------------------------ | ------------------------------------------------------ |
| `brand/mark.svg`         | Full-colour mark on light surfaces.                    |
| `brand/mark-night.svg`   | Brighter tail and outer fur for dark surfaces.         |
| `brand/mark-mono.svg`    | One ink with the eyes, coin and tail knocked out.      |
| `brand/mark-small.svg`   | Simplified favicon with heavier eyelids.               |
| `brand/lockup.svg`       | Nest beside the OpenBudget wordmark in Skribble Black. |
| `brand/lockup-night.svg` | Night mark and chalk wordmark.                         |
| `brand/lockup-mono.svg`  | One-colour lockup.                                     |

The public site embeds the lockups from `brand/` and copies the small mark as its favicon. Keep `assets/mark-small.svg` identical for the app.

### Nest in motion

Use `brand_mark` in `openbudget_kit_app/src/components/nest` for the static logo at 40 points and above, and `small_mark` below that. Where the logo and the name stand together, use `lockup`, or `small_lockup` in a tight row. Inside a budget the logo opens every layout: the small mark before the budget's name on phones and at the top of the rail, and `small_lockup` in the sidebar. The name is drawn from `brand/lockup.svg` in the text colour, never typed in the interface typeface. Use `Reaction::show` for a single gesture on arrival or in response to an action. Every gesture ends at the same resting pose. The status text carries the meaning even when motion is off or the screen reader skips the art.

- Nest waves on the welcome screen and in a new Money Guide conversation, then looks up while the guide responds.
- In Reflect, Nest takes a slow breath when the period has no spending.
- Nest hugs the coin after a goal is saved and celebrates when the practice budget is complete.
- On Plan, wait for a confirmed assignment before catching a coin. Celebrate when the last available money is assigned. Stay quiet for partial failures, undo, redo and transfers between categories.

When editing the paths or timing, review the descent, contact and tuck as stills. The coin passes outside the eye and in front of the face. The tail opens before contact. The paw stays in front of the coin and moves down with it before pulling it in. Keep this drawing order throughout the catch.

## Clear Space and Size

- Leave at least a quarter of the mark’s height clear on each side of a standalone mark or lockup.
- Use the full SVG at 40 px and above, the small SVG at 16–39 px and the lockup at 140 px or wider. Use the built-in component sizes for native headers.
- Keep the supplied padding in app icons. Let each platform apply its own mask. Check the circle, rounded square and squircle crops before shipping.

## Colour

Nest uses orange fur `#FF752C`, a gold coin `#FFBE00`, cream cheeks `#FFF0C6` and dark ink `#321633`. Preserve the separate night artwork on plum `#1A1530`. Never tint Nest to communicate a balance or an error.

The application palette lives in `openbudget_kit_app/src/theme.rs`. The following print colours are for the public website in `crates/site/public/styles.css`.

| Role                  | Day                           | Night     | Notes                                       |
| --------------------- | ----------------------------- | --------- | ------------------------------------------- |
| Page                  | `#FFF4DE`                     | `#140F26` | Sunny cream; deep violet stock at night.    |
| Sheet                 | `#FFFFFF`                     | `#1F1838` | Cards, fields and bars.                     |
| Ink                   | `#1A1233`                     | `#FFF6E5` | Every outline, figure and word.             |
| Muted ink             | `#5B4F7A`                     | `#C0B6DD` | Secondary text, still AA on page and sheet. |
| Hot pink (action)     | `#FF3D8B`                     | `#FF5C9E` | Primary stickers and actions. Carries ink.  |
| Pink text (brand)     | `#B8005A`                     | `#FF8DBA` | Pink that reads as text.                    |
| Teal (overprint)      | `#00C2A8`                     | `#1FE0C4` | The off-register second ink.                |
| Sunflower             | `#FFC400`                     | `#FFC400` | Highlighter and wax seals. Carries ink.     |
| Cobalt (review)       | `#2F45E0`                     | `#9FB2FF` | Review tone and focus rings.                |
| Sky, tangerine, lilac | `#5C8DFF` `#FF7A1F` `#A77BFF` |           | Extra spot inks for charts and badges.      |
| Funded                | `#0A7040`                     | `#5FE3A0` | With wash `#C2F5D5` / `#10402B`.            |
| Overspent             | `#BA1E15`                     | `#FF8C7A` | With wash `#FFD6CC` / `#4A1B17`.            |
| Underfunded           | `#8A5000`                     | `#FFC94D` | With wash `#FFE58A` / `#43320A`.            |

The six spot inks (pink, teal, sunflower, sky or cobalt, tangerine, lilac) are the chart and badge series, in that order; each carries the action label at AA.

## Type

The native faces are declared in `leptoskit.toml`. Run `python3 tools/fonts.py --check` to check web subsets against the fonts in `assets/fonts/`.

## Flourishes

Flourishes are decoration on a screen that is already complete at rest. Every one is silent to screen readers, and with reduced motion it simply appears in its final state.

- **Scribble underline** under section titles, drawn on left to right.
- **Highlighter swipe** behind the one figure to act on: ready to assign.
- **Spot doodles**: a Skribble doodle that draws itself over a blot of spot ink, leading every empty state.
- **Wax seal** on a full envelope, and a **postmark** for anything finished.
- **Currency stamps**: each currency is a perforated postage stamp in its own spot ink.
- **Ink burst**: spot-ink confetti when money lands, never on page load.
- **Ink wipe** page transitions on Android, web and desktop; iOS and macOS keep the native slide (and swipe back) with an inked edge.
- **Sticker buttons** with a hard print shadow they press into.

## Platform Assets

App icons use `[app.icons]` in `leptoskit.toml` and sit on the opaque plum night tile `#1A1530` on phones, tablets, Macs and saved web pages, so the app looks the same wherever it is installed.

| File                              | Use                                                                                                          |
| --------------------------------- | ------------------------------------------------------------------------------------------------------------ |
| `brand/app-icon-ios.svg`          | Full-bleed tile for iOS, the store icons and the web app's touch icon. The night mark spans 76% of the tile. |
| `brand/app-icon-macos.svg`        | The 824pt macOS squircle with its shadow and the same proportions.                                           |
| `brand/app-icon-android.svg`      | The adaptive icon's foreground over plum. The mark spans 84% of the launcher's circle.                       |
| `brand/app-icon-android-mono.svg` | The one-colour mark with the same margins, for themed icons.                                                 |

Android 13 and later take the themed icon from `android/app/src/main/res/mipmap-anydpi-v33/ic_launcher.xml`, because LeptosKit 0.5.1 leaves the one-colour layer out of the icon it generates.

Windows, Linux and the browser extension derive theirs from `brand/mark.svg`. The public website keeps its social preview and touch icon in `crates/site/public/`.

### The splash

Nest opens the app on iOS and Android. The system shows the resting night mark on plum from the tap (`[app.launch_screen]` in `leptoskit.toml`), in day and night appearance alike. The app's first frame draws the same picture in the same place, so the still image wakes up: Nest tosses the coin, catches it, the name lands letter by letter in Skribble Black and the pink squiggle underlines it. The plum then closes around Nest onto the first screen.

- The mark is complete at 1.04 seconds. The splash leaves then if the app has a screen to show, and waits for it otherwise, with Nest breathing slowly. It gives up after 8 seconds and shows the app as it is.
- With reduced motion, the still mark covers the load and is gone when the app is ready.
- It is silent to screen readers.
- `ios/App.swift` and `android/app/src/main/java/SplashOverlay.kt` play it outside the app's own code, so it stays smooth while the app starts behind it. `openbudget_kit_app/src/services/splash.rs` tells them when the first screen is ready.
- `tools/brand/splash.cjs` holds the motion and draws every layer from `brand/mark-night.svg` and `brand/lockup-night.svg`. Never edit `assets/splash.json` or the `splash_*.xml` drawables by hand.

While a saved sign-in is still being checked after that, and on the web, the opening screen shows the resting mark with “Opening OpenBudget…” beneath it.

### Changing the logo

1. Update the master SVGs in `brand/`, the matching lockups and app icon wrappers. Preserve the outlined wordmark and the 200 × 200 mark coordinate system.
2. Update the shared native drawing in `openbudget_kit_app/src/components/nest/art.rs` and both copies of the small mark. Refresh the 180 × 180 touch icon and 1200 × 630 social card, including the card description in `crates/site/src/main.rs`.
3. Run `node tools/brand/splash.cjs write` to redraw the splash, then `node tools/store/media.cjs check`. Watch a cold start on an iPhone and an Android phone. Inspect the app at small and large text sizes in both appearances, with motion on and off. Follow the [store media checklist](store/media.md) to replace artwork and captures for the same release.

## Emails

OpenBudget's own emails are letters, laid out in [`crates/mail`](../crates/mail/). The lockup is the return address, top left, and a perforated stamp sits top right. The stamp's value is how long the letter is good for: “15 min” on a code, “7 days” on an invitation. The sheet, ink and page use the website's day and night colours above.

| Email                    | Spot colour | Stamp                  |
| ------------------------ | ----------- | ---------------------- |
| Verification code        | Sunflower   | Minutes the code lasts |
| Password reset code      | Lilac       | Minutes the code lasts |
| Account already exists   | Sky         | “@ on file”            |
| Invitation to a budget   | Teal        | Days the invite lasts  |
| Notice deadline reminder | Tangerine   | Days left              |
| Account deleted          | Hot pink    | “Closed”               |

- Use one spot colour per email. It fills the stamp, the airmail edge, the print shadow, the highlighter and the button, and the words on it stay in deep ink.
- Give each email one main action, a line under the sheet saying why the person got it, and plain text that reads well by itself. Code emails have no links.
- Rest the layout on table cells, solid colours and borders. Stripes, shadows and hand-drawn corners are extras that a client can drop.
- Invoices and their reminders carry the business's name, logo and colour on neutral greys. OpenBudget is the last line, with the lockup.

Email clients do not draw SVG, so `assets/email-lockup.png` and `assets/email-lockup-night.png` are drawn from the lockups at twice their size, with their clear space, and the server answers for them at `/assets/`. Emails already sent keep loading them: never rename or remove either file. The day one has a solid white ground because some apps darken an email without asking for its night colours. To redraw them:

```sh
rsvg-convert -w 336 brand/lockup.svg | magick -size 368x104 xc:white - \
  -gravity center -composite -colors 64 -strip PNG8:assets/email-lockup.png
rsvg-convert -w 336 brand/lockup-night.svg | magick -size 368x104 xc:none - \
  -gravity center -composite -strip PNG32:assets/email-lockup-night.png
```

Run `cargo run --locked -p openbudget-mail --example gallery` and open the page it names to see every email light, dark, on a phone, wide, with images off and as plain text.

## Voice

OpenBudget talks like a friend who keeps a tidy ledger: plain, warm and specific about money.

- Say what happened and what to do next: "Groceries is £12 over. Move money from Eating Out?"
- Name real amounts, real envelopes and real dates rather than abstractions.
- Calm, never alarmed; encouraging, never cute. No exclamation marks about money.
- AI suggestions are guidance, not regulated advice, and say so.

## Do and Don't

- **Do** put the paper mark on cream or white, and the night mark on dark grounds.
- **Do** use the one-colour mark wherever only one ink is available.
- **Do** preserve the tilt of the head and the sweep of the tail.
- **Do** let vivid inks fill shapes, and keep words in the deep ink on them.
- **Don't** recolour the fur or coin, add gradients or soft shadows, or redraw the outline.
- **Don't** rotate, stretch, or set the wordmark in another typeface.
- **Don't** use the full mark below 40 px; switch to `mark-small.svg`.
- **Don't** set text in a spot ink on paper, except the pink text and tone colours made for it.

## Naming Rule

OpenBudget is the only product name allowed in active code, UI text, docs, comments, design files, assets, and examples.

### Required Naming

- Use `OpenBudget` for product display text.
- Use `OpenBudget` as the root for new symbols and file names when naming is product-related.
- Prefer neutral wording such as `budgeting app`, `app`, or `product` when product naming is not needed.

### Disallowed Naming

- `YNAB`
- `Ynab`
- `ynab`
- `You Need A Budget`

### Historical Exception

Historical release notes in `.changeset/` may contain legacy naming that should remain unchanged for history tracking. Do not reuse those terms in new implementation work.
