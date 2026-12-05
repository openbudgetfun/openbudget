# What's new in OpenBudget

The changes you will notice in the app, newest first. Developer notes live in
[CHANGELOG.md](CHANGELOG.md).

## [1.0.0](https://github.com/openbudgetfun/openbudget/releases/tag/v1.0.0) (2026-12-05)

Grouped release for `openbudget`.

### New

- **Choose a 5 to 8 MB receipt photo in Jot and have OpenBudget keep a compact, readable scan.** Jot now takes a receipt photo or file up to 12 MB, including an 8 MB camera original, and says the exact size when a file is over the limit. Photos are kept as a compact, upright scan you can still read; receipts you already saved are unchanged.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #418](https://github.com/openbudgetfun/openbudget/pull/418)
- **Use OpenBudget from Claude, ChatGPT, Gemini and other AI apps.** Add OpenBudget as a connector in the AI app you already use, sign in, and choose what it may do: read your budget, suggest changes you approve, or make changes for you. It answers with the same rules as OpenBudget's Money guide. See and disconnect your AI apps any time under Settings.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #419](https://github.com/openbudgetfun/openbudget/pull/419)
- **Set up your books in any country.** Choose from more than 240 countries when you create your books, and search by name, code or what people call it ("UK", "Ivory Coast"). Your currency, time zone and tax year fill in for you, and you can still pick any currency in the world.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #288](https://github.com/openbudgetfun/openbudget/pull/288)
- **Chart your budget and answer in one tap.** Ask the Money Guide for a chart and, when it needs a detail such as which month to show, it asks one short question with buttons. Pick an answer and the chart appears in your budget's own currency; move the labelled hypothetical controls to see what would change. If the question cannot be shown on your device, the guide falls back to plain text and you can type the answer. It still never moves money without your yes.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #416](https://github.com/openbudgetfun/openbudget/pull/416)
- **Delete your account from Settings.** You can now permanently delete your OpenBudget account and everything in it from Settings, under Account Settings. Linked banks are disconnected and your plans, transactions and sign-in are removed. If you have OpenBudget Plus, cancel it first so you are not charged again.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #325](https://github.com/openbudgetfun/openbudget/pull/325)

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

- **Watch a crypto wallet by pasting its address.** Paste a wallet address anywhere in a budget, or choose Watch a wallet, and OpenBudget tells you in one sentence what it is and what it holds. One button then watches it as an account of its own. The account shows what the wallet is worth, with the conversion and the price age stated, and lists what it holds. From there you can read it again or stop watching it. Watched wallets are kept outside your budget, so Ready to assign never changes, and OpenBudget can only read them, never move money. A recovery phrase or private key that you paste is never kept or sent.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #406](https://github.com/openbudgetfun/openbudget/pull/406)

#### Keep the books for your business

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #250](https://github.com/openbudgetfun/openbudget/pull/250)

Budgets set up as a sole trader or limited company can now turn on double-entry books. Open More, tap "Enable double-entry books" — OpenBudget sets up your chart of accounts once (this can't be undone) — and your Books are ready. Record money in and money out as journals that always balance, see everything you owe and own grouped in your chart of accounts, and check the trial balance for any date you like; OpenBudget tells you at a glance whether your books balance. Posted entries are locked for your records, so mistakes are corrected with a reversal instead of an edit, and you can set a lock date to freeze the periods you've already closed.

Journals now show their lines, so you can see exactly what went in and out of each account. Drafts can be reopened and finished later: OpenBudget fills the entry back in and saves over the same draft instead of making a second one. Your books' lock date is remembered, and the Books screen shows it at a glance.

- **Meet the Money guide.** The assistant is now the Money guide. Its answers carry small numbered marks: tap one to see where a rule or figure comes from, when it was last checked, and whether it comes from a secondary source or describes a rule that is announced but not yet law, then open the source itself. Answers about tax or investments say plainly that they are guidance, not regulated financial advice, and the usage header shows about how many conversations you have left this month.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #321](https://github.com/openbudgetfun/openbudget/pull/321)

#### See your crypto by chain or by asset in net worth

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #306](https://github.com/openbudgetfun/openbudget/pull/306)

Net worth now has a Crypto section whenever you've connected a wallet. One
printed bar shows how your crypto splits across chains, with each chain's value
and share beneath it, and a switch regroups it by asset, so all your USDC is one
line wherever it sits. Tokens that look like scams and tokens without a price
are left out, and everything is shown in your reporting currency.

#### Your money across currencies, people and businesses

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #267](https://github.com/openbudgetfun/openbudget/pull/267)

Keep separate books for yourself, a household, a sole trade or a company, each in its own currency, and see them together in one net worth.

- **Net worth across currencies.** Pick the currency you want to see everything in. Each converted figure shows the rate and date it used. When a rate is old it is marked stale, and when one is missing the screen says which accounts were left out instead of guessing.
- **Accounts in any currency.** Add bank accounts, cards, loans, property and wallets in the currency they really use. Track an account by its transactions or by its value.
- **Spend in a foreign currency.** When an account's currency differs from your books, the form shows what the amount is worth in your currency and the rate it used, and you can set your own rate.
- **Transfers between currencies and entities.** Enter what was sent and what arrived; the app shows the rate that implies.
- **Split a purchase exactly.** Break one payment across several envelopes; it only saves when the parts add up to the total.
- **Reports add up.** Spending with no category now has its own row, and age of money is back on the plan.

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

- **Your tax profile asks where you are tax resident and whether you are a US person.** The tax profile now asks, in every country, whether you are a tax resident there and whether you are a US person, and keeps your answers when you save. Tax-saving ideas wait until you have answered. A count or amount that is not a number is now flagged right under its field, and the form stays in a comfortable column on wide screens.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #303](https://github.com/openbudgetfun/openbudget/pull/303)

#### Tax tips described neutrally and marked when based on unconfirmed figures

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #297](https://github.com/openbudgetfun/openbudget/pull/297)

Tax tips now read as descriptions of what the rules allow and what your
figures show, rather than instructions, and tips that rest on unconfirmed
figures are marked accordingly and show no estimated saving.

- **Books, taxes and Money Guide, rebuilt.** Books reads like a report, with a balance check you can trust and accounts grouped by type. Book entries can be searched and filtered, and a new entry opens beside the list with debit and credit columns and a running balance. Receipts sit in their own list, with the original kept beside what was read from it. Taxes shows one year at a time with its notes always in view, and Money Guide keeps your conversations beside the chat and only changes your budget after you say yes.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #396](https://github.com/openbudgetfun/openbudget/pull/396)
- **Clearer books and taxes.** Book entries, tax reports and Money Guide are easier to scan, with quieter navigation and clearer figures.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #381](https://github.com/openbudgetfun/openbudget/pull/381)
- **A calmer place to plan.** Your budget, budget picker and More menu are easier to scan, with clearer totals and quieter navigation.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #380](https://github.com/openbudgetfun/openbudget/pull/380)
- **Calmer money screens.** Accounts, spending, transfers, imports and recurring schedules are easier to scan and use, with quieter actions and clearer forms.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #382](https://github.com/openbudgetfun/openbudget/pull/382)
- **Tidier forms.** Form fields no longer repeat their label as grey hint text, and short choices such as Expense and Income sit side by side.
  _Owner:_ Ifiok Jr. · _Introduced in:_ [fa96c77](https://github.com/openbudgetfun/openbudget/commit/fa96c77467f0e6b7622bebeb312cb2cd45acac31)
- **A consistent way to choose.** Dates, choices, and book entries now share a calmer, more consistent presentation throughout your budget.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #384](https://github.com/openbudgetfun/openbudget/pull/384)
- **Easier to use with a keyboard, a screen reader or larger text.** Lines and choice marks draw the same on every device, large figures are no longer cut off at the top, and text grows with your text size and fits small phones. You can move through choices with the arrow keys, close calendars and forms with Escape, and save a form by pressing Enter. Amount fields open the number pad, every button is large enough to tap, figures are read aloud with their names, and screens use the same words throughout.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #387](https://github.com/openbudgetfun/openbudget/pull/387)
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

#### See what cleared in your account register

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #392](https://github.com/openbudgetfun/openbudget/pull/392)

Search payments, filter for transactions that need attention, and see working, cleared, and uncleared balances together. Add a transaction with the phone keypad or enter it directly in the desktop register. Your draft stays with you while you move around the budget.

Transfer money between accounts, enter both amounts for a transfer in different currencies, and reconcile against a dated statement. Review a bank CSV before importing it, skip duplicates, and remove the transactions that import added.

- **Choose when OpenBudget keeps you signed in.** Keep your sign-in for up to 30 days on a trusted browser. Turn off **Keep me signed in on this browser** to stay signed in only in that tab, including when you reload it. Signing out of a shared browser session also signs out its other tabs. The app can restore your sign-in on devices with secure storage, and the browser extension reopens where you left it until the browser closes.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #395](https://github.com/openbudgetfun/openbudget/pull/395)
- **Focus looks hand-drawn.** The field or button you are on now shows focus by redrawing its own sketched outline in blue, heavier, instead of a sharp rounded ring around it. On a Mac, the sign-in fields no longer show a second box inside their drawn frame.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #413](https://github.com/openbudgetfun/openbudget/pull/413)
- **Hand-drawn lettering and icons everywhere.** Every word in the app is now written in the same hand-drawn lettering as the titles, with bold labels and amounts in the bolder pen, and every icon is drawn from the same hand-drawn set. Back and onward arrows, the cleared and reconciled marks and the sign switch on the amount keypad are drawn icons too, so they stay the right size on every device.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #397](https://github.com/openbudgetfun/openbudget/pull/397)
- **The web app shows up straight away.** Opening OpenBudget on the web no longer shows a blank page while the app downloads. The home page and the sign-in, sign-up and password-reset pages appear almost at once, even on a slow phone connection, where they used to take around nine seconds.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #420](https://github.com/openbudgetfun/openbudget/pull/420)
- **Add sits in line with the other tabs.** On a phone, Add in the tab bar is now a hand-drawn blue circle around a white plus. It is the same size as the other tab icons, sits on the same line, and its label lines up with theirs. Before, it was a larger blue block that rose above the row towards the top of the bar. The tab bar is a little shorter as a result. When a transaction is waiting to be finished, a small dot on the circle's edge says so.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #407](https://github.com/openbudgetfun/openbudget/pull/407)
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

#### Net worth now leaves out suspected scam tokens and stale prices

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #302](https://github.com/openbudgetfun/openbudget/pull/302)

Wallets no longer count tokens that look like spam or scams, or prices older
than a week, toward net worth. You can still hide or allow any token yourself,
and your choice sticks across syncs.

- **Wallets stay fresh on their own.** Connected wallets now refresh automatically in the background, so balances and values stay up to date without pulling to refresh.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #314](https://github.com/openbudgetfun/openbudget/pull/314)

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
- **Long sheet titles stay inside the sheet.** "Add a spending account" and other long sheet titles now wrap onto a second line, both on a phone and in the side panel on a wide window. Before, the title ran past the sheet's edge, the sheet slid sideways to follow it, and the close button could end up off screen. On the smallest phones, sheet titles are also a little smaller, so short ones like "Account settings" stay on one line and clear of the close button.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #407](https://github.com/openbudgetfun/openbudget/pull/407)
- **Record transactions in Uganda and more countries.** People whose time zone has another official name, such as Uganda's (Kampala), can now record transactions. Before, adding one failed.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #312](https://github.com/openbudgetfun/openbudget/pull/312)
- **Clearer messages when something doesn't load.** When your budget, accounts, transactions, payees, rules, recurring items or reports can't load, OpenBudget now says why in plain words (no connection, signed out, or something on our side) instead of showing technical error text. The budget, plan, envelope and transfer screens also gain a Retry button, so you no longer have to leave the screen to try again. Screen readers now announce that you can long-press the month title to jump to a month, and long-press a transaction to flag it.
  _Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #323](https://github.com/openbudgetfun/openbudget/pull/323)

#### Nigeria tax figures corrected, and 2025 returns added

_Owner:_ [@ifiokjr](https://github.com/ifiokjr) · _Review:_ [PR #244](https://github.com/openbudgetfun/openbudget/pull/244)

- Nigerian tax profiles can now prepare 2025 returns under the rules that applied that year, alongside the 2026 rules.
- The small-company turnover limit now lets you choose between the two conflicting official figures (N50,000,000 as gazetted and N100,000,000 as intended), and the report clearly warns you whenever your turnover falls between the two.
- Medical services are no longer wrongly described as VAT-exempt — they are zero-rated, so their input VAT stays recoverable. Land and buildings are exempt.
- Extra VAT you have paid can now be shown as refundable on request, not only carried forward.
- Foreign dividends, interest, rent and royalties you bring home through approved channels are treated as exempt from Nigerian income tax.
- Companies in a multinational group are now asked, so the report can flag the 15% minimum effective tax rate that applies to them.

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
