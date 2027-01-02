# What's new in OpenBudget

The changes you will notice in the app, newest first. Developer notes live in
[CHANGELOG.md](CHANGELOG.md).

## [1.5.0](https://github.com/openbudgetfun/openbudget/releases/tag/v1.5.0) (2027-01-02)

Grouped release for `openbudget`.

### New

#### Sort your payments like the day's post

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #654](https://github.com/openbudgetfun/openbudget/pull/654)

Payments with no envelope now wait in one place, as a pile of letters: one for each payee, with what they came to and the latest few. "Always Groceries" puts them all in Groceries and sends later ones there too. "Just these 14" moves only those. When OpenBudget is only guessing, from a similar name or the bank's own category, "Just these" comes first, and you can always choose another envelope or leave a letter for later.

Undo is under the letter after every press, and it takes back the rule as well. The arrow keys turn the letters, Enter files the one in front of you and U undoes.

"Already sorted" shows what was put away without you picking each envelope, and whether your rule, your earlier choices or your AI put it there. Take back any pile that is wrong.

The Plan says how many letters wait, and says nothing when there are none. You can also get there from More, and from "Uncategorised" in an account's list.

- **See what is new, and pick what you hear about.** A bell at the top of the app shows how many notifications are new. They tell you when a bill or a fine is coming up, a category went over budget, transactions wait to be sorted, a bank connection stopped, or someone shared a budget with you. Open one to go straight to it, or mark them all as read. Each kind has its own switch under Notifications. They never include amounts, and nothing is sent to your phone or browser yet.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #667](https://github.com/openbudgetfun/openbudget/pull/667)
- **Protect your account with a passkey or authenticator app.** In Account settings, choose **Manage verification** to turn on two-step verification. You can sign in directly with a passkey on supported devices, or use a passkey or authenticator code after a password, Apple or Google. Save your one-time recovery codes somewhere private in case you lose your device. Your sign-in stays the same until you add a method.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #672](https://github.com/openbudgetfun/openbudget/pull/672)
- **Import two years of bank history at once.** Import a bank CSV of up to 10,000 rows or 4 MB in one go, where it used to stop at 1,000 rows and 1 MB. Duplicates and the categories OpenBudget already knows are now looked up for the whole statement together, not one row at a time. You can watch a long import move along, and "Remove these" still takes out exactly the transactions it added.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #674](https://github.com/openbudgetfun/openbudget/pull/674)

### Fixed

- **Find Account settings faster.** Open Account settings just above Sign out in the sidebar, even when it’s collapsed. On a phone, tap More and look at the top of the page. You can check who’s signed in, change your password or export your budgets there.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #670](https://github.com/openbudgetfun/openbudget/pull/670)
- **Open your first reports together.** Net worth and crypto breakdown could fail to load when you opened them together for the first time. Both now use the same saved reporting currency, even if you later delete your first budget.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #673](https://github.com/openbudgetfun/openbudget/pull/673)
- **Large text stays on the page.** With large text on a phone, some words ran out of their box or off the screen, and on the Plan the names of your categories could disappear. Now the words on Plan, Accounts, Reflect and More wrap, or move to a line of their own. Nothing changes at the usual text size.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #659](https://github.com/openbudgetfun/openbudget/pull/659)
- **The bars at the top and bottom of a phone hold large text.** With large text, "Hide amounts" covered your budget's name, and the names under the icons at the bottom ran together. Now the action moves to its own line, and at the bottom the page you are on keeps its name while the rest show their icons.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #657](https://github.com/openbudgetfun/openbudget/pull/657)
- **Sign in after changing your password.** OpenBudget now signs you in after it confirms that you reset your password or added one for the first time. If the connection drops or your code no longer works, you can try signing in with your new password or request a fresh code.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #669](https://github.com/openbudgetfun/openbudget/pull/669)
- **The Money guide suggests a tax category when it is clear.** Asked for the tax category of a payment such as "Office supplies", the Money guide often held back and asked for the receipt first. It now suggests the category and says which receipt or invoice to keep. Nothing changes until you apply the suggestion. When it is unclear what a payment was for, the guide still asks and suggests nothing.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #660](https://github.com/openbudgetfun/openbudget/pull/660)
- **OpenBudget goes straight to your screen after an update.** You can sign in, follow a link or get back to your budget without closing release notes first. Open **What's new** in Settings whenever you're ready. The action shows the new version until you read it.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #671](https://github.com/openbudgetfun/openbudget/pull/671)

## [1.4.0](https://github.com/openbudgetfun/openbudget/releases/tag/v1.4.0) (2026-12-30)

Grouped release for `openbudget`.

### New

#### Link a bank to an account you already have

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #621](https://github.com/openbudgetfun/openbudget/pull/621)

A linked bank account can now update an account you made yourself. Entries you typed that match the bank's are kept as yours instead of appearing twice, and one that could be either is left for you to answer.

Transactions from before an account's opening balance are kept as history. They show in the account, in search and in Reflect, and they never change today's balance or your plan. When the bank settles a payment for a different amount or reverses it, the same entry follows, unless you edited it or reconciled it.

#### Connect more banks with a setup token

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #650](https://github.com/openbudgetfun/openbudget/pull/650)

"Choose your bank" now also offers "With a bank token". Another company, such as SimpleFIN Bridge in the US and Canada, reads your bank and gives you a setup token, and you paste it into OpenBudget once. Your transactions then arrive on their own. OpenBudget charges nothing for this. You sign up with that company and pay it yourself, and the form links to its prices.

The form explains each step, asks what type each account is, and asks before it updates an account you already have. It then shows how each connection is doing, and what one bank or account needs is shown beside it. The same steps are at `/banks/token` and in `docs/connect/token.md`. Servers that do not accept tokens do not show any of this.

- **Emails that look like OpenBudget.** Codes, invitations, deadline reminders and account notices now arrive as proper OpenBudget letters, with Nest at the top and a stamp showing how long you have. Codes are large and easy to copy, invitations have a button, and deadline reminders link to the notice and say how to turn them off. Every email also has a dark version. Invoices you send keep your own name, logo and colour, and your colour now stays readable in dark mode too.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #632](https://github.com/openbudgetfun/openbudget/pull/632)

#### Link your own Monzo

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #625](https://github.com/openbudgetfun/openbudget/pull/625)

Where it is offered, you can link your own Monzo account with a developer client you make for yourself. Every transaction Monzo still has is fetched as soon as you approve in the Monzo app, and new ones follow on their own. Money moved in and out of pots and declined payments are left out, and a payment made in another currency keeps both amounts.

The client's secret and Monzo's tokens are stored sealed. Disconnecting, or deleting the budget or the account, removes them and logs out at Monzo; what was already imported stays.

#### Connect Monzo and reconcile in one press

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #638](https://github.com/openbudgetfun/openbudget/pull/638)

"Choose your bank" lists the banks of your country, most popular first, and says for each whether it connects automatically or by importing a file. Monzo can be connected with a key you make yourself, which is free. The form explains every step for someone who has never seen a developer page, from what to type at Monzo to the approval on your phone, and your transactions then arrive while you watch. The same steps are at `/banks/monzo` and in `docs/connect/monzo.md`.

A linked account now says when it last updated, with Update now, Reconnect when the bank has ended access, and Disconnect. Reconcile on a linked account updates it, compares it with the bank's own balance and finishes when the two agree. When they do not, it shows the difference and what is likely behind it, and adds an adjustment only when you say so. An entry that might be a payment still waiting for your answer stays open until you have given it.

- **Work out a sum in any number you type.** Every amount, count and percentage in OpenBudget now takes a sum, such as `12*3` or `40+15.50`: transactions and their splits, transfers, targets, goals, What if figures, invoices, receipts, book entries, valuations and tax answers. It also steps up and down with the arrow keys on a wide screen. On a phone, tap a number to open the app's own keypad.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #627](https://github.com/openbudgetfun/openbudget/pull/627)
- **Use OpenBudget from your terminal.** The new `openbudget` command signs you in, adds OpenBudget to Claude Code, Codex, OpenCode, Gemini CLI, Cursor or VS Code, and shows your accounts, envelopes and transactions. You can also add what you just spent with `openbudget add 12.50 Tesco`.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #616](https://github.com/openbudgetfun/openbudget/pull/616)

#### Payments go into their usual envelope

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #645](https://github.com/openbudgetfun/openbudget/pull/645)

When a payment arrives from your bank and you have always put that payee in the same envelope, on at least three different days, OpenBudget now puts it there for you. A rule for the payee still comes first. A payee you use for different things, an unusually large payment and anything new wait for you. So does a payee whose rule points at an envelope you have hidden.

Each payment OpenBudget puts away is marked, and it can be taken out again, one at a time or all together. What a connected AI app with full control puts away carries its own mark and can be taken out the same way. OpenBudget learns only from your own choices.

Connected AI apps and the Money guide can now list the payments with no envelope and suggest where they go. Nothing moves until you say yes, unless you gave the app full control.

#### Setting up a budget is in colour

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #615](https://github.com/openbudgetfun/openbudget/pull/615)

- Each step has its own colour, on its card and in the list of steps.
- Each group of categories is its own coloured card, and each category wears the colour it will have on your Plan. Untick one and its colour goes.
- Who the budget is for, and the kind of your first account, are choices of pictures, each in its own colour.

- **Use OpenBudget in your terminal.** The desktop apps come with the `openbudget` command. Copy one line from **More → Connected AI apps** and paste it into your terminal, and you can connect an AI app to your budget, or check and add spending, from there.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #629](https://github.com/openbudgetfun/openbudget/pull/629)

#### Let your own AI into your budget with a letter

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #639](https://github.com/openbudgetfun/openbudget/pull/639)

Your AI is a new page in the sidebar, and under More on a phone. Every AI app you have connected is a letter that says what it may do, when it connected and when it was last here. An app picks its own name, so each letter says the name is what the app calls itself. Tear a letter up and that app is out at once. Under them is a blank letter: pick Claude, ChatGPT, Gemini, Claude Code, Codex, OpenCode, Cursor or another app, and you get only the steps that app needs. Keep that page open and it tells you when your AI has arrived.

This replaces Connected AI apps in More. Access tokens are now under "another app". Connecting your own AI is free on every plan.

### Improved

- **Clearer checkboxes.** A ticked box is brighter in light mode, with a dark tick and an edge in its own colour, in place of white on violet inside a near-black outline. In both light and dark the tick is smaller and keeps clear of the edge. The dot on a chosen option loses its near-black outline in light mode too.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #649](https://github.com/openbudgetfun/openbudget/pull/649)

#### Choices line up when you set up a budget or add an account

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #647](https://github.com/openbudgetfun/openbudget/pull/647)

- The dot on each kind of account sits in the same corner of its picture, and the pictures stay level when a name takes two lines.
- Currencies sit in even columns, so their dots and codes line up. There are fewer columns when your text is large, and nothing is cut off.

### Fixed

- **Settings shows the right version and what changed in it.** Settings, on the web and in the apps, said "Version 0.1.0" whatever you had installed, and "What's new" showed notes written for that first version. Both now show the release you are using. After an update, "What's new" opens once with that release's changes.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #636](https://github.com/openbudgetfun/openbudget/pull/636)
- **See when an app returns to your own computer.** When you connect an app that runs on your computer, the connect screen now says that it returns to a program on this computer. For some apps it showed an address, such as 127.0.0.1, instead.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #616](https://github.com/openbudgetfun/openbudget/pull/616)
- **Bold words in Money Guide's replies are bold in the browser.** In the browser, words a reply marked as bold looked the same as the words around them. They are bold now.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #642](https://github.com/openbudgetfun/openbudget/pull/642)
- **Money Guide's message box shows all of what you type.** On wide screens the box cut off everything after the first line or two. It now grows with your message, scrolls once it is about four lines tall, and shrinks again when you delete the text or send it.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #633](https://github.com/openbudgetfun/openbudget/pull/633)
- **Say which AI app made a saved view.** A view saved by a connected AI app now shows that app's name, such as Claude. Until now it always said "an AI app". Views saved with an access token already showed the token's name. Views saved before this change keep the old wording.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #623](https://github.com/openbudgetfun/openbudget/pull/623)
- **Tax details fit beside a transaction.** In a browser, choosing a transaction's tax category could make its details wider than the panel or the phone's screen, so amounts, buttons and most of the number pad ran off the right edge. Long category descriptions and codes now wrap, and everything fits.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #643](https://github.com/openbudgetfun/openbudget/pull/643)

## [1.3.0](https://github.com/openbudgetfun/openbudget/releases/tag/v1.3.0) (2026-12-29)

Grouped release for `openbudget`.

### New

#### Work out a sum as you type an amount

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #613](https://github.com/openbudgetfun/openbudget/pull/613)

Type a sum such as `1000+100` or `90*1.175` and OpenBudget works it out when you leave the field or press Enter, and shows what it comes to while you type. Start with `+` or `-` to change the amount already there. On a wide screen, small buttons and the up and down arrows change an amount by one, or by ten with Shift. On a phone, the keypad has `+`, `−`, `×` and `÷`.

It works when you assign or move money on the Plan, reconcile an account, add something recurring, or type the first balance of a new account.

#### Taxes asks where you pay tax

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #620](https://github.com/openbudgetfun/openbudget/pull/620)

OpenBudget used to guess your country from your browser's language, so an American English browser in London could show US taxes. Setting up a budget and Taxes now ask where you pay tax, and no country's dates, rates or figures show until you answer. You can also decide later.

If you owe tax in more than one country, you can add each one and say how. OpenBudget works out your main country and tells you plainly which others it can't work out yet. If you had already saved a tax profile, your country carries over.

A new budget's suggested currency now goes by your time zone instead of your browser's language.

- **Link your bank while you set up a budget.** The second step of a new budget, "Your money today", offers "Link your bank" where bank linking covers your country. Your accounts come in with their balances and transactions, each in its own currency, and nothing you typed is lost on the way to your bank and back. Typing an account by hand and skipping the step still work, also after a link that was cancelled or failed.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #619](https://github.com/openbudgetfun/openbudget/pull/619)

### Fixed

- **Money Guide opens on the web again.** Opening Money Guide in a browser froze OpenBudget: the guide stayed empty and nothing in the sidebar worked until you refreshed the page. It now opens, and you can leave it like any other page.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #609](https://github.com/openbudgetfun/openbudget/pull/609)

#### The Plan page scrolls as one page

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #618](https://github.com/openbudgetfun/openbudget/pull/618)

On the web, the month and Ready to assign now stay at the top of the Plan while everything under them, tips included, scrolls together. The column headings stay in view above your categories, and the wheel works wherever the pointer is on the page. In a very short window the top bar scrolls away too.

The tick on a finished "Your first payday" step now shows in dark mode.

On a computer, the highlight behind an Available amount no longer runs into the Activity beside it: each column makes room for its longest amount.

- **Setting up a budget is clearer about currency.** Setup now asks for your main currency, which your totals show in, and lets your first account have a currency of its own. Each choice shows its symbol, such as GBP (£). Labels also sit further from their fields, so the outline around the field you are typing in no longer touches them.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #610](https://github.com/openbudgetfun/openbudget/pull/610)
- **Cards keep their drawn edge clear of what they hold.** On a tall card, such as the last step of setting up a budget, the drawn edge wobbled into the first words and through the button. It now stays at the rim however tall the card is, and the sign-in, sign-up and setup cards have more room above and below.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #612](https://github.com/openbudgetfun/openbudget/pull/612)

## [1.2.1](https://github.com/openbudgetfun/openbudget/releases/tag/v1.2.1) (2026-12-28)

Grouped release for `openbudget`.

### Fixed

- **Creating an account and signing in work on openbudget.fun.** On openbudget.fun the browser could not reach OpenBudget when you tried to create an account or sign in. The web app now talks to the address you opened it from.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #603](https://github.com/openbudgetfun/openbudget/pull/603)

## [1.2.0](https://github.com/openbudgetfun/openbudget/releases/tag/v1.2.0) (2026-12-28)

Grouped release for `openbudget`.

### New

- **Cut spending meter, a fines timeline and goal pace.** Cut spending leads with the monthly saving, a meter to the target, and before and recent spending on one scale. Each fine shows today, every price rise and every deadline on one timeline, with a wide-screen list of what's coming up across notices. Goal cards show their pace, where next month puts them, and the totals above.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #589](https://github.com/openbudgetfun/openbudget/pull/589)
- **Design round 11: Plans Free card, wider entry drawer, warm light paper, outlined options.** The Plans page starts with what comes free. The Books entry drawer is wider, with account codes inline and Reverse entry after the lines, and waiting bank lines show Book as a button. Rules and Import cards are stickers in their category or method colour, Payees offers Set category, light mode uses a warm paper tone, and short options are outlined tiles with a clean radio dot.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #582](https://github.com/openbudgetfun/openbudget/pull/582)
- **Design round 12: widget example chart, full-width plans, Books chart on phone, danger button.** The empty widget preview shows a labelled example chart, plan cards take the full width on desktop, and a new schedule's amount is the big figure of its sheet. Books shows its monthly chart on phones, entry lines keep the account code beside the name, fines price stages stand on one baseline, and deleting an account starts with downloading your data and uses a drawn danger button. Headline labels lose the marker stroke, the More grid uses four columns, and empty-page previews are drawn stickers.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #584](https://github.com/openbudgetfun/openbudget/pull/584)

#### Design round 13: Plans, tax dates, invoices, entries and gallery previews

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #585](https://github.com/openbudgetfun/openbudget/pull/585)

- Plans: Free reads "No charge" and is marked as your plan. The chosen card shows its included usage. When nothing is on sale here, that notice comes first on wide screens.
- Taxes: deadline cards are shorter, with the date beside the tags. The profile Save sits at the form's edge.
- Invoices: the three steps run the full width under the first-invoice card and the sample invoice.
- Books: the entry footer leaves out two zero totals.
- Plan: Jump to a category groups categories under their plan groups.
- Recurring: the amount is always large.
- The gallery and dashboard previews fade out smoothly at the bottom.
- The widget example uses one colour on a drawn baseline.
- The budgets page keeps the delete link quiet.

#### Design round 14: one input style, tax dates on the Plan, rules and previews

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #586](https://github.com/openbudgetfun/openbudget/pull/586)

- Every typed-in field is drawn as the same white box with a firm edge. This includes the entry account picker.
- On a business budget, the wide Plan rail lists tax dates in the next 45 days.
- Tax deadline countdown chips are filled, so they stand out on a card of the same colour.
- Rules shows a "Your rules" section. With no rules yet, "Add all" is the main action.
- Gallery and dashboard previews are taller, with a softer fade. The starter's progress label is shorter.
- Phone empty-page cards set a small picture beside the words.
- On phones, the dashboards Gallery button is a link.
- On phones, Fines' "Scan a letter" stays inside the column.
- The inline add-transaction Save is larger.

#### Plans compare side by side, Move all, and phone pictures for widget starters

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #587](https://github.com/openbudgetfun/openbudget/pull/587)

- Plans: a wide screen shows a table comparing Free, Plus and Private.
- Move money: destinations sit under their plan groups, and "Move all" fills in the whole amount.
- Dashboards: starters show their pictures on phones too.
- Make a widget: the example chart leads the page on phones, and its figures no longer touch the title.
- Register: categories are written in ink beside a mark in their colour.
- Goals: the progress bar matches its percentage.
- Transaction panel: Edit is the panel's main action.

#### Drawn widget controls, a clearer Fines summary and stronger contrast

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #588](https://github.com/openbudgetfun/openbudget/pull/588)

- Widgets: buttons, dropdowns and dates get the app's drawn outline, and a primary button is lifted like the app's own.
- Plans: where nothing is sold, each paid card says "Not on sale here yet" instead of a banner across the page.
- Fines and fees: the summary leads with what was paid; how it is worked out opens on request.
- Recurring: money coming in this month shows when it arrives.
- Category panel: one primary action, assigning what the target needs or Quick budget.
- Plan: categories without a target no longer add a "No target" line on phones.
- Entries: why an entry cannot be posted yet sits above the buttons.
- Buttons that cannot be pressed yet keep a tint of the brand colour.
- Options to choose from have a visible outline, and the overspent red is darker so it reads on pink.
- Not found offers one way back, to your budgets. Delete account puts its two buttons side by side.
- Gallery: taller tabs, and the last one is called "People you hid".

#### Payees as a table, denser register rows, and tidier phone screens

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #577](https://github.com/openbudgetfun/openbudget/pull/577)

- On a wide screen, Payees is a table with each payee's default category, the last 12 months' money out and in, how many payments, and when it was last used. On a phone, a payee without a default shows its year instead.
- The register's rows are shorter on desktop, so more transactions fit on screen.
- The transaction panel shows tax as its own field and flags as one row of colour swatches.
- Your budgets gathers Archived budgets, Delete a budget, account deletion and Sign out into one row at the foot of the page.
- On a phone, Plan fits Age of money, Breakdown and Month tools on one line, and its two alert chips on another; Jot offers two more examples.
- Plainer Taxes copy, UK spelling for "uncategorised", "Top-up" on recurring top-ups, no empty Payee row on a schedule, a trophy for the footballer idea, and account deletion that says it removes the transactions too.
- Gallery cards show each widget drawn with made-up figures, so you can see its look before opening it. Opening a card still lists what it can do before you add it.
- Make a widget offers its ideas as full-width rows with an icon each, and shows a tall drawn card where the widget will appear.
- Account settings puts password, your data and deletion on their own drawn cards, in two columns on a wide screen.
- Text links line up with the text around them, and big headings leave room for letters like "y" on iPhone.
- Dashboards with nothing on them yet show three of OpenBudget's own widgets, drawn, on a wide screen. Each opens in the gallery first.
- Tax profile shows what your answers change beside the questions on a wide screen.
- Plans marks the selected plan once, and payment buttons that cannot be used look switched off.
- What if I bought… shows where its answer will appear, and the interest rate box says a typical rate is used when it is left empty.
- Cut spending lines up its figures and shows a bar for each saving.
- Gallery and starter cards each draw on their own colour, and the gallery's last tab is called "Hidden authors".
- Cut spending bars fill with what was saved, so a cut to nothing reads as a full bar.
- Deleting your account marks budgets that stay with other people differently from what is removed.
- Net worth on the budgets page shows what is owed without a minus sign.
- A book entry that cannot be posted yet looks switched off in dark mode too.

#### Goal cards with progress, a worked What-if example, and a net worth card

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #579](https://github.com/openbudgetfun/openbudget/pull/579)

- Goals shows each saved goal as a card with a progress bar, and a faint card before the first one.
- What if I bought… opens on a wide screen with an example home already worked out against your own cash, and says so until you change a figure.
- The budgets page puts net worth on a card with a bar of what is held against what is owed, and keeps Hide amounts beside New budget.
- Sign-up and password reset titles fit on one line on a desktop; the reset page is now called "Reset password".
- Adding a transaction on a phone shows one row of payees while the keypad is up, so the rows under them stay in view.
- Taxes puts its setup on a card with the budget's country and filing type.
- The Plan's credit card payments take less room, and bank line descriptions wrap instead of being cut off on a phone.
- The widget pictures on gallery and starter cards switch their own controls off, so the Tab key moves from card to card.

#### Gallery tabs as one control; Move sheet keypad folds away; quieter new entry form

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #591](https://github.com/openbudgetfun/openbudget/pull/591)

- The gallery's Browse, Yours and Hidden tabs sit in one segmented control, and "People you hid" is now "Hidden".
- The page-not-found screen centres the mascot and the way back under the title.
- The Move sheet is titled "Move from …". Its two fields share one label style, and on a phone the keypad stays folded until the amount is tapped or a destination is chosen, so more destinations show.
- A new journal entry shows no faults before anything is typed, and the Post entry button no longer fades below a readable contrast.
- Jot's palette and the light sheet dim carry the brand's ink.

#### The Money guide answers with widgets and buttons that fit

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #590](https://github.com/openbudgetfun/openbudget/pull/590)

- Ask the guide about your bills, a goal or what is left to spend, and it shows a widget for it, on the envelope or amount you named. It can also offer buttons that open the right screen.
- Eight more ready-made widgets, twenty in all, and a widget's button can open any of seventeen screens.
- Guide replies are shorter, show headings, lists and bold text properly, and the page moves to each new reply.
- A busy AI service, or one that answers with nothing, is asked again before the guide gives up. When the widget builder is slow the guide says so instead of keeping you waiting.
- Adding or keeping a widget takes you to it on its dashboard, and what you choose in a widget's settings stays while you use the app.
- Money that was already in an account when you added it no longer counts as that month's income or spending in Reflect, widgets and "Cost to be me". The Ready to assign breakdown shows it on a line of its own.
- A widget that adds or moves money asks which envelope it is for when nothing says so, rather than starting on the first one.
- On a phone, a text box in a pop-up sheet is ready to type in after one tap, and its button works the first time.
- Typing quickly into a box on a phone no longer mixes up the letters or digits, the guide's message box grows with what you write, and VoiceOver finds every part of a page you come back to.
- Widgets: long sentences wrap, tiles side by side are one height, tick boxes suit dark mode, and every box has a clear outline.
- On iPhone, a card in the gallery is as tall as what it says instead of filling many screens, and VoiceOver reads totals and rows of figures it used to pass over.
- The guide never says a widget is there without showing it, and asked where something is, it answers in a sentence with a button that goes there.
- Taxes opens in the iPhone, Android and desktop apps. It used to stop the app.
- Accounts shows the new balances after you spend or move money with a widget, or on another device, whichever screen was open when it happened.
- A page on iPhone that gets shorter, such as the guide after you choose a widget's settings, no longer leaves empty space below it.
- A button that cannot be pressed yet looks pale in the iPhone, Android and desktop apps, as it already did in a browser, and a widget's settings say in words that an answer is missing.
- While a sheet is open, VoiceOver on iPhone stays inside it.
- Averages and comparisons in widgets start from the month the budget began, so a new budget's usual month is no longer too low.

- **Jot shows where the month went on a phone; payees take a suggested category.** On a phone, an empty Jot lists the categories with the most spending this month. A tap writes the category's name, and the amount comes next. On Payees, a payee whose spending went to one category shows that category as a chip, and one press makes it the default.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #589](https://github.com/openbudgetfun/openbudget/pull/589)
- **Welcome headline on two lines, with a changing currency code.** "Give your GBP a job." The code is bold, and a blinking cursor deletes it and types the next a few times, picked at random but weighted toward the visitor's own currency and the instance's (`OPENBUDGET_INSTANCE_CURRENCY`, GBP by default), with USD, EUR, BTC, ETH, SOL and others in the mix, then settles on the visitor's own. It stays still for people who ask for less motion.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #589](https://github.com/openbudgetfun/openbudget/pull/589)
- **What-if: cash rows that add up, exact rates, and where the payments go.** The home what-if lists the deposit, stamp duty and other fees separately, so "Cash needed on the day" is their sum. Rates show to the hundredth. A stacked chart shows, year by year, how much of the payments repays the loan and how much is interest, with the fixed-rate years flagged.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #589](https://github.com/openbudgetfun/openbudget/pull/589)

### Improved

#### Wake Nest when the iPhone and Android apps open

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #573](https://github.com/openbudgetfun/openbudget/pull/573)

The phone apps now open on Nest asleep on plum. Nest wakes, tosses the gold coin and catches it, the OpenBudget name lands beneath it and the app opens out from behind. The splash plays while the app loads, and it stays still when you ask your phone for less motion.

The app icon is the same plum tile with a larger Nest on iPhone, Android and Mac, and Android's themed icon uses the one-colour mark. Inside the app, the logo now stands beside the OpenBudget name in its own lettering on the welcome screen, in the sidebar and above your budgets, stays crisp at small sizes, and also appears while the app opens, on Plus, on a new budget and on pages that aren't found.

- **See Nest on every screen of your budget.** The logo now stands beside your budget's name at the top of the phone app, and at the top of the narrow menu on tablets. The sidebar gives it more room, and the colours of the budget switcher and the section you are in stay inside their hand-drawn edges.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #581](https://github.com/openbudgetfun/openbudget/pull/581)
- **See the full logo when you sign in.** Signing in, creating an account, resetting your password, joining a budget and connecting an AI app now open with Nest and the OpenBudget name together, as the welcome screen does. Nest is a little larger in the phone's top bar, and the sidebar logo lines up with the budget switcher.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #583](https://github.com/openbudgetfun/openbudget/pull/583)

### Fixed

#### Boxed text fields, a fixed budgets page, calmer tax dates and clearer gallery previews

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #580](https://github.com/openbudgetfun/openbudget/pull/580)

- Every labelled text field is now a white box with a firm edge, so places to type stand out on coloured cards.
- The budgets page no longer draws its footer links over the first budget; the net worth card is a normal-height row.
- Tax deadline cards are coloured by how soon they are due, and the profit card spans the column.
- Gallery and starter previews fade out at the foot instead of cutting controls in half, and sample figures differ from one field to the next.
- Plans says once that nothing is on sale here instead of showing switched-off ways to pay.
- Adding money spent suggests the payees it usually goes to, not the employer that pays in.
- Goal cards lead with the share saved and offer "Assign money", which opens the goal's envelope on the plan.
- Fine price steps read as a bar chart, and the side card says no fines were paid rather than found.
- On phones, Dashboards lists the starter widgets, and What if I bought… opens on a worked example with the monthly payment above the form.
- The sample invoice shows its full drawn edge.

#### "What if I bought…" opens in the iPhone app, and the guide reads amounts right

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #592](https://github.com/openbudgetfun/openbudget/pull/592)

- "What if I bought…" opens in the iPhone, Android and desktop apps. Its chart of payments used to stop the app.
- The guide is given every amount written out, so it can no longer read pence as pounds. Its usual month and its widgets' are now the same: the average of the full months since the budget began.
- Months in widgets start with the first payment, not with the balance an account held when you added it, and a date in a table stays on one line.
- Tax dates on a phone are as tall as what they say.
- A widget's buttons have no coloured edge outside their outline.
- The goal tracker asks how much you would like in an envelope that has no goal, where it used to assume £1,000.
- The chart of a long loan names every fifth year under its bars.
- In the gallery, the samples of "No-spend streak", "Net worth" and "Biggest payments" hang together.
- A widget made for a dashboard that is full goes to the next one with room, and the app says so. It used to be kept without a word.
- A chart of 31 days leaves out its last date where one bar is too narrow for it, which an iPhone wrote one letter to a line.

#### A usual month is the same in the guide and its widget

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #593](https://github.com/openbudgetfun/openbudget/pull/593)

- The guide's spending summary gives what the full months and this month so far came to beside the totals, and asks for six months when the question is what is usual, as its widgets do.
- A widget can write only the day of the month under a chart. A request for "1 to 31 under each bar" used to run out of time.

#### Full dashboards stay on screen in the apps

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #594](https://github.com/openbudgetfun/openbudget/pull/594)

- Saying yes to a button on a dashboard with many widgets saved the change and then emptied the window, on a Mac and on a phone. The dashboard now stays and shows the new figures.
- On a Mac, text and the cursor sit in the middle of a one-line box, and the password menu opens below its box.
- Sliders and the hints in text boxes follow the app's own light or dark setting on a Mac and an iPhone.
- What if says when the form has changed since its answer was worked out.
- Back from the gallery, or from changing a widget, opens the dashboard it was opened from.
- A widget that comes with OpenBudget can be shared once it has been changed.

## [1.1.0](https://github.com/openbudgetfun/openbudget/releases/tag/v1.1.0) (2026-12-22)

Grouped release for `openbudget`.

### New

#### Suggested rules from history, plan cards, and picture cards for goals, futures and imports

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #574](https://github.com/openbudgetfun/openbudget/pull/574)

- Rules suggests rules from the last year's spending: a payee whose
  payments went to one category at least four times in five, three or more
  times. Each is added with a tap, or all at once.
- Payees have a coloured initial, a default-category chip, one ⋯ menu per
  row and a search box with an icon.
- OpenBudget Plus shows Plus and Private as two plan cards with the price,
  billing currency and what each includes. A way to pay that cannot be used
  looks the same as any other that cannot.
- What if… picks a home, car, project or purchase from picture tiles. Price
  and deposit sit side by side with the currency symbol and an example.
- Goals and Imagine pick from picture cards; a goal the spending points to
  comes first, marked Suggested, saying why. Imagine starts with today's
  money in, money out and cash.
- Fines and fees with nothing tracked shows a calm page with the scan
  button and what a letter will show. Invoices opens with three steps to
  the first invoice.
- Import lists each app as a card, with business books on their own.
- "Money Guide" is written the same way everywhere.

#### Drawn tiles and cards in the add-account, import and transfer sheets

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #576](https://github.com/openbudgetfun/openbudget/pull/576)

- Adding an account starts with one "Connect a bank" card, then picture tiles for current account, savings, cash and credit card; loans, property and more sit one tap away.
- The import sheet says what happens after a file and what a CSV needs.
- Transfer destinations are account cards with an icon in their colour, and another budget's account carries its budget's name.

#### Side-by-side What-if and Plans on wide screens, and a clearer deletion request

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #576](https://github.com/openbudgetfun/openbudget/pull/576)

- On a wide screen, What-if keeps its answer beside the form, and Plans puts paying in its own card beside the plans.
- When the server sells nothing, Plans says so once instead of under every button.
- Deleting an account through support now lists what happens next and what deletion removes, with a way to download your data first.
- Goal and idea cards keep their choice mark at the card's edge, so titles and descriptions line up.
- Dated tax cards on a phone keep their drawn edge clear of the words.
- Savings on Cut spending read "£x/mo saved" instead of a green minus.
- The server can now count each payee's last year: transactions, money out and in, and the latest date.

#### Describe a widget, use it, and share it

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #572](https://github.com/openbudgetfun/openbudget/pull/572)

Open Dashboards under More and say what you want: a chart of groceries this month, sliders to split what's left, a button that tops up savings. OpenBudget makes it with your own figures. Ask for changes until it is right, undo what you don't like, and keep it on a dashboard. The Money guide can make one in the middle of a conversation too.

Buttons on a widget always ask first and show what would change. When you make something useful, share it in the gallery: other people get the widget, never your figures or your settings.

### Fixed

#### Tax dates in UK style on dated cards, a real Account screen, and matching receipt counts

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #570](https://github.com/openbudgetfun/openbudget/pull/570)

- Taxes shows each upcoming deadline as a card with a calendar leaf, a
  countdown coloured by how soon it is, and tags for its kind and year.
  Dates read "31 Jan 2027" everywhere on the tax pages.
- More > Account shows who is signed in on a card and offers "Change
  password" through the emailed-code flow, in place of rows marked
  unavailable. Deleting the account sits on a warning card, and the delete
  page lists what goes in one red card with "Before you go" notes below.
- New entry and Receipts count the same entries as needing a receipt.
- Combined net worth names the budgets it counts.
- The Money guide shows its allowance as a percentage, not in US dollars.
- A chosen option is white with a violet outline, so it shows on violet
  cards too.
- Clearer wording on Imagine, Goals and Fines.

#### Tidy Accounts, account settings, the register and adding on a phone

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #574](https://github.com/openbudgetfun/openbudget/pull/574)

- Accounts no longer repeats net worth as a list of links when every account is on budget in one currency.
- Account settings shows the balance first, and Delete account sits in the red danger box.
- Delete actions on transactions and schedules are red.
- The register's balance card says "All cleared" when nothing is waiting to clear.
- On a phone the register's filters sit in one row that scrolls sideways, and adding is a row action beside Reconcile.
- Adding on a phone shows the amount large and centred, in red for money out and green for money in; the keypad has a backspace key.

#### Calmer manual entries and a friendlier receipt page in Books

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #574](https://github.com/openbudgetfun/openbudget/pull/574)

- A new manual entry is titled "Write an entry", and a line only says its amount is wrong once something is typed there, in red.
- Reference and Note show examples of what goes in them.
- The receipt page is a drawn card with a receipt picture, and says what happens after a receipt is added. On a phone "Take a photo" leads.

#### Fix review bugs on Account, Taxes, rules, Imagine and Fines

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #576](https://github.com/openbudgetfun/openbudget/pull/576)

- More › Account names who is signed in after a reload, and its monogram shows in light mode.
- Where deleting goes through support, the page is one red card with "Request account deletion".
- Tax deadline cards on a phone no longer draw their edge through the title.
- Suggested rules on a phone are as tall as their words.
- Imagine's three starting figures stack on a phone instead of spilling out of their cards.
- Fines and fees keeps its title whole on a phone; the Money Guide link moves under it.
- Choice cards keep their colour when picked, and their icons and badges show in light mode.
- Reflect shows the spending pace chart for the running month on a phone too.
- Plan on a phone fits age of money and both actions on one line, with the two alerts side by side.
- Keyboard shortcuts show key symbols and stay right-aligned when they wrap.

- **Fix "Could not load accounts" on phones and desktop apps.** Opening a budget asks for several things at once. The phone and desktop apps ran two of those requests and dropped the rest, so accounts or net worth could fail to load with nothing wrong. Requests now wait their turn.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #572](https://github.com/openbudgetfun/openbudget/pull/572)
- **Signing in on the web opens your budget.** After a correct password the browser stayed on the sign-in page until it was reloaded. It now opens your budget at once. The Money guide's message box also keeps what you type.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #572](https://github.com/openbudgetfun/openbudget/pull/572)

## [1.0.0](https://github.com/openbudgetfun/openbudget/releases/tag/v1.0.0) (2026-12-22)

Grouped release for `openbudget`.

### New

- **Choose a 5 to 8 MB receipt photo in Jot and have OpenBudget keep a compact, readable scan.** Jot now takes a receipt photo or file up to 12 MB, including an 8 MB camera original, and says the exact size when a file is over the limit. Photos are kept as a compact, upright scan you can still read; receipts you already saved are unchanged.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #418](https://github.com/openbudgetfun/openbudget/pull/418)

#### Delete your account, export your account, or delete one budget

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #547](https://github.com/openbudgetfun/openbudget/pull/547)

More now leads to Account settings. From there you can download your whole account as one JSON file.

Deleting your account in the app is available where the server sets `OPENBUDGET_SELF_SERVE_ACCOUNT_DELETION` to `true`. Unset, nothing changes: Delete my OpenBudget account in More, Your budgets and Account settings sends a deletion request to support, and the server refuses in-app deletion. Set, Delete my OpenBudget account opens the delete page below, which still offers the request to support whenever it cannot delete the account.

The export holds every budget you own in full (books, contacts, invoices and bills, notices, goals, spending-cut targets, tax profiles, payees and rules, recurring schedules, valuations, wallets by public address, bank connection names, and document details) along with your settings and Money guide conversations. It never holds passwords, bank or wallet secrets, or another member's own data. Stored files such as receipts and invoice PDFs stay in the app, where each budget lets you open them.

The delete page lists what goes and asks you to type your email address (or DELETE, when this device does not know it) before the final button works. When the reply is lost, it checks again a few times before saying the deletion could not be confirmed. If your sign-in is more than ten minutes old, it asks you to confirm it's you first. It says plainly when a renewing OpenBudget Plus subscription needs cancelling first, or when a payment you started may still complete. Deleting your account disconnects linked banks, ends every sign-in and AI app connection, removes the budgets you own with their stored files, takes you out of budgets other people own without touching their data, and sends a notice to your confirmed email address.

Deleting a budget, from its Settings or from the budget list, uses one form that asks you to type its name exactly. It removes the budget's books, stored files and saved views, and disconnects its linked banks.

- **Use OpenBudget from Claude, ChatGPT, Gemini and other AI apps.** Add OpenBudget as a connector in the AI app you already use, sign in, and choose what it may do: read your budget, suggest changes you approve, or make changes for you. It answers with the same rules as OpenBudget's Money guide. See and disconnect your AI apps any time under Settings.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #419](https://github.com/openbudgetfun/openbudget/pull/419)
- **Set up your books in any country.** Choose from more than 240 countries when you create your books, and search by name, code or what people call it ("UK", "Ivory Coast"). Your currency, time zone and tax year fill in for you, and you can still pick any currency in the world.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #288](https://github.com/openbudgetfun/openbudget/pull/288)

#### Ask the Money Guide in the app, see where its answers come from, and use your own provider

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #540](https://github.com/openbudgetfun/openbudget/pull/540)

The Money Guide screen now asks the guide on OpenBudget's own server. A reply shows what the guide looked at, the numbered sources it cites (open them from a sources sheet), and the information-only line for your budget's country. You can leave the screen while it answers and find the reply waiting when you come back, and trying again after a lost connection shows a reply that already arrived instead of asking twice.

The screen also shows this period's usage and about how many conversations are left, explains each refusal (no plan, usage spent, no provider, your own provider failing, no connection) with the step that helps, lets you delete a conversation (its suggested changes stay), and lets you save, change or remove your own OpenAI-compatible provider. The key is never shown again after saving, only its last four characters. With amounts hidden the guide stays open and masks the figures in replies, their spoken names and anything you copy.

#### See and buy OpenBudget Plus and Private from a plan page on every platform

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #541](https://github.com/openbudgetfun/openbudget/pull/541)

More now opens a plan page. It shows the plan you hold, its status, when it renews or ends, and how it was paid. Changing or cancelling it opens the right place: the card billing portal, the App Store or Google Play subscriptions page, or the wallet for a Solana plan. On a phone, a card plan points to OpenBudget on the web.

Prices, the included Money guide usage and the ways to pay now come from the server, which reports through a new `billing/getOffer` read what it can take on each rail. Paying by card opens checkout in the browser and returns to the page, which checks your plan until it arrives. An "I've paid, refresh" button checks it on demand. On iPhone and Android the page sells through the store, using the new `purchases` plugin built on RevenueCat, and lets you restore earlier purchases. A server without a way to take payment says so, and nothing that cannot work can be pressed. Private is sold only once the server reports privacy mode available, and paying with USDC stays off with its reason. With amounts hidden, prices are masked and the page stays open.

When reading a photo or note is refused because there is no plan, the note now links to the plan page.

- **Chart your budget and answer in one tap.** Ask the Money Guide for a chart and, when it needs a detail such as which month to show, it asks one short question with buttons. Pick an answer and the chart appears in your budget's own currency; move the labelled hypothetical controls to see what would change. If the question cannot be shown on your device, the guide falls back to plain text and you can type the answer. It still never moves money without your yes.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #416](https://github.com/openbudgetfun/openbudget/pull/416)
- **Bring your budget over from YNAB, Monarch, Copilot and other apps.** Settings now has "Bring your money from another app". Connect YNAB with a personal access token, or choose the files YNAB, Monarch, Copilot, Rocket Money, Lunch Money, Goodbudget, Mint, Xero or another app exports. OpenBudget shows what it found before anything changes, then brings over your accounts, transactions, categories, payees, what you assigned and your targets. Customers and sales invoices from Xero go to Invoices with their numbers kept. If it stops part way it continues from there, and running it again adds only what is new.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #428](https://github.com/openbudgetfun/openbudget/pull/428)
- **Delete your account from Settings.** You can now permanently delete your OpenBudget account and everything in it from Settings, under Account Settings. Linked banks are disconnected and your plans, transactions and sign-in are removed. If you have OpenBudget Plus, cancel it first so you are not charged again.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #325](https://github.com/openbudgetfun/openbudget/pull/325)
- **Choose how amounts and dates look on this device.** In More, hide amounts, change number and date formats, move currency symbols or show budget statuses in words. Search for a country when setting up a budget and read release notes from More.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #531](https://github.com/openbudgetfun/openbudget/pull/531)
- **Share a budget with family, a partner or your accountant.** Invite people to a budget and choose what each can do: an admin helps you run it, an editor moves money, an accountant keeps the books without touching your envelopes, and a viewer can only look. Send the invite by email or share the link; it works once and expires after a week. You can change someone's role or remove them at any time, and anyone can leave a budget shared with them.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #439](https://github.com/openbudgetfun/openbudget/pull/439)
- **Pay less for fines and fees by never missing a deadline.** Photograph a parking ticket, speeding letter or fee notice, front and back, and OpenBudget tracks it straight away: what it costs now, what it costs after each date, what happens if it stays unpaid, and step-by-step help to pay or challenge it, with email reminders before each deadline. The Money guide can also show what fines and fees cost you over the last year and how much paying on time could have saved.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #432](https://github.com/openbudgetfun/openbudget/pull/432)

#### Welcome to OpenBudget

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #220](https://github.com/openbudgetfun/openbudget/pull/220)

Give every unit of money a job, see where it went, keep every account in one place, and know what you owe in tax, with an assistant that works through it with you.

- **Plan month by month.** Assign money to envelopes, jump between months, copy last month's plan, start from a template, or let quick budget and auto-assign fill envelopes for you. Search, reorder, and add notes to envelopes.
- **Know what needs attention.** Envelopes show spending progress, carryover, and clear overspent and underfunded labels. Set goals, move money in a couple of taps, and track the age of your money.
- **All your accounts.** Add, edit, transfer between, reconcile, and close accounts, pay off credit cards, link accounts from banks in your region, and see Solana wallet balances alongside your budget.
- **Transactions that stay tidy.** Split, edit, delete and undo, search, filter, sort, bulk edit, catch duplicates, import from CSV, and export your data.
- **Recurring bills on autopilot.** See them on a calendar, skip one, and have due transactions posted for you.
- **Every currency, honestly.** Choose a display currency with up-to-date exchange rates. Amounts in a currency the app does not support show their own code instead of pretending to be dollars.
- **Know what you owe.** Set up a tax profile for the UK, the US, Nigeria or Germany, as an individual, sole trader or company, and tag envelopes and transactions with tax categories. Your report shows the balance due or refund, the bands behind each tax, and the legal savings your own figures point to, with the sources and assumptions behind every number.
- **Talk to your budget.** Ask the assistant how much tax you may owe, where you could cut spending, or whether you are on track. It shows what it looked at, and every change it suggests waits for you to apply or dismiss it. Guidance only, not financial or tax advice.
- **Bring your own agent.** Connect your own OpenAI-compatible provider, or create an access token in Settings so Claude Code, Codex or any MCP client can work with your finances.
- **OpenBudget Plus.** $20 a month for tax reports and the built-in assistant with $5 of usage included every month. Subscribe from the App Store or Google Play, by card in a browser, or with USDC from a Solana wallet.
- **A hand-drawn look.** Every screen has a fresh sketched style in light and dark, and after each update a short note shows what changed. You can open it again from Settings.

- **Imagine a different future.** Ask "what if?" and see the whole budget it would take: earning a million a year, getting the raise, another job, playing professional football, a four-day week, a year off, building your own house or even a city. OpenBudget shows the tax you would pay, your month line by line next to today, where your savings would be in the years ahead, and for a big dream, how long it would take and what you would need to earn to reach it in time. Keep the futures you like to come back to them.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #435](https://github.com/openbudgetfun/openbudget/pull/435)
- **Send branded invoices to your customers.** Create invoices from More > Invoices with your logo, colour, business details and VAT number. OpenBudget numbers each invoice, adds up the VAT, makes a PDF and emails it to your customer with your branding. See what you are owed and what is overdue, record payments, send reminders automatically, and void an invoice if it was a mistake.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #426](https://github.com/openbudgetfun/openbudget/pull/426)
- **Sign in with Google and Sign in with Apple on iPhone.** You can now create and access your OpenBudget account with the Google or Apple account already on your iPhone. Both buttons appear on the sign-in screen, and once you sign in the app keeps you signed in between launches.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #254](https://github.com/openbudgetfun/openbudget/pull/254)

#### Drop, paste or pick a file to add it

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #402](https://github.com/openbudgetfun/openbudget/pull/402)

Drop a file anywhere in a budget, paste one, or choose "Add from a file or photo" next to Add. OpenBudget says in one sentence what it found and offers the next step:

- A bank CSV opens its import review for the account you're looking at. If no account is open, you choose one or start a new account.
- A receipt photo or PDF opens the receipt review in a business budget's Books.
- A file it can't read yet, such as a statement PDF, a spreadsheet or an OFX file, is left out of your budget, and OpenBudget says what to export instead.

Nothing is added until you finish the review, and closing the panel leaves no trace. On a phone the same entry also lets you take a photo.

#### On a phone, Jot opens ready to write

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #411](https://github.com/openbudgetfun/openbudget/pull/411)

The Jot tab in the middle of the phone tab bar opens a short sheet with the line already focused, so "coffee 4.50" is a few key presses away. Under the line are "Take a photo", which opens your phone's camera, and "Choose a file", then "Add a transaction by hand" for the full form. The sheet stays short, so your Plan is still in view behind it. Closing it returns you to the Jot tab.

When you photograph a receipt in a personal budget, OpenBudget says plainly that it can't keep receipts for personal budgets yet: add the spending and keep the photo yourself. Business budgets that keep Books still open the receipt review.

- **Cover overspending by writing it in Jot.** Write "cover my overspending from groceries" or "move 20 from clothes to eating out" in Jot. Before anything changes, the note lists every category affected, what each has now and what it will have, and your plan shows the same changes in blue. Untick a category to leave it as it is, or tap where the money comes from to choose somewhere else. Press Move to make the change, and Undo to take it back. On a phone, the note takes half the screen so the categories it changes stay in view above it.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #411](https://github.com/openbudgetfun/openbudget/pull/411)

#### Jot can read what it doesn't understand, with AI, when you ask

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #412](https://github.com/openbudgetfun/openbudget/pull/412)

When Jot can't read what you typed, or you add a statement PDF, a screenshot, a receipt photo or pasted email text, it offers "Read it with AI". The first time, it tells you plainly what that means: what you send goes to an AI model, nothing is added until you check it, and typed entries like "coffee 4.50" stay with OpenBudget. Your answer is remembered on this device.

While it reads, you can carry on with something else; Jot tells you when it's done. A receipt becomes a spending note you can correct before adding. A statement's rows open in the import review, where you choose the account. If it can't read something, Jot says why in one sentence, for example when reading with AI isn't switched on, your AI uses for the month have run out, or the file is too big.

#### Jot: write what happened and OpenBudget writes it down

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #411](https://github.com/openbudgetfun/openbudget/pull/411)

Every budget now has Jot, one line you can write in to add, go somewhere or ask. Open it with ⌘K or /, from "Jot anything" under the budget name, from the first item in the side rail, or with the Jot tab in the middle of the phone tab bar.

Write "coffee 4.50" and a note appears straight away: "Spent £4.50 on Coffee from Everyday, today." Press Enter once to add it. A message says it was added and offers Undo. Every fact in the note can be tapped to change it: the amount, the payee, the category, the account and the day. When something is unclear, OpenBudget asks one question instead of guessing, such as which category the money was for, or whether 03/04 is the 3rd of April or the 4th of March. The note also says what the spending leaves in its category, or by how much it would overspend.

Write a page, a month, a category or an account ("taxes", "go to March", "groceries") to go there. Choose "Open the form" to finish an entry in the full transaction form, with everything Jot read already filled in. When Jot can't do something, it says so plainly and suggests what to do instead. For example, it can't buy crypto, send money or answer questions yet.

Jot replaces the search box: everything search could find, Jot can go to.

- **Accounts shows net worth over the year, and Books shows each month's income and costs.** On a desktop window, Accounts draws your net worth at the end of each of the last twelve months under the account cards, starting from the first month any account held money, with a sentence saying how far it has moved. Books draws each month's income against its costs as paired bars, flags any full month that cost more than it brought in, and draws the month still running as a dashed outline.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #443](https://github.com/openbudgetfun/openbudget/pull/443)
- **Watch a crypto wallet by pasting its address.** Paste a wallet address anywhere in a budget, or choose Watch a wallet, and OpenBudget tells you in one sentence what it is and what it holds. One button then watches it as an account of its own. The account shows what the wallet is worth, with the conversion and the price age stated, and lists what it holds. From there you can read it again or stop watching it. Watched wallets are kept outside your budget, so Ready to assign never changes, and OpenBudget can only read them, never move money. A recovery phrase or private key that you paste is never kept or sent.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #406](https://github.com/openbudgetfun/openbudget/pull/406)

#### Keep the books for your business

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #250](https://github.com/openbudgetfun/openbudget/pull/250)

Budgets set up as a sole trader or limited company can now turn on double-entry books. Open More, tap "Enable double-entry books" — OpenBudget sets up your chart of accounts once (this can't be undone) — and your Books are ready. Record money in and money out as journals that always balance, see everything you owe and own grouped in your chart of accounts, and check the trial balance for any date you like; OpenBudget tells you at a glance whether your books balance. Posted entries are locked for your records, so mistakes are corrected with a reversal instead of an edit, and you can set a lock date to freeze the periods you've already closed.

Journals now show their lines, so you can see exactly what went in and out of each account. Drafts can be reopened and finished later: OpenBudget fills the entry back in and saves over the same draft instead of making a second one. Your books' lock date is remembered, and the Books screen shows it at a glance.

- **Set goals and see how to reach them.** Pick a goal such as travelling more, a first home, a home for your parents, a safety net or reaching a savings target, and OpenBudget works out what to put aside each month from your own spending. It shows which flexible spending could give, asks what you enjoy so it trims that last, and suggests ways to earn more, with what your kind of work typically pays and where the figures come from. Each goal gets its own envelope on your plan.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #434](https://github.com/openbudgetfun/openbudget/pull/434)
- **Keep open budgets up to date.** Plan, Accounts, Books, Tax, Reflect, recurring schedules, people, templates, linked documents and the budget list pick up changes made on other devices and by other members within a few seconds. A form being filled in keeps its draft and says that newer information is waiting. Someone removed from a budget is moved back to their budget list.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #553](https://github.com/openbudgetfun/openbudget/pull/553)
- **See charts and what-ifs from your AI app.** Ask Claude, ChatGPT, Gemini or Grok "what if I got a £10,000 bonus?" or "what if I invested £200 a month?" and it can now draw the answer from your own budget: your cash and net worth over the coming years, side by side with carrying on as you are, with charts you can explore right in the chat. Futures you imagine with it, like a new job or a move, come with the same charts. Every view also opens in OpenBudget from the link it gives you, for 90 days, and only for you.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #438](https://github.com/openbudgetfun/openbudget/pull/438)
- **Meet the Money guide.** The assistant is now the Money guide. Its answers carry small numbered marks: tap one to see where a rule or figure comes from, when it was last checked, and whether it comes from a secondary source or describes a rule that is announced but not yet law, then open the source itself. Answers about tax or investments say plainly that they are guidance, not regulated financial advice, and the usage header shows about how many conversations you have left this month.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #321](https://github.com/openbudgetfun/openbudget/pull/321)
- **Bring back OpenBudget Plus and Private on the native server.** The native server records paid plans again. Card subscriptions go through Stripe checkout and the billing portal, App Store and Google Play subscriptions arrive through RevenueCat, and USDC subscriptions on Solana are confirmed by a signed wallet challenge and collected hourly. Each rail stays off until its settings are present, and says so instead of failing silently. Settings gains an OpenBudget Plus sheet that shows the plan held, when it renews or ends, and where it is managed, or offers Plus and Private with the ways to pay this platform allows: a card or USDC on the web, a card on desktop, and only the store on a phone.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #512](https://github.com/openbudgetfun/openbudget/pull/512)

#### Bring back tax preparation on the native server

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #525](https://github.com/openbudgetfun/openbudget/pull/525)

The native server prepares tax figures for the United Kingdom, the United States, Germany and Nigeria again. The four jurisdictions use the same rules, rounding and wording as before. A budget can save its tax profile, list the tax categories for its country, and code envelopes and transaction lines with a category, a business-use share and sales tax. It also gets a report with the year's liability, opportunities and caveats, plus the filing and payment dates due within the next year.

The evidence summary groups the year's coded spending by category, with VAT or sales tax and share disposals in first-in, first-out order. Amounts in another currency are converted at the day's rate.

A signed download link, valid for ten minutes, returns the summary and its CSV files as a ZIP. The server builds the ZIP on request and never stores it. For a country with no rule pack, the server still lists the universal categories, but reports and profiles are refused with a message that no tax rules are available. Figures are guidance to review before filing, not tax advice.

The assistant's tax tools (`get_tax_report`, `get_tax_summary`, `get_tax_calendar`, `list_tax_categories`) now answer with the same figures as the tax screens. Tax coding from the assistant or from an applied Money guide proposal goes through the same checks as the app: the code must belong to the budget's tax pack, and an editor can no longer set an envelope's tax category through the envelope edit tool.

- **Meet Nest, the OpenBudget squirrel.** Nest curls around a gold coin on the new app icon. Look for a wave when you arrive, a coin catch when you assign money and a little celebration when every dollar has a job.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #559](https://github.com/openbudgetfun/openbudget/pull/559)

#### See your crypto by chain or by asset in net worth

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #306](https://github.com/openbudgetfun/openbudget/pull/306)

Net worth now has a Crypto section whenever you've connected a wallet. One
printed bar shows how your crypto splits across chains, with each chain's value
and share beneath it, and a switch regroups it by asset, so all your USDC is one
line wherever it sits. Tokens that look like scams and tokens without a price
are left out, and everything is shown in your reporting currency.

- **Compare ways to pay for a purchase.** Open More, then Project forecast and Purchases. Compare the total cost, payment dates and lowest cash balance for each option. Save a private draft or add one schedule to a project without changing your budget.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #477](https://github.com/openbudgetfun/openbudget/pull/477)

#### Ask the Money guide in privacy mode again

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #549](https://github.com/openbudgetfun/openbudget/pull/549)

With the Private plan, turn on privacy mode in Settings: your Money guide questions are sealed on your device for a verified enclave before they leave it, OpenBudget passes them on without being able to read them or the answers, and the conversation stays in the page. OpenBudget still sees the summary of your budget the guide starts from, the figures the guide looks up and what it finds, and any suggestion the guide makes, which is kept until you accept or dismiss it. In privacy mode the guide does not save preferences in your words. Privacy mode works in the web app.

Reading documents with AI now needs a plan and uses your plan's AI allowance; it is not available while you use your own AI provider.

- **Ask the Money Guide in privacy mode.** With the Private plan, turn on privacy mode in Settings and your Money Guide questions are sealed on your device for a verified enclave before they leave it. OpenBudget passes them on but can't read them or the answers, and the conversation stays on your device until you leave it. The guide still reads your budget to answer, and suggested changes still wait for your yes. Privacy mode works in the web app for now.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #441](https://github.com/openbudgetfun/openbudget/pull/441)
- **See whether cash lasts until payday.** Open More, then Project forecast. Plan a move or a staged purchase, check your lowest cash balance and compare payment dates. Save a private draft to revisit without changing your budget.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #471](https://github.com/openbudgetfun/openbudget/pull/471)
- **See what a home or a car would do to your money before you buy.** Open More, then What if I bought…, or ask the Money guide "could I buy a flat with a small deposit?" or "is this car worth it?" and OpenBudget works it out from your own budget, with charts of the years ahead: the monthly payment, what you would owe and own over the years, how local house prices are moving, what is left each month, and what you would need to cut or earn to make it work. It compares options side by side, tells you which conditions are met and how long until the rest are, and remembers what matters to you, like needing a car for work or loving to drive. It never picks a lender or deal for you and points you to free help when you want advice.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #425](https://github.com/openbudgetfun/openbudget/pull/425)
- **Scan receipts, letters and contracts page by page into one PDF.** More > Documents lets you scan as many pages as you need, add photos you already have, turn, reorder, retake or remove pages, name the scan, and save it as one PDF in your budget. OpenBudget then suggests the transaction it most likely belongs to, and you can search for any other, attach it to several, rename it or delete it. Documents now work in business budgets too.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #429](https://github.com/openbudgetfun/openbudget/pull/429)

#### Your money across currencies, people and businesses

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #267](https://github.com/openbudgetfun/openbudget/pull/267)

Keep separate books for yourself, a household, a sole trade or a company, each in its own currency, and see them together in one net worth.

- **Net worth across currencies.** Pick the currency you want to see everything in. Each converted figure shows the rate and date it used. When a rate is old it is marked stale, and when one is missing the screen says which accounts were left out instead of guessing.
- **Accounts in any currency.** Add bank accounts, cards, loans, property and wallets in the currency they really use. Track an account by its transactions or by its value.
- **Spend in a foreign currency.** When an account's currency differs from your books, the form shows what the amount is worth in your currency and the rate it used, and you can set your own rate.
- **Transfers between currencies and entities.** Enter what was sent and what arrived; the app shows the rate that implies.
- **Split a purchase exactly.** Break one payment across several envelopes; it only saves when the parts add up to the total.
- **Reports add up.** Spending with no category now has its own row, and age of money is back on the plan.

- **Pay for OpenBudget Plus with USDC from a Solana wallet.** On the web, choose Pay with USDC, pick your wallet, and approve the plan. It takes 20 USDC every 30 days. Cancel from the same page and the plan stays until the month you paid for ends, or keep it before then with nothing more to pay.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #567](https://github.com/openbudgetfun/openbudget/pull/567)
- **Continue with Google or Apple.** Where available, you can use Google or Apple to create an account and sign in. If your email already belongs to another account, use your original sign-in method to keep your budgets separate.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #504](https://github.com/openbudgetfun/openbudget/pull/504)
- **See your next tax dates.** The tax screen now has an Upcoming list with the next filing and payment dates for your books: what each one is for, the period it covers, how many days are left and the tax authority's page it comes from. When a weekend or holiday moves a date, the list shows the day it was moved from.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #307](https://github.com/openbudgetfun/openbudget/pull/307)
- **See your tax year and VAT or sales tax rates in any country.** Wherever you live, the Taxes screen now shows your tax year, the VAT, GST or sales tax rates with where each one comes from, a link to your tax authority, and a running summary of your income, expenses and tax already paid. Tap "Export tax summary" to download it for your accountant. UK, US, Nigerian and German books keep their full tax report and gain the same download button.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #301](https://github.com/openbudgetfun/openbudget/pull/301)
- **Add a wallet from any major chain.** Adding a crypto wallet is now one step: paste an address or an extended public key and OpenBudget works out the chain, from Bitcoin and Ethereum to Solana, Tron and the XRP Ledger. For an Ethereum-style address it checks which networks hold something and picks them for you, so you can add or drop a chain with a tap. While your wallet is read for the first time you see which chains are being read, and a successful add lands with an ADDED stamp. If you paste a private key or a recovery phrase, OpenBudget empties the field straight away, tells you never to share it, and sends nothing anywhere.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #309](https://github.com/openbudgetfun/openbudget/pull/309)
- **See your wallet's holdings chain by chain.** A wallet on several chains now lists its holdings in one section per chain, each with a stamp, its own total and when it was last read. Staked tokens and unclaimed rewards sit under their coin, a price that is a few days old says so, and a chain that couldn't be read tells you why while still showing its last amounts. Tokens without a price, suspected scams and anything you hide fold into one Hidden group at the bottom, where you can show or hide each one.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #305](https://github.com/openbudgetfun/openbudget/pull/305)
- **Choose which chains your wallet reads.** Open a crypto wallet and tap Wallet settings to rename it, pick the chains it looks at, or disconnect it. Not sure where your assets are? Tap "Look for assets on other chains" and OpenBudget checks and offers anything it finds. If you stop reading a chain that holds money, you're told what will leave your net worth before anything changes.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #310](https://github.com/openbudgetfun/openbudget/pull/310)

### Improved

- **Books say when the bank holds money you haven't booked.** On a wide screen, the Holds figure in Books now says how much more (or less) your linked bank accounts hold than the books show, with a link straight to booking those bank lines. The four figures at the top of Books also line up at the same height.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #433](https://github.com/openbudgetfun/openbudget/pull/433)
- **Your tax profile asks where you are tax resident and whether you are a US person.** The tax profile now asks, in every country, whether you are a tax resident there and whether you are a US person, and keeps your answers when you save. Tax-saving ideas wait until you have answered. A count or amount that is not a number is now flagged right under its field, and the form stays in a comfortable column on wide screens.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #303](https://github.com/openbudgetfun/openbudget/pull/303)

#### Tax tips described neutrally and marked when based on unconfirmed figures

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #297](https://github.com/openbudgetfun/openbudget/pull/297)

Tax tips now read as descriptions of what the rules allow and what your
figures show, rather than instructions, and tips that rest on unconfirmed
figures are marked accordingly and show no estimated saving.

- **Accounts fills the page.** On a wide screen the budget summary and the account cards now stretch across the page and line up. On a phone each account says what kind it is ("Current account", "Credit card · Owed") instead of repeating the budget's currency, and Wallets explains what watching a wallet does.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #436](https://github.com/openbudgetfun/openbudget/pull/436)
- **Books shows its four figures on a phone too.** Holds, Owes, Income and Profit now lead Books on a phone as well, two by two above the trial balance, so the page answers "how are we doing" before the table.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #437](https://github.com/openbudgetfun/openbudget/pull/437)
- **Books, taxes and Money Guide, rebuilt.** Books reads like a report, with a balance check you can trust and accounts grouped by type. Book entries can be searched and filtered, and a new entry opens beside the list with debit and credit columns and a running balance. Receipts sit in their own list, with the original kept beside what was read from it. Taxes shows one year at a time with its notes always in view, and Money Guide keeps your conversations beside the chat and only changes your budget after you say yes.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #396](https://github.com/openbudgetfun/openbudget/pull/396)
- **Clearer books and taxes.** Book entries, tax reports and Money Guide are easier to scan, with quieter navigation and clearer figures.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #381](https://github.com/openbudgetfun/openbudget/pull/381)
- **A calmer place to plan.** Your budget, budget picker and More menu are easier to scan, with clearer totals and quieter navigation.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #380](https://github.com/openbudgetfun/openbudget/pull/380)
- **Calmer money screens.** Accounts, spending, transfers, imports and recurring schedules are easier to scan and use, with quieter actions and clearer forms.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #382](https://github.com/openbudgetfun/openbudget/pull/382)
- **Tidier forms.** Form fields no longer repeat their label as grey hint text, and short choices such as Expense and Income sit side by side.
  _Owner:_ Ifiok Jr. · _Review:_ [PR #480](https://github.com/openbudgetfun/openbudget/pull/480)
- **A consistent way to choose.** Dates, choices, and book entries now share a calmer, more consistent presentation throughout your budget.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #384](https://github.com/openbudgetfun/openbudget/pull/384)

#### A brighter, friendlier OpenBudget in light and dark

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #427](https://github.com/openbudgetfun/openbudget/pull/427)

OpenBudget has a new look. Light mode sits on warm paper and dark mode on a deep plum night, and each part of the app has its own colour: pink for the Plan, mint for Accounts, violet for Reflect, sunny yellow for Recurring, sky blue for the Money Guide and coral for Taxes. Cards look like hand-cut paper stickers, every category, account and budget keeps its own colour wherever it appears, and the charts are hand-drawn with clear labels. Plan's bars now show how much a category holds and how much is already spent, and a paid bill gets a tick. Reflect shows a small trend on each figure and scales "Where the money went" so smaller categories are easy to compare. Forms no longer greet you with a complaint before you have typed anything, the Money Guide says hello, importing a bank file starts from a clear "Choose a CSV file" card, and Jot stands out in the middle of the phone's tab bar.

Accounts opens with what your budget holds and owes and where the money sits, a credit card's balance reads "£120.00 owed" rather than a minus sign, Reflect draws this month's spending pace against last month, Recurring shows a calendar of what lands each day, and a business's book entries show their amounts.

#### Polish visual hierarchy, dark mode, charts, and mobile layouts across OpenBudget

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #467](https://github.com/openbudgetfun/openbudget/pull/467)

Refines every major screen in OpenBudget across desktop, phone, light mode, and dark mode:

- Unifies hand-drawn Skribble sticker frames, crisp wide buttons, semantic account and invoice icons, and WCAG AA contrast across warm cream paper and plum night dark themes.
- Removes stacked double bottom bars on phones by placing Reflect period filters and Books tabs cleanly beneath each heading, adds paper-matched scroll fades above bottom chrome and the Money Guide composer, and tightens above-the-fold framing on Plan, Accounts, Fines, Taxes, and Money Guide.
- Aligns tabular currency columns, clarifies inflow and outflow polarity, eliminates column truncation in Books Entries, and refines hatched chart baselines, hover bars, and legends.

- **Easier to use with a keyboard, a screen reader or larger text.** Lines and choice marks draw the same on every device, large figures are no longer cut off at the top, and text grows with your text size and fits small phones. You can move through choices with the arrow keys, close calendars and forms with Escape, and save a form by pressing Enter. Amount fields open the number pad, every button is large enough to tap, figures are read aloud with their names, and screens use the same words throughout.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #387](https://github.com/openbudgetfun/openbudget/pull/387)
- **Clearer forms and recurring figures.** The transfer button reads back the whole move ("Transfer £250.00 to Marcus savings"). A new account's opening date is picked from the calendar instead of typed. Recurring says "£46.87 short" where it said "Needs £46.87", asks you to pick a category for a bill without one, and shortens big calendar figures the same way every day (£2.0k, £2.9k), including transfers to savings. The register's headline figure is called Balance.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #436](https://github.com/openbudgetfun/openbudget/pull/436)
- **Sign in sooner on the web.** On the web, the sign-in and sign-up pages now work in a few seconds on a slow phone connection, where they used to take around ten. The rest of the app downloads while you type.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #420](https://github.com/openbudgetfun/openbudget/pull/420)

#### Colour in light and dark

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #390](https://github.com/openbudgetfun/openbudget/pull/390)

Dark mode keeps its colour. The main button is OpenBudget blue in both modes. On the welcome screen the empty envelopes now look open and ready to press, each with its own coloured stamp, a handwritten note points you to the first one, and the envelopes fill with green as you give your money a job. In your budget, every category's available amount sits on a coloured mark that says whether it is funded, needs money, is overspent or has nothing left, and the page you are on is tinted blue in the navigation.

Screen readers now hear the same thing the colour shows: each category says whether it is funded, needs more, is overspent or has nothing left, Ready to assign says when you have assigned more than you have, and an account below zero is described as overdrawn.

- **Keep your budget in view at any window size.** Plan, accounts and spending reports are one tap away from the bottom bar on your phone. Wider windows keep navigation beside your budget, with balances and subtotals in each account’s own currency. OpenBudget follows your system’s light or dark appearance and uses clearer type for forms and tables.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #388](https://github.com/openbudgetfun/openbudget/pull/388)
- **A Mac menu bar that works.** The Mac app's menus now do what they say. View opens each screen with ⌘1 to ⌘7. File > New Transaction (⌘N) opens a new transaction, and a business budget also offers New Entry. OpenBudget > Settings… (⌘,) opens Settings, Go > Back (⌘[) closes the open panel before it leaves a screen, and Edit > Undo undoes your last change in the plan, a register or recurring. Escape closes the open panel, and ⌘K opens search. A menu item that has nothing to do right now is greyed out.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #398](https://github.com/openbudgetfun/openbudget/pull/398)
- **Plan and accounts that fit every screen.** Plan, accounts and the menus around them now fit phones, tablets and wide windows in light and dark. Names no longer break mid-word or get cut off, sheets on phones have a clear action and a way back, and amounts are typed on the app's own keypad, which a Done key puts away. Disabled buttons say why they're disabled, tables take one Tab per row, and saving tells you where the money went and what's left. A new budget gets three steps through its first payday, and you can skip any of them. The register now says Spent and Received.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #393](https://github.com/openbudgetfun/openbudget/pull/393)
- **Settling in, signing in and looking back.** Setting up your first budget, choosing between budgets, Reflect, recurring schedules and one Settings screen now share the calmer design. Signing in keeps what you typed and says what to do next, you can reset a forgotten password, and an ended session asks you to sign in again without leaving the screen you were on.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #394](https://github.com/openbudgetfun/openbudget/pull/394)
- **Covering overspending is one note, from anywhere on the Plan.** Cover on the Plan, in a category's details and in the month's overspent list, now opens the same Jot note as typing "cover Eating out": the changes are marked on your Plan and nothing moves until you press Move. On a phone, the Plan's header folds away while that note is open, so every category the move changes shows above it. On a phone-width browser, Escape now closes an open choice first, then Jot.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #412](https://github.com/openbudgetfun/openbudget/pull/412)

#### Give your money a job in Plan

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #391](https://github.com/openbudgetfun/openbudget/pull/391)

Ready to assign stays in view while you scroll through your category groups. See which categories need money, what’s available, and where you’ve overspent. Select a category to see its target, recent activity, and what changed this month.

Type an amount, preview Fill what's needed, or drag money across the bars in your browser. When a category goes over, choose where to cover it from and see both balances before you move the money. Use Undo to reverse money changes during the same session.

- **Easier to read, and every screen says where you are.** The smallest text in the app, such as table headings, hints and the labels under the navigation icons, is a little larger, so the hand-drawn letters no longer run together. Every screen's header now names your budget, even when you open it straight from a link or after a reload, instead of saying "Budget". On a phone, the More tab's page is called More, matching the tab and the "More" back links. Budgets that count in dollars, euros or naira say "Give every dollar a job" rather than pounds. Setting up your first budget has a Sign out link if you signed in with the wrong account, and the set-up page you reach while signed out has a title and a way back home.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #427](https://github.com/openbudgetfun/openbudget/pull/427)

#### See what cleared in your account register

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #392](https://github.com/openbudgetfun/openbudget/pull/392)

Search payments, filter for transactions that need attention, and see working, cleared, and uncleared balances together. Add a transaction with the phone keypad or enter it directly in the desktop register. Your draft stays with you while you move around the budget.

Transfer money between accounts, enter both amounts for a transfer in different currencies, and reconcile against a dated statement. Review a bank CSV before importing it, skip duplicates, and remove the transactions that import added.

- **Pages under Settings and Taxes share one header, and primary buttons stand out.** Taxes, Tax profile, Documents, Goals, What if I bought…, Imagine, Fines and fees and Import now open the same way: the way back, then the title, at the same size and spacing. Settings stays marked in the sidebar on every page it leads to, and each of its rows carries its own coloured icon. The main button on each screen now sits on the page like a sticker, with a small offset shadow. A chosen option is tinted violet instead of white, so it no longer looks like the odd one out. On Reflect, the month still under way is drawn as a dashed outline beside the full months.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #442](https://github.com/openbudgetfun/openbudget/pull/442)
- **Forms show what will happen before you save.** Moving money between accounts now shows both accounts side by side, with each balance before and after the move, and its amount and memo boxes are drawn like every other form. A new account shows a preview card of how it will look while you fill it in. Booking a bank line goes straight to that bank's transactions when you have only one bank account and says what the bank balance is. When nothing from the bank is waiting, it says so on a card with a way to import the statement or enter the entry by hand.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #445](https://github.com/openbudgetfun/openbudget/pull/445)
- **Taxes shows your coming deadlines, and ticks mean done.** Before taxes are set up for a UK personal budget, Taxes now shows the next three Self Assessment dates with how many days are left, and the page keeps to one colour. Money waiting to be assigned no longer carries a green tick, on Plan or in Reflect's month table; the tick now only appears once every pound has a job. In Reflect's figure cards, the month still under way is drawn as a dashed last step, so a month that has just started no longer looks like a sudden fall. On a phone, each card on Your budgets now shows what is left to assign and what was spent this month, as it already did on a desk. On a phone, a paid bill on Plan now takes one line, with Paid beside its name.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #446](https://github.com/openbudgetfun/openbudget/pull/446)
- **Fill explains its amounts, and Recurring speaks plainly.** Fill what's needed now says what each amount does, such as "Covers £9.09 overspent, then £30.91 to reach its target". Recurring says "Needs £165.00" where it used to say "short". A top-up into savings is shown in blue without a plus sign, because the money stays yours. The calendar shows a day's total in whole pounds up to £10,000, so a salary reads £1,960 rather than £2.0k. On Plan, a filter with nothing in it shows a grey count instead of a coloured one, and the Activity column shows spending without a minus sign, with money coming back in marked "+" in green. On a desk, Accounts stays marked in the sidebar while you add a transaction, and the open account's balance no longer touches the line drawn round it.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #447](https://github.com/openbudgetfun/openbudget/pull/447)
- **Book entries show which accounts each entry moves money between.** The Book entries list now has an Accounts column, such as "Professional fees ← Starling business", and drafts wear a yellow pill with a lightly tinted row so the entries still to post stand out; posted entries get a quiet tick. On a phone the accounts sit under each entry's note and a draft's pill sits beside its amount. Adding an entry offers its three starting points side by side in three colours.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #450](https://github.com/openbudgetfun/openbudget/pull/450)
- **Book entry forms keep every line's controls in place.** Every line of a book entry now shows move up, move down and remove in the same place, dimmed and explained when a move isn't possible, so you can always see how to delete a line. The date sits in a labelled box beside the reference, on one line. The explanation of what a book entry is shows only when starting one. An open entry no longer repeats its status in a row, and the entries list beside it hides its Accounts column so the other columns aren't cut short.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #452](https://github.com/openbudgetfun/openbudget/pull/452)
- **The Books chart shows each month's profit under its bars.** On a wide window the Books income and costs chart now has wider bars and a Profit row under each month, written as a gain or a loss rather than with a minus sign.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #452](https://github.com/openbudgetfun/openbudget/pull/452)
- **Books stop drawing zero debts in red, and phone Accounts get their charts.** When the business owes nothing, the Owes card says "All paid up" in a calm green, and liabilities use amber instead of alarm red. The chart of accounts tucks away accounts at nothing behind "Show N accounts at nothing", and zero group totals read as quietly as zero rows. On a phone, the Holds card says how much is still to book, and the Accounts page shows the held bar and the net worth line a desk already had.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #453](https://github.com/openbudgetfun/openbudget/pull/453)
- **Receipts list entries with nothing attached, and bank entries show the sum.** The Receipts view now lists each posted book entry that has no receipt or paperwork yet, with its date and amount, so you can open it and attach one. The bank entry screen lays out what the bank holds, less what the books show, as what is still to book. Taxes use a warm amber instead of the red kept for problems.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #454](https://github.com/openbudgetfun/openbudget/pull/454)
- **A category in Reflect shows its months, and phone registers read faster.** Opening a category in Reflect now shows its spending month by month, with the monthly average and its biggest month, above the list of what was bought. On a phone, an account's filters sit in one row you can swipe, days read like "Sat 5 Dec", and Plan's banner gives Fill what's needed the full width instead of a drag handle that needs a mouse.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #455](https://github.com/openbudgetfun/openbudget/pull/455)
- **Jot's examples are chips you can tap to try.** An empty Jot now shows its examples as colourful chips. Tapping one writes it into the line, so you can see what Jot does without typing.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #456](https://github.com/openbudgetfun/openbudget/pull/456)
- **Add entry shows what is waiting: money still to book, missing receipts and drafts.** Choosing how to add a book entry now starts from what needs doing. On a computer the three ways in are tall cards, and each one shows what is waiting for it: the bank money not in the books yet, posted entries with no receipt, and drafts to finish. Drafts are listed underneath, ready to open.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #458](https://github.com/openbudgetfun/openbudget/pull/458)
- **A company's Taxes page shows its profit so far and its Corporation Tax dates.** Before tax setup, a company's Taxes page already shows what the books know: this year's profit so far, since the last year end, and the next Corporation Tax payment and Company Tax Return dates worked out from the company's year end.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #458](https://github.com/openbudgetfun/openbudget/pull/458)
- **Sign-in screens start at the top on a phone and draw the three steps of signing up.** Signing in, creating an account and resetting a password now look alike: the logo sits beside every title, forms start at the top of a phone screen, and creating an account or resetting a password shows its three steps as numbered tiles, ticking off each one done. Reset password also offers a way back to sign in.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #459](https://github.com/openbudgetfun/openbudget/pull/459)
- **Books shows which bank lines are waiting to book and which are already in the books.** Choosing a bank transaction to book now lists the lines still waiting first, each tagged Book, and the lines already in the books after them with a tick. Money in shows a plus sign and money out shows no minus, with the amounts lined up.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #460](https://github.com/openbudgetfun/openbudget/pull/460)
- **Books tabs share one set of names, and Receipts lists entries that need a receipt.** The Books tabs now read Overview, Accounts, Entries and Receipts on every screen size. Receipts heads its list with how many entries need a receipt, gives each one an Attach button, and leaves out opening balances, which have no paperwork of their own.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #460](https://github.com/openbudgetfun/openbudget/pull/460)
- **Transfers ask for the other account once, and Recurring counts top-ups.** The transfer sheet now shows a single "To" heading while you pick the other account, instead of repeating it. Recurring has a Top-ups chip, so the chip counts add up to All, and chips with nothing in them are hidden.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #461](https://github.com/openbudgetfun/openbudget/pull/461)
- **Plan shows the bills coming up and says what an overspent category still needs.** On a wide screen the Plan's side panel lists the next bills your schedules will pay, each with whether its category covers it this month. Overspent rows now also say how much the category still needs, matching "Still needed". Empty filters are hidden, "Add group" sits with the filters as a chip, category letters use one style per list, and "Cover" looks like a button.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #461](https://github.com/openbudgetfun/openbudget/pull/461)
- **One name for More, warmer dark yellows and oranges, tidier sign-in links.** The page with your budget's settings and tools is called More on every screen, including the sidebar and the way back from Documents. In dark mode, yellow and orange cards are no longer muddy brown. On a wide screen the sign-in links sit on one line, and the phone tab bar keeps the highlight off the screen edge.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #462](https://github.com/openbudgetfun/openbudget/pull/462)
- **Books bank lines that match an entry you booked by hand are set apart.** When a bank line has the same amount as an entry you already booked by hand on that account, within a week, the Books bank list puts it under "Probably booked by hand" and names the entry, so you check before booking the money twice. On a phone, rows of entries that need a receipt now stack the date and amount so names don't squeeze. Overspent rows fit on one line, categories without a target no longer show a full bar, and empty fields' hints are no longer bold.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #462](https://github.com/openbudgetfun/openbudget/pull/462)
- **Company Taxes shows the Companies House accounts date; Jot opens the form on Enter.** A company's Taxes page now lists the date its accounts are due at Companies House, nine months after the year end, next to the Corporation Tax and return dates. In Jot, an empty note offers "Add a transaction by hand" first, so pressing Enter opens the form instead of a file picker.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #463](https://github.com/openbudgetfun/openbudget/pull/463)
- **Phone pages start their content higher, with one even margin.** On a phone, page titles are a size smaller, the way back sits closer to the title, and pages start nearer the top, so more of each page shows without scrolling. The side margin is the same 20 points on every phone page.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #463](https://github.com/openbudgetfun/openbudget/pull/463)
- **Register categories fit beside an open transaction, and payments aren't red.** With a transaction open beside the register, category names such as "Rent or mortgage" have room to show in full. The open transaction shows an ordinary payment in a quiet colour, keeping red for money that is overspent or owed.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #463](https://github.com/openbudgetfun/openbudget/pull/463)
- **Your budgets adds up every budget's month on a wide screen.** When all your budgets use one currency, the budgets page shows, on a wide screen, what is left to assign across them, what came in and what was spent this month. Each budget's card also says what came in, and its spending line draws the month under way as dashed.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #464](https://github.com/openbudgetfun/openbudget/pull/464)
- **The Money Guide calls its approval list "Changes to approve".** Beside a conversation, the Money Guide's list of suggested changes is now headed "Changes to approve". It shows a count only when something is waiting.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #464](https://github.com/openbudgetfun/openbudget/pull/464)
- **Adding an account keeps Save in reach on a phone.** The add account sheet now keeps its Save button pinned at the bottom on every screen, with the reason it can't save yet beside it, instead of below the fold on a phone.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #464](https://github.com/openbudgetfun/openbudget/pull/464)
- **Budgets never add household and company money, and Plan group totals stay whole.** Your budgets adds up personal budgets on their own, and business budgets on their own, never the two together. On the Plan, a filter shows fewer categories but each group still shows its whole month. Reflect's four cards stand the same height, and yellow and orange cards in dark mode are less brown.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #465](https://github.com/openbudgetfun/openbudget/pull/465)
- **Books calls an entry an entry everywhere.** Books uses one name throughout: Entries, New entry, Edit entry and Entry. Before, the same thing was called "Book entry", "Add entry" or "New book entry" depending on the screen. Booking from the bank now opens "Bank lines".
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #466](https://github.com/openbudgetfun/openbudget/pull/466)
- **Adding a Plan group shows the groups you already have.** The Add a group sheet lists your groups for the month under the name field. Each group shows its first categories and what the month assigns it, so a new group is named beside the ones it joins.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #466](https://github.com/openbudgetfun/openbudget/pull/466)
- **Choose when OpenBudget keeps you signed in.** Keep your sign-in for up to 30 days on a trusted browser. Turn off **Keep me signed in on this browser** to stay signed in only in that tab, including when you reload it. Signing out of a shared browser session also signs out its other tabs. The app can restore your sign-in on devices with secure storage, and the browser extension reopens where you left it until the browser closes.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #395](https://github.com/openbudgetfun/openbudget/pull/395)
- **Calmer sheet edges and a fairer picture of this month.** Side panels on a wide screen are ruled only where they meet the page, Accounts shows what is owed alongside what is held, a card's debt reads on one line, and the month still running is no longer flagged for spending more than came in before payday. No account, category or budget wears the red that means money out.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #430](https://github.com/openbudgetfun/openbudget/pull/430)
- **Focus looks hand-drawn.** The field or button you are on now shows focus by redrawing its own sketched outline in blue, heavier, instead of a sharp rounded ring around it. On a Mac, the sign-in fields no longer show a second box inside their drawn frame.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #413](https://github.com/openbudgetfun/openbudget/pull/413)
- **Hand-drawn lettering and icons everywhere.** Every word in the app is now written in the same hand-drawn lettering as the titles, with bold labels and amounts in the bolder pen, and every icon is drawn from the same hand-drawn set. Back and onward arrows, the cleared and reconciled marks and the sign switch on the amount keypad are drawn icons too, so they stay the right size on every device.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #397](https://github.com/openbudgetfun/openbudget/pull/397)
- **The web app shows up straight away.** Opening OpenBudget on the web no longer shows a blank page while the app downloads. The home page and the sign-in, sign-up and password-reset pages appear almost at once, even on a slow phone connection, where they used to take around nine seconds.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #420](https://github.com/openbudgetfun/openbudget/pull/420)
- **Add sits in line with the other tabs.** On a phone, Add in the tab bar is now a hand-drawn blue circle around a white plus. It is the same size as the other tab icons, sits on the same line, and its label lines up with theirs. Before, it was a larger blue block that rose above the row towards the top of the bar. The tab bar is a little shorter as a result. When a transaction is waiting to be finished, a small dot on the circle's edge says so.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #407](https://github.com/openbudgetfun/openbudget/pull/407)
- **A purchase shows how its category stands.** On a wide screen, opening a spending transaction now shows how its category stands that month: what is left, what was spent of what it had, and a drawn bar of spent against left.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #436](https://github.com/openbudgetfun/openbudget/pull/436)
- **The web app's handwriting loads faster.** On the web, OpenBudget now downloads only the letters a page uses in its hand-drawn typeface, less than a tenth of what it fetched before. On a slow phone connection, text switches to the hand-drawn letters about five seconds sooner.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #420](https://github.com/openbudgetfun/openbudget/pull/420)
- **Try envelope budgeting before you sign up.** The welcome screen now lets you give £100 a job by dropping it into three envelopes, so you can feel how budgeting works before creating an account. Signing in and creating an account sit on the same clean white page, with one clear button and an easy way back.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #386](https://github.com/openbudgetfun/openbudget/pull/386)
- **Privacy Policy and Terms open from Settings.** The Privacy Policy and Terms of Service rows in Settings now open the pages on openbudget.app. The "Write a Review" and "Send in Diagnostics" rows, which did nothing yet, are gone until they work.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #325](https://github.com/openbudgetfun/openbudget/pull/325)
- **The Money guide speaks plainly about where it looks and what it is.** A Money guide reply about tax or investments now carries the disclaimer for your country, so it says what applies where you live instead of repeating the note under the screen. The small notes about what the guide looked at now say so in plain words, such as "Looked at your tax summary" or "Checked your tax deadlines". The message box now invites questions about money, tax or crypto.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #322](https://github.com/openbudgetfun/openbudget/pull/322)
- **Clearer money screens across currencies.** Net worth now leads with one big figure, says how old its exchange rates are, and points out any currency it can't convert yet instead of quietly leaving it out. Account pages show the balance, what's cleared and what the bank says at a glance, the reconcile sheet tells you plainly when you match your statement, and dates read like "Nov 8, 2026" everywhere. Foreign-currency accounts show what they're worth in your own currency right under the balance, the account-type list shows real names like Personal Loan and Solana Wallet, and the screens no longer cramp on small phones or stretch across wide windows.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #271](https://github.com/openbudgetfun/openbudget/pull/271)

#### Explore net worth and track accounts outside the budget

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #520](https://github.com/openbudgetfun/openbudget/pull/520)

Reflect shows net worth by budget, currency and account, with daily, weekly and monthly history. The budget picker shows combined net worth. Missing rates and stale quotes are marked, and More has reporting currency and budget inclusion controls.

Accounts now supports loans, mortgages, investments, property, vehicles and other assets and liabilities. You can record valuations, find a bank by name, edit notes and confirm permanent deletion.

- **Open your plan, home screen and reports without the wait.** OpenBudget now remembers what it has already added up for each month, so a budget with years of history opens as quickly as a new one. Going back to a screen you just left shows it at once, and a change you or someone else makes still appears within seconds. In the browser, returning visitors no longer check every app file again.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #566](https://github.com/openbudgetfun/openbudget/pull/566)
- **The web app starts sooner.** The web app downloads a third less code before it shows the sign-in screen, so it opens sooner on a slow connection. The rest of the app loads in the background once your budget is on screen.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #329](https://github.com/openbudgetfun/openbudget/pull/329)
- **Opens faster and downloads less.** The web app now shows its first screen in a fraction of the time on a phone connection, after downloading about a fifth of what it used to. The app itself is smaller to install, and your budget loads with far less data.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #326](https://github.com/openbudgetfun/openbudget/pull/326)
- **Photos of receipts no longer need shrinking first.** You can choose a receipt photo of up to 12 MB instead of 4 MB, which covers what most phone cameras produce. OpenBudget keeps a compact, upright copy that stays readable and downloads in a fraction of the size. Receipts you already saved, and PDFs, are left exactly as they were; new optimised photos are labelled as such.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #418](https://github.com/openbudgetfun/openbudget/pull/418)
- **Every screen in the new hand-drawn look.** Every screen now wears OpenBudget's new look: hand-drawn outlines, underlined section titles, sticker-style cards and a bright pink Add button. Highlighted figures, like the money ready to assign, are easier to read in dark mode, transaction labels such as "Unassigned" no longer get cut off on smaller phones, and the icons inside text fields, like the envelope beside Email, now sit neatly inside the box instead of on its corner.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #262](https://github.com/openbudgetfun/openbudget/pull/262)
- **A brighter, hand-drawn OpenBudget.** OpenBudget has a new look. The icon is now a hot-pink envelope with a gold coin dropping in, and the whole app is brighter: a sunny cream page, bold pink, teal and sunflower accents, and a deep violet ink that stays easy to read in light and dark mode. Outlines, lettering and underlines look drawn by hand. Full envelopes are sealed with wax, the money ready to assign is marked with a highlighter, and new pages slide in behind a stroke of ink. If you have Reduce Motion turned on, everything appears without the animation.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #261](https://github.com/openbudgetfun/openbudget/pull/261)
- **Tax figures say when they are still in preview.** The tax overview now tells you when a country's tax figures have not yet been checked by a tax professional, so you know to treat them as a guide.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #277](https://github.com/openbudgetfun/openbudget/pull/277)
- **See what we could not verify.** Your tax report now ends with a "What we could not verify" list: the honest gaps in our research for your country, each saying what needs a second look and none of it hidden in fine print. Figures that come from secondary sources rather than the tax authority itself carry a "From a secondary source" badge on their line, and changes a government has only announced — not yet made law — are labelled as exactly that.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #293](https://github.com/openbudgetfun/openbudget/pull/293)
- **Clearer country tax facts.** On a country without full tax rules, the Taxes screen now explains in plain words which figures come from secondary sources and which dates we assumed, shows the VAT or sales tax registration threshold, and labels each source by its website. The researchers' own notes stay one tap away under "Research notes".
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #301](https://github.com/openbudgetfun/openbudget/pull/301)
- **Wallets stay fresh on their own.** Connected wallets now refresh automatically in the background, so balances and values stay up to date without pulling to refresh.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #314](https://github.com/openbudgetfun/openbudget/pull/314)

#### Net worth now leaves out suspected scam tokens and stale prices

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #302](https://github.com/openbudgetfun/openbudget/pull/302)

Wallets no longer count tokens that look like spam or scams, or prices older
than a week, toward net worth. You can still hide or allow any token yourself,
and your choice sticks across syncs.

### Fixed

- **German tax reports now show the right numbers.** Your German tax reports got a set of corrections: filing deadlines no longer land on weekends, church tax follows your federal state (8% in Bavaria and Baden-Württemberg, 9% everywhere else), couples each get their own worker's allowance, children are credited with whichever is better for you — child benefit or the child allowance — freelancers are no longer charged trade tax, and the commuter and home-office allowances follow the 2025 and 2026 rules. The tax profile asks a few new questions, like your federal state, your children and your commute, so the numbers fit your situation.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #246](https://github.com/openbudgetfun/openbudget/pull/246)
- **UK tax figures are more accurate.** Your UK tax estimates now follow HMRC's rules more closely. Your personal allowance no longer shrinks when pension contributions or Gift Aid bring your income down, student loan repayments match the amounts HMRC collects (and you can tell us about a postgraduate loan on top of your plan), and the 31 January bill shows the real two instalments towards next year instead of a guess. Limited companies pick their actual year end and say how many companies they're connected to, so Corporation Tax lands on the right rates, and big equipment purchases stop above the annual investment allowance until the spending can be claimed. Company owners comparing salary with dividends now see the year's real thresholds, including whether the Employment Allowance applies. The UK tax profile screen asks the new questions under Company and Student loan settings.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #245](https://github.com/openbudgetfun/openbudget/pull/245)
- **Amounts you type are saved exactly.** When you type an amount like 12.34, it is now saved as exactly 12.34 instead of passing through a floating-point conversion. If you type more decimal places than the currency uses, the field tells you and asks for a correct amount rather than quietly rounding it. The same applies to accounts, transfers, recurring transactions, split expenses, reconciliation and imported transactions.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #252](https://github.com/openbudgetfun/openbudget/pull/252)

#### Android and Mac fixes

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #398](https://github.com/openbudgetfun/openbudget/pull/398)

- On Android, switching between light and dark keeps you on the screen you were using and redraws it in the new look, instead of going back to the budget list in the old one. An app opened while the phone is in dark mode starts dark.
- When you change something in an open sheet, such as an amount in a category, its confirmation and Undo now appear inside the sheet instead of hidden behind it.
- On a phone, the keypad for a category's assigned amount has its own Done key, which saves the amount.
- On Android in dark mode, the strip behind the navigation buttons is now dark too, and the app no longer flashes white as it opens.
- On Android in dark mode, the hint text in search boxes and the Money Guide message box is readable again.
- The search box above book entries keeps its text clear of its border on Android.
- Back now puts the amount keypad away and keeps the amount as it was, before it closes the sheet the keypad is in. Before, Back left the plan altogether.
- On the Mac, rounded buttons and labels appear again. These include the filter and currency choices, the appearance choice in Settings, the day numbers in the recurring calendar, and the plan's "Change target" and "This month" buttons.
- On Android 14, Back puts the keyboard away first. Before, it closed the form you were typing in and left the keyboard open over the next screen.

- **Bank rows you import can be recorded in Books.** Transactions you import from a bank CSV now appear in Books when you record a bank movement, just as rows from a connected bank do. The payee, category and rows you chose in the review are kept, and "Remove these" still takes back exactly what the import added.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #402](https://github.com/openbudgetfun/openbudget/pull/402)
- **The drop message stays clear over a busy screen.** While you hold a file over OpenBudget, its message now sits on a clean card, and the screen behind it fades further. The budget's own text no longer shows through the message or runs into it.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #407](https://github.com/openbudgetfun/openbudget/pull/407)
- **Review Jot transactions in the right direction and currency.** Jot leaves unpaid invoices and pending payments out of your register and shows payslips and refunds as money in. Statement review keeps posted amounts in their original ledger currency and asks you to check statements with mixed currencies or unclear posted rows by hand.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #414](https://github.com/openbudgetfun/openbudget/pull/414)
- **The keyboard reaches everything in the Add sheet.** In a narrow window, Tab now moves through every part of the Add sheet, including "Add from a file or photo", and wraps around inside it. Escape closes the sheet and puts you back on Add.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #407](https://github.com/openbudgetfun/openbudget/pull/407)
- **Honest figures after the latest design review.** Reflect no longer says every month kept money when the month still running has spent more than came in; it says that month is still under way. Reflect's month table drops its minus signs ("£1,497.85 over"). Accounts lists what each card owes under the held bar, so the bar's percentages add up to what you hold. In Books the money still to book is one tap ("£835.00 to book"), and Goals and "What if I bought…" get their own icons in More.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #437](https://github.com/openbudgetfun/openbudget/pull/437)
- **Disabled buttons lie flat, and small chart bars stay visible.** A main button that can't be pressed yet no longer carries the sticker shadow, so it no longer looks ready to tap. In dark mode the shadow behind the main button is brighter and a little deeper, so it reads as a sticker there too. "New budget" is now the filled main button on Your budgets. On Documents, "Scan pages" and "Add photos" are sized to their labels instead of running across the page. In charts, a small amount next to large ones still draws as a short bar rather than a sliver on the axis. Books says "Every full month made a profit" when that is true. On pages with a way back, the gap between the back link and the title matches the rest of the app again.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #444](https://github.com/openbudgetfun/openbudget/pull/444)
- **Bank entry and Plan agree with the rest of the app.** When a bank account has no imported lines waiting, booking a bank transaction now says how much the bank holds that the books don't, such as "£835.00 at the bank isn't in the books yet", with both balances, instead of saying nothing is waiting while Books shows money to book. The category panel on Plan shows activity the same way as the table: spending without a minus sign, and money back in marked "+". Adding a transaction in an account no longer shifts the columns: the memo and Save sit on a second line under the new row.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #448](https://github.com/openbudgetfun/openbudget/pull/448)
- **Recurring shows bills already paid this month instead of asking for them again.** A schedule that already came out this month and next lands next month now reads "Paid 1 Dec" on Recurring, rather than asking this month's money for next month's charge, and stays ticked on its day in the calendar. On Reflect, category bars are measured against the largest category so they are easier to compare, and on Plan the Ready to assign figure wears yellow while money is still waiting for a job, keeping mint for "done".
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #449](https://github.com/openbudgetfun/openbudget/pull/449)
- **Reflect's spending pace matches Spending, and uncategorised spending is easy to sort.** On Reflect, the spending pace for the running month now counts spending without a category, so "spent by day 9" matches the Spending card. The Kept card says "£1,517.84 over" without a minus sign, as the month-by-month table does, and the pace chart no longer runs today's day into the label beside it. On Plan, spending without a category shows as a yellow "£19.99 spent without a category · Sort it →" chip that opens that spending.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #451](https://github.com/openbudgetfun/openbudget/pull/451)
- **Monthly averages round to the nearest penny, and tidier register columns.** Reflect's "a month on average" figures now round to the nearest penny instead of cutting off the last one. A wide register gives its spare width to Payee and Category instead of to the amount columns. On a phone, the bank entry's bank, books and to-book figures stack neatly. Receipts no longer shows an empty section above the entries that have nothing attached. Jot says "tap" on a phone and "pick" on a desk.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #457](https://github.com/openbudgetfun/openbudget/pull/457)
- **Reflect averages count full months only, and sheets dim the page more lightly.** Reflect's "a month on average" figures now leave out the month still under way, whose income and bills haven't all arrived, so the averages no longer read low. In light mode the dim behind a sheet is lighter, so the page keeps its warmth.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #461](https://github.com/openbudgetfun/openbudget/pull/461)
- **Receipts no longer asks for a receipt for money that came in.** The Receipts list in Books only asks for receipts for entries that paid for something. Payouts, sales and moves between bank accounts are no longer listed as needing one.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #465](https://github.com/openbudgetfun/openbudget/pull/465)
- **Long sheet titles stay inside the sheet.** "Add a spending account" and other long sheet titles now wrap onto a second line, both on a phone and in the side panel on a wide window. Before, the title ran past the sheet's edge, the sheet slid sideways to follow it, and the close button could end up off screen. On the smallest phones, sheet titles are also a little smaller, so short ones like "Account settings" stay on one line and clear of the close button.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #407](https://github.com/openbudgetfun/openbudget/pull/407)
- **Record transactions in Uganda and more countries.** People whose time zone has another official name, such as Uganda's (Kampala), can now record transactions. Before, adding one failed.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #312](https://github.com/openbudgetfun/openbudget/pull/312)
- **Clearer messages when something doesn't load.** When your budget, accounts, transactions, payees, rules, recurring items or reports can't load, OpenBudget now says why in plain words (no connection, signed out, or something on our side) instead of showing technical error text. The budget, plan, envelope and transfer screens also gain a Retry button, so you no longer have to leave the screen to try again. Screen readers now announce that you can long-press the month title to jump to a month, and long-press a transaction to flag it.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #323](https://github.com/openbudgetfun/openbudget/pull/323)
- **Money guide finds current-year UAE VAT guidance.** For UAE companies with a 31 December year end, the Money guide now finds VAT guidance for the current year. Links to the official tax documents retain their original addresses.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #468](https://github.com/openbudgetfun/openbudget/pull/468)
- **Read saved balances, journals and transfer details.** Books can read the chart of accounts, lock date and historical trial balances. The register shows the other side of a transfer in the same book. Wallet history keeps the last recorded quantities and prices. If no wallet provider is available, previews, new connections and refreshes report that they are unavailable.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #488](https://github.com/openbudgetfun/openbudget/pull/488)

#### Nigeria tax figures corrected, and 2025 returns added

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #244](https://github.com/openbudgetfun/openbudget/pull/244)

- Nigerian tax profiles can now prepare 2025 returns under the rules that applied that year, alongside the 2026 rules.
- The small-company turnover limit now lets you choose between the two conflicting official figures (N50,000,000 as gazetted and N100,000,000 as intended), and the report clearly warns you whenever your turnover falls between the two.
- Medical services are no longer wrongly described as VAT-exempt — they are zero-rated, so their input VAT stays recoverable. Land and buildings are exempt.
- Extra VAT you have paid can now be shown as refundable on request, not only carried forward.
- Foreign dividends, interest, rent and royalties you bring home through approved channels are treated as exempt from Nigerian income tax.
- Companies in a multinational group are now asked, so the report can flag the 15% minimum effective tax rate that applies to them.

- **Explain bank linking, wallet sync, paid plans and Privacy mode.** The privacy and support pages explain which providers receive data, how to disconnect a bank, and what OpenBudget still sees when you use the Money guide in Privacy mode. The app and the website now share these explanations.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #558](https://github.com/openbudgetfun/openbudget/pull/558)

#### Stay signed in through bad connections, and get three missing actions back

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #565](https://github.com/openbudgetfun/openbudget/pull/565)

- Losing the connection, or a busy server, no longer signs you out. OpenBudget keeps your saved sign-in and offers "Try again".
- You can delete an account that has transfers: OpenBudget shows what happens to the other side first. You can also delete an empty plan group, and create access tokens in Settings.
- The Money guide shows the same monthly amount as your plan for a goal with a target date.
- Invitation emails again say who invited you and to which budget.
- An invoice with a total of zero shows as paid instead of overdue.
- Reflect's monthly averages leave out the months before your budget started.
- Cut spending no longer counts money you move between your own accounts as spending.
- Cut spending reads properly on a phone, and long invite links wrap instead of running under the copy button.

- **Saved receipts open instead of a blank page.** Opening a saved receipt photo from More → Receipts now shows the photo, with a close that returns to the list. If it cannot open, that row says so and can be tried again.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #417](https://github.com/openbudgetfun/openbudget/pull/417)
- **Tax profile answers are saved in full.** Some tax profile answers were lost when you saved: a UK company's year end and associated companies, a postgraduate loan, a Nigerian company's turnover-limit choice and multinational-group answer, and the new German questions (church-tax state, type of self-employment, children, pension, last year's turnover and commute). They are now kept, so your tax estimates use them. A profile with an impossible value, such as a 31 September year end, is now refused with a message instead of being stored.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #249](https://github.com/openbudgetfun/openbudget/pull/249)
- **Say no, yes, or leave it for later.** The tax profile's residence and US-person questions now offer all three answers: Yes, No, or Not answered. A deliberate No is kept as an answer when you save instead of looking like a question you skipped.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #331](https://github.com/openbudgetfun/openbudget/pull/331)

#### US tax reports now match your filed return

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #247](https://github.com/openbudgetfun/openbudget/pull/247)

Your US federal tax report has been corrected to match what the IRS
actually computes:

- For taxable income under $100,000, the report now uses the same IRS tax
  table the paper return uses, so the numbers line up with what you file.
- Investment income tax and the state-and-local-tax deduction now use the
  right income measure, so they stop triggering when they shouldn't.
- The business income deduction now phases down gradually at higher
  incomes instead of disappearing, and pays attention to your business's
  payroll and equipment.
- State and local taxes are correctly capped, and the new 2025 deductions
  for tips, overtime, car loan interest, and seniors are included.
- The child tax credit is applied when you add your dependents, and
  qualifying surviving spouse is now a filing status choice.
- The US tax profile asks a few more questions (dependents, age, Social
  Security numbers, home office method), so the report can use them.

#### Wallet balances no longer count week-old prices

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #328](https://github.com/openbudgetfun/openbudget/pull/328)

A crypto holding now drops out of your net worth when no source has quoted it
for seven days, instead of keeping a stale value alive. Prices that come from
OpenBudget's cache are marked as cached rather than live, so confidence in a
wallet's total reflects how fresh its evidence is. The web app also loads its
files reliably after a preview or health check has asked for their headers
only.
