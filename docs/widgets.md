# Widgets, dashboards and the gallery

A widget is a small piece of the app that a person describes and an AI writes: a chart, a list, a calculator, or a form whose buttons change the budget. People keep widgets on dashboards, change them in words until they are right, and can share them in a gallery.

The rule everything here follows: **an AI writes widgets, and only a person changes a budget.** A widget's button asks. OpenBudget says in its own words what would happen, on a sheet the app draws, and nothing is saved until the person says yes.

## The grammar

[`crates/widgets`](../crates/widgets/) defines what a widget is, once, for both ends. The server uses it to tell an AI what it can write, to check what comes back and to read what a pressed button asks for. The app uses the same definitions to draw the widget and to tell the server which parts it can draw.

A widget is a `WidgetSpec`:

| Part       | What it is                                                                                                                                                                                                                                                                                                                                                                      |
| ---------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `title`    | Up to 60 characters.                                                                                                                                                                                                                                                                                                                                                            |
| `summary`  | What it is for, in a sentence.                                                                                                                                                                                                                                                                                                                                                  |
| `source`   | An Agent UI document: text and components from [`leptoskit_agent_ui`](https://github.com/leptoskit/leptoskit/tree/main/crates/leptoskit_agent_ui), bound to the figures below. Up to 16 KB.                                                                                                                                                                                     |
| `queries`  | Up to six named reads, such as `{"pots": {"from": "envelopes", "show": "overspent"}}`. The sources are listed in [`data.rs`](../crates/widgets/src/data.rs).                                                                                                                                                                                                                    |
| `settings` | Up to six things the person chooses for themselves, such as which envelope it follows. A query uses one as `$pot`. Its `default` is words to look for in the names, such as `groceries, food`, or `goal` for one with a goal, so it opens on something sensible. When nothing fits and a button of the widget changes the budget, the app asks which envelope or account first. |

It holds no figures, names or ids, so the same widget works in anyone's budget.

A widget reads from `budget`, `envelopes`, `groups`, `accounts`, `spending`, `dailySpending`, `months`, `envelopeMonths`, `netWorth`, `transactions` and `upcoming`. Its buttons can ask for `move_money`, `assign_money`, `set_budgets`, `set_goal`, `remove_goal`, `add_spending`, `add_income` and `categorise`, open one of seventeen screens, or put a question in the Money guide's message box. There is nothing else in the language: no links, no images, no network and no code.

`openbudget_widgets::server::guide` writes the reference an AI reads from these definitions, so what it is told is always what the checks accept. To add a source, a component or an action, add it to the definitions; the guide, the checks and the permission words follow. A test fails while an action or a source has no words of its own.

An app that is older than the server says which grammar it knows (`capabilities()`). A widget that needs more asks the person to update the app rather than showing half of itself. The list names components, their properties and choices, and functions, but not what a function takes. Once apps with widgets are released, write a new function rather than another style of `date`, which an older app would accept and then fail to draw.

## What happens when a button is pressed

1. The app sends the button's action and value to `widget/previewEdit`.
2. The server reads its own copy of the widget and refuses an action the widget does not have. It checks the person's role in the budget and every id and amount in the value.
3. It answers with what would change, before and after, written by the server from the real budget. No word of it comes from the widget. The preview is kept for fifteen minutes, for this person only.
4. The app shows that on a confirmation sheet. "Yes" sends the preview's id to `widget/confirmEdit`, and nothing else.
5. The server checks everything again, refuses if the figures it showed have changed since, makes the change once through the same code as the rest of the app, and says what it did.

Someone who can only view a budget can use the widget, but not its changes.

## Where widgets are made

- **Make a widget** (More, then Dashboards) asks for a description and shows the result with the person's figures. Each request changes the version on screen; undo and redo step through them. "Keep this widget" saves it. Every save keeps the version before it.
- **The Money guide** shows widgets in a conversation, as below.
- **AI apps over MCP** use `get_widget_guide`, `list_widgets`, `create_widget` and `update_widget` ([MCP and AI apps](agent-mcp.md#widgets-the-person-keeps)).

### In the Money guide

The guide has three tools for this, and answers in words alone when words are enough:

- `show_widget` shows one of the widgets that ship with OpenBudget, on the envelope, account or amount the person named. It is quick and always drawn the same way, so it is the first choice.
- `make_widget` has the builder write one when none of those fit.
- `offer_screens` puts up to three buttons under the reply that open screens of the app. They need no figures and no server.

A widget appears under the reply, works there, and can be kept on a dashboard or changed. The guide writes one or two sentences beside it, with the figure that answers the question. What it is told about its widgets and screens is written from the same definitions, in [`guide/widgets.rs`](../openbudget_kit_backend/src/api/guide/widgets.rs).

### What the builder sees

The AI that writes a widget is given the grammar, the request and the widget being changed. It is not given the budget: no names, no figures and no tools. If a widget works on sample figures and fails on the person's own, it is told how many parts failed and not what they said.

## The gallery

Sharing publishes a widget's document, queries and settings under a name the person picks. It never publishes their figures, what they chose in its settings, their account name or their email address. Before sharing, the person sees what others will see, and is warned about any envelope, account or payee name found in it.

Adding makes a copy. The person sends back the hash of what they looked at, so what they get is what they saw. A later version by the author waits as an update that says what it adds; it is never applied by itself.

### What stops a hostile widget

- **It has nothing to attack with.** The language has no links, images, network, scripts or styles, and unknown components fail the check. Everything is drawn from the app's own components.
- **It cannot act.** Every change goes through the server's own preview and the person's yes, above. In the gallery its buttons do nothing at all.
- **It cannot pose as OpenBudget.** Widgets are drawn inside a titled frame. Shared ones may not use OpenBudget's name, ask for passwords, codes or card numbers, or hold web addresses, email addresses or phone numbers. Hidden and look-alike characters are refused.
- **It cannot speak to an AI.** No AI is given words from the gallery together with a tool or a budget. The Money guide and MCP tools never see them: `list_widgets` counts widgets that came from the gallery and leaves them out. Changing one sends it to the builder, which has no tools and no budget data. Text addressed to an AI is refused at sharing as well, but nothing relies on that check. The one way such words reach the guide is a button that asks it a question: the question is typed into the message box, and the person reads it and decides whether to send it.
- **What it can do is worked out, not claimed.** The list of what a widget reads and can ask to change comes from the document itself, and is shown before anyone adds it.
- **It can be reported.** Three people's reports take an entry down until someone looks at it, and anyone can hide everything by its author.

### Running it

`OPENBUDGET_GALLERY` sets how sharing works:

| Value    | What happens                                                        |
| -------- | ------------------------------------------------------------------- |
| unset    | An entry that passes the checks is listed at once.                  |
| `review` | An entry that passes the checks waits until it is approved.         |
| `off`    | Nobody can share, and only the widgets that ship with it are shown. |

Entries that wait have the status `held`. To look at them, and to approve or remove one:

```sql
SELECT id, title, summary, publisher, updated_at FROM gallery_listing WHERE status = 'held';
SELECT content_json FROM gallery_listing WHERE id = '<id>';
SELECT reason, note, created_at FROM gallery_report WHERE listing_id = '<id>';

-- Approve, and start its reports again from none.
DELETE FROM gallery_report WHERE listing_id = '<id>';
UPDATE gallery_listing SET status = 'listed' WHERE id = '<id>';

-- Remove. Copies people already added stay theirs.
UPDATE gallery_listing SET status = 'withdrawn' WHERE id = '<id>';
```

The twenty widgets that ship with OpenBudget are in [`starters.rs`](../crates/widgets/src/server/starters.rs).

## Tests

| What                                                                                      | Where                                                     |
| ----------------------------------------------------------------------------------------- | --------------------------------------------------------- |
| The grammar, the guide's examples and hostile documents                                   | `cargo test -p openbudget-widgets --all-features`         |
| Figures, changes, sharing, the builder, the Money guide and MCP, through the whole router | `cargo test -p openbudget_kit_backend --lib api::widgets` |
| The screens, and every starter drawn in full at phone and desktop widths                  | `cargo test -p openbudget_kit_app --lib widget`           |
| Two people using widgets in Chromium, on a phone and a desktop, light and dark            | `node tools/widgets/browser.mjs`                          |
| A picture of every widget, on a phone or a desktop, light or dark, and what does not fit  | `node tools/widgets/look.mjs`                             |
| Whether a real model answers with a fitting widget and can write what people describe     | `api::widgets::tests::live`, run by hand                  |

The last three are not part of CI. `tools/widgets/people.mjs` makes the two people for the browser runs, on a disposable database. Both runs refuse to open any page that is not on this computer.

The live test asks the Money guide 46 things in [`guide.yaml`](../openbudget_kit_backend/src/api/widgets/tests/live/guide.yaml) and has the builder write the 31 widgets in [`builder.yaml`](../openbudget_kit_backend/src/api/widgets/tests/live/builder.yaml), on a made-up household. It says which answers did not fit and why, and writes every widget to `target/widgets-live/`, which `look.mjs` can draw. It needs a model key and costs about ten cents:

```bash
OPENCODE_ZEN_API_KEY=… cargo test -p openbudget_kit_backend --lib \
  api::widgets::tests::live -- --ignored --nocapture
```
