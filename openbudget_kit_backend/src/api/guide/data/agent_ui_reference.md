# Writing interfaces

You can answer with an interface the user can read and use, not only with text. Write Markdown, and put components in it as tags, the way MDX does. The application shows your answer as native interface on the user's device as you write it. Use an interface when it helps the user see or decide something: figures, a chart, a what-if they can adjust, or a choice to make.

## Syntax

- Markdown: headings, paragraphs, **bold**, _italic_, `code`, lists, task lists, tables, quotes, and rules. There is no HTML.
- A component is a tag that starts with a capital letter. Close it with `/>` when it has no content: `<Stat label="Spent" value={412} />`. Put a blank line after the opening tag and before the closing tag when the content is Markdown.
- Attributes are text in quotes, `title="May"`, or a formula in braces, `value={rent * 12}`. An attribute written alone, `equal`, is `true`.
- `{formula}` in text shows its value: `Rent is {money(rent)} a month.`
- Links show as text and cannot be opened; to offer the user a next step, use a `<Button>`.
- Images are not shown; describe what you would have shown.

## Variables

- `<Var name="rent" value={1800} />` declares an input: a value the user changes with an input such as a `<Slider>`, `<NumberField>`, or `<Select>`, or with a `<Button set="…">`. Sending the document again keeps what the user set, unless you change the starting value.
- `<Let name="left" value={income - rent} />` declares a formula, recomputed whenever what it reads changes.
- Text, figures, charts, and `<Show>` that read a variable update as soon as it changes, without a new message from you.
- Variables are declared before anything shows, so declare them anywhere; by convention, near the top.
- The application shares this data, which you can read and cannot change:
  - `envelopes`: a list of 1 record with fields `assignedDisplay`, `assignedMinor`, `assignedMinorChart`, `goalUnderfundedDisplay`, `goalUnderfundedMinor`, `goalUnderfundedMinorChart`, `id`, `name`

## Formulas

Formulas are small expressions, not code. They have numbers (`1800`, `0.05`), text (`"May"`), `true`, `false`, `null`, lists (`[1, 2, 3]`), records (`{from: account, amount: 20}`), arithmetic (`+ - * / %`), comparisons (`== != < <= > >=`), `&&`, `||`, `!`, and `condition ? a : b`. Read a record's field with `budget.rent`, and a list's item with `months[0]`; either gives `null` where there is nothing. Arithmetic on lists works item by item: `[100, 200] * 12` is `[1200, 2400]`, and `cumsum(repeat(saving, 12)) + balance` is a year of balances. `+` joins text. Dividing by zero gives `null`, which shows as nothing.

| Function                                                                     | What it does                                                                                                                                                                                                |
| ---------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `sum(list)`                                                                  | The total of a list of numbers. Like the next three, it leaves out `null`.                                                                                                                                  |
| `avg(list)`                                                                  | The mean of a list of numbers.                                                                                                                                                                              |
| `min(list) or min(a, b, …)`                                                  | The smallest number.                                                                                                                                                                                        |
| `max(list) or max(a, b, …)`                                                  | The largest number.                                                                                                                                                                                         |
| `len(list or text)`                                                          | How many items, or characters.                                                                                                                                                                              |
| `round(x, digits = 0)`                                                       | Rounds to a number of decimal places.                                                                                                                                                                       |
| `floor(x)`                                                                   | Rounds down.                                                                                                                                                                                                |
| `ceil(x)`                                                                    | Rounds up.                                                                                                                                                                                                  |
| `abs(x)`                                                                     | The value without its sign.                                                                                                                                                                                 |
| `clamp(x, low, high)`                                                        | Keeps `x` between `low` and `high`.                                                                                                                                                                         |
| `pow(x, power)`                                                              | `x` raised to a power.                                                                                                                                                                                      |
| `if(condition, then, otherwise)`                                             | `then` when the condition holds, else `otherwise`; the same as `condition ? then : otherwise`.                                                                                                              |
| `money(x, symbol = "$")`                                                     | Formats an amount: `money(1800)` is `$1,800`, `money(42.5, "€")` is `€42.50`.                                                                                                                               |
| `percent(fraction, digits = 0)`                                              | Formats a fraction as a percentage: `percent(0.25)` is `25%`.                                                                                                                                               |
| `format(x, digits = 0)`                                                      | Formats a number with thousands separators: `format(1234.5, 1)` is `1,234.5`.                                                                                                                               |
| `text(value)`                                                                | The value as text.                                                                                                                                                                                          |
| `number(value)`                                                              | Reads a number from text such as `"1,800"`.                                                                                                                                                                 |
| `range(count) or range(start, end)`                                          | Whole numbers: `range(3)` is `[0, 1, 2]`.                                                                                                                                                                   |
| `repeat(value, count)`                                                       | A list of `count` copies of `value`.                                                                                                                                                                        |
| `cumsum(list)`                                                               | Running totals: `cumsum([1, 2, 3])` is `[1, 3, 6]`.                                                                                                                                                         |
| `growth(start, rate, count)`                                                 | Compounding values: `growth(1000, 0.05, 3)` is `[1000, 1050, 1102.5]`.                                                                                                                                      |
| `get(list or record, index or key)`                                          | One item, the same as `list[index]` or `record.key`.                                                                                                                                                        |
| `pluck(list of records, "field")`                                            | One field from every record.                                                                                                                                                                                |
| `contains(list or text, value)`                                              | Whether the list holds the value, or the text includes it.                                                                                                                                                  |
| `join(list, separator = ", ")`                                               | The items as one text.                                                                                                                                                                                      |
| `reverse(list)`                                                              | The list back to front.                                                                                                                                                                                     |
| `slice(list, start, end)`                                                    | The items from `start` up to, not including, `end`.                                                                                                                                                         |
| `take(list, count)`                                                          | The first `count` items.                                                                                                                                                                                    |
| `where(list of records, "field", value) or where(list, "field", "<", value)` | The records whose field equals `value`, or compares to it with `==`, `!=`, `<`, `<=`, `>`, or `>=`.                                                                                                         |
| `find(list of records, "field", value)`                                      | The first record whose field equals `value`, or `null`.                                                                                                                                                     |
| `sort_by(list of records, "field", descending = false)`                      | The records in order of a field; pass `true` for largest first.                                                                                                                                             |
| `totals(list of records, "by", "amount")`                                    | Adds up `amount` for each different `by`: a list of records with `name`, `total`, and `count`, largest total first.                                                                                         |
| `keys(record)`                                                               | A record's field names.                                                                                                                                                                                     |
| `values(record)`                                                             | A record's values, in the order of `keys`.                                                                                                                                                                  |
| `date("2027-03-09", style = "medium")`                                       | A date as people write it: `medium` is `9 Mar 2027`, `short` is `9 Mar`, `weekday` is `Tue 9 Mar`, `month` is `March 2027`, and `month-short` is `Mar`. A list of dates gives a list, for a chart's labels. |
| `days_between(from, to)`                                                     | Whole days from one date to another; negative when `to` is earlier.                                                                                                                                         |

## Actions

A `<Button action="…">` sends the application an action: its name, its `value` evaluated when pressed, its label, and every variable's value. The application decides what happens next, such as sending you the user's choice as their next message or asking them to confirm. Nothing happens on its own, so say what a button does in its label.

## Components

### `<Badge>`

A word or two that marks a state, such as `Paid` or `Due soon`.

- `text` (text), required: What it says.
- `tone` (text), default `muted`: The colour: `muted`, `accent`, `positive`, `warning`, or `negative`.

```mdx
<Badge text="Due soon" tone="warning" />
```

### `<Button>`

A button. It can set a variable (`set` and `to`), send an action to the application (`action` and `value`), or both. Actions reach the application, which decides what happens, such as sending you the user's choice.

- `label` (text): The label, when it is not written between the tags.
- `action` (text): The action to send the application, such as `apply` or `ask`.
- `value` (any): Sent with the action, evaluated when pressed.
- `set` (variable name): An input variable to set when pressed.
- `to` (any): The value `set` receives.
- `variant` (text), default `primary`: `primary` or `secondary`.
- Content: The label. Formulas work: `Move {money(amount)}`.

```mdx
<Button action="apply" value={rent}>Use this rent</Button>
```

### `<Callout>`

An aside that stands out from the text around it.

- `kind` (text), default `note`: `note`, `tip`, `warning`, or `danger`.
- `title` (text): Replaces the title the kind gives it.
- Content: What the callout says.

### `<Card>`

A panel that groups related content.

- `title` (text): A heading for the card.
- `subtitle` (text): A quieter line under the title.
- Content: The card's content.

```mdx
<Card title="This month">

You are on track.

</Card>
```

### `<Chart>`

A chart. `bar` compares amounts across categories, `line` and `area` show change over time, `pie` and `donut` show parts of a whole. Give one series with `values`, or several with <Series> tags inside it.

- `type` (text), default `bar`: `bar`, `rows`, `line`, `area`, `pie`, or `donut`. `rows` lays its bars on their side, with room for long names.
- `labels` (list): The category or period of each value, such as months.
- `values` (list): The numbers, for a chart with one series.
- `name` (text): The name of that one series.
- `title` (text): A title above the chart.
- `format` (text), default `number`: How values show: `number`, `money`, or `percent` (of a fraction).
- `symbol` (text), default `$`: The currency symbol `money` shows, such as `£` or `€`.
- `height` (number), default `180`: The plot's height, from 80 to 480.
- `stacked` (boolean), default `false`: Stacks the series of a `bar` or `rows` chart into one bar each.
- `target` (number): A level to compare with, drawn as a line across the plot.
- `targetLabel` (text): What the target is, such as `Budget`.
- Content: Any number of <Series> tags, up to 8.

```mdx
<Chart type="line" labels={["Jan", "Feb", "Mar"]} format="money">
  <Series name="Savings" values={cumsum([400, 450, 500])} />
  <Series name="Goal" values={[500, 1000, 1500]} />
</Chart>
```

### `<Checklist>`

Picks any number of options into a list variable, such as which categories to include. Start the variable at `{[]}`, or at the options that start ticked.

- `bind` (variable name), required: The list variable it changes.
- `options` (list), required: The values to choose between.
- `labels` (list): What each option says, in the same order; the values when left out.
- `label` (text): What is being chosen.

```mdx
<Checklist bind="included" options={["rent", "food", "travel"]} labels={["Rent", "Food", "Travel"]} label="Include" />
```

### `<Choice>`

Picks one of a few options into a variable, as a row of buttons or, with `kind="radio"`, a list of radio options.

- `bind` (variable name), required: The variable it sets.
- `options` (list), required: The values to choose between.
- `labels` (list): What each option says, in the same order; the values when left out.
- `label` (text): What is being chosen.
- `kind` (text), default `buttons`: `buttons`, a row for two to four short options, or `radio`, a list for longer ones.

```mdx
<Choice bind="plan" options={["steady", "aggressive"]} labels={["Steady", "Aggressive"]} />
```

### `<DataTable>`

A table of records, such as transactions from the application's data. For a table you write out yourself, use a Markdown table.

- `rows` (list), required: A list of records.
- `columns` (list): The fields to show, in order; every field of the first row when left out.
- `headers` (list): Column titles, in the same order; the field names when left out.
- `money` (list): Fields to show as amounts.
- `dates` (list): Fields to show as dates, such as `9 Mar 2027`.
- `symbol` (text), default `$`: The currency symbol `money` shows, such as `£` or `€`.

```mdx
<DataTable rows={transactions} columns={["date", "payee", "amount"]} money={["amount"]} />
```

### `<DateField>`

Picks a day into a variable, as text such as `2027-03-09`. It writes only days the calendar has.

- `bind` (variable name), required: The variable it writes.
- `label` (text): What to pick.
- `min` (text): The earliest day, such as `2027-01-01`.
- `max` (text): The latest day.

```mdx
<DateField bind="payday" label="Next payday" min={today} />
```

### `<Details>`

Content the user opens when they want it, such as how a figure was worked out, so the answer stays short.

- `title` (text), required: What opening it shows.
- `open` (boolean), default `false`: Whether it starts open: write `open` alone.
- `bind` (variable name): A true-or-false variable that holds whether it is open, when something else reads or sets it. It keeps its own otherwise.
- Content: What it shows when open.

```mdx
<Details title="How this is worked out">

Income less bills, divided by the days left.

</Details>
```

### `<Divider>`

A horizontal rule between sections.

- No props.

### `<Each>`

Repeats its content for every item of a list, such as a row for each account. The content reads the item by the name in `as`. Pressing something inside it knows which item it is on.

- `items` (list), required: The list, such as your data's `accounts`.
- `as` (text), default `item`: What the content calls the item.
- `index` (text): What the content calls the item's position, counted from 0.
- `limit` (number), default `50`, from 0 to 200: The most items to show.
- `empty` (text): What to say when the list is empty.
- `wrap` (boolean), default `false`: Lays the items side by side, wrapping onto more lines.
- Content: What each item shows.

```mdx
<Each items={accounts} as="account" empty="No accounts yet.">
  <Item title={account.name} value={account.balance} format="money" />
</Each>
```

### `<EditList>`

A list where the user types a new number beside each name, such as every budget for the month. The variable in `bind` holds only what they changed, as a record from each item's `key` to its number; start it at `{{}}` and send it with a `<Button>`.

- `items` (list), required: A list of records.
- `bind` (variable name), required: The record variable it changes.
- `value` (text), required: The field that holds each number.
- `key` (text), default `id`: The field that identifies each item.
- `title` (text), default `name`: The field that names each item.
- `caption` (text): A field to show under each name.
- `min` (number): The lowest number.
- `max` (number): The highest number.
- `format` (text), default `number`: `number`, or `money` to show the currency symbol beside each field.
- `symbol` (text), default `$`: The currency symbol `money` shows, such as `£` or `€`.

```mdx
<EditList items={budgets} value="planned" bind="changes" format="money" min={0} />
```

### `<Gauge>`

A ring that fills toward a goal, with the share in the middle, such as how much of a savings goal is there.

- `value` (number), required: How much there is.
- `max` (number), default `100`: The goal.
- `label` (text): What is measured.
- `format` (text), default `number`: How numbers show: `number`, `money`, or `percent` (of a fraction).
- `symbol` (text), default `$`: The currency symbol `money` shows, such as `£` or `€`.
- `tone` (text), default `accent`: The fill: `accent`, `positive`, `warning`, or `negative`.

```mdx
<Gauge label="Holiday" value={650} max={1000} format="money" />
```

### `<Heatmap>`

A grid of squares, darker where the number is larger, such as spending on each day of a month: seven columns, one row a week.

- `values` (list), required: The numbers, in reading order.
- `columns` (number), default `7`, from 1 to 31, whole: Squares in a row.
- `skip` (number), default `0`, from 0 to 30, whole: Blank squares before the first, so a month starts on its own weekday: 2 when it starts on a Wednesday.
- `headers` (list): Column titles, such as the days of the week.
- `label` (text): What the numbers are.
- `format` (text), default `number`: How numbers show: `number`, `money`, or `percent` (of a fraction).
- `symbol` (text), default `$`: The currency symbol `money` shows, such as `£` or `€`.

```mdx
<Heatmap values={pluck(days, "spent")} skip={2} headers={["M", "T", "W", "T", "F", "S", "S"]} label="Spent each day" format="money" />
```

### `<Item>`

One line of a list: a title with a quieter caption under it, an amount or text on the right, and optionally a meter below. Content between its tags, such as a `<Badge>` or a `<Button>`, sits at the end of the line.

- `title` (text), required: What the line is about.
- `caption` (text): A quieter line under the title.
- `value` (any): The amount, number, or text on the right.
- `max` (number): Draws a meter under the line: how much of `max` the `value` is.
- `format` (text), default `number`: How numbers show: `number`, `money`, or `percent` (of a fraction).
- `symbol` (text), default `$`: The currency symbol `money` shows, such as `£` or `€`.
- `tone` (text): Colours the value: `accent`, `positive`, `warning`, `negative`, or `muted`.
- Content: What sits at the end of the line.

```mdx
<Item title="Rent" caption="Due 1 March" value={1200} format="money" />
```

### `<Let>`

Declares a formula variable, recomputed whenever the variables it reads change. It shows nothing.

- `name` (text), required: The variable's name.
- `value` (any), required: The formula.

```mdx
<Let name="yearly" value={rent * 12} />
```

### `<NumberField>`

A field where the user types a number into a variable, such as an amount.

- `bind` (variable name), required: The number variable it writes.
- `label` (text): What to type.
- `placeholder` (text): Shown while the field is empty.
- `min` (number): The lowest value.
- `max` (number): The highest value.
- `format` (text), default `number`: `number`, or `money` to show the currency symbol beside the field.
- `symbol` (text), default `$`: The currency symbol `money` shows, such as `£` or `€`.

```mdx
<NumberField bind="amount" label="Amount" format="money" min={0} />
```

### `<Pressable>`

Content the user presses as a whole, such as a card for each option: text, figures, and layout inside, styled with `class`. It takes the same `action`, `value`, `set`, and `to` as a `<Button>`. It cannot hold buttons or inputs.

- `label` (text), required: What pressing it does, for screen readers and for hosts that show a plain button instead.
- `action` (text): The action to send the application, such as `apply` or `ask`.
- `value` (any): Sent with the action, evaluated when pressed.
- `set` (variable name): An input variable to set when pressed.
- `to` (any): The value `set` receives.
- Content: What it shows: text, figures, and layout, without buttons or inputs.

```mdx
<Pressable label="Choose the steady plan" action="choose" value="steady" class="rounded-xl p-4 gap-1 bg-surface">
  <Text class="font-semibold">Steady</Text>
  <Text class="text-sm text-muted">{money(saving)} a month</Text>
</Pressable>
```

### `<Progress>`

A meter: how much of a total is used, such as a category's budget. It turns red past the total.

- `value` (number), required: How much is used.
- `max` (number), default `100`: The total.
- `label` (text): What is measured.
- `format` (text), default `number`: How numbers show: `number`, `money`, or `percent` (of a fraction).
- `symbol` (text), default `$`: The currency symbol `money` shows, such as `£` or `€`.
- `tone` (text), default `accent`: The fill: `accent`, `positive`, `warning`, or `negative`.

```mdx
<Progress label="Groceries" value={412} max={600} format="money" />
```

### `<Row>`

Content side by side, wrapping onto more lines on narrow screens.

- `gap` (number), default `3`: Space between items, from 0 to 8.
- `equal` (boolean), default `false`: Gives every item the same width, as for a row of stats.
- `wrap` (boolean), default `true`: Wraps items onto more lines when they do not fit.
- `align` (text), default `center`: Cross-axis alignment: `start`, `center`, `end`, or `stretch`.
- `justify` (text), default `start`: Spacing along the row: `start`, `center`, `end`, or `between`.
- Content: The items, left to right.

### `<Select>`

Picks one of many options into a variable, such as an account or a category; use `<Choice>` when there are four or fewer.

- `bind` (variable name), required: The variable it sets.
- `options` (list), required: The values to choose between.
- `labels` (list): What each option says, in the same order; the values when left out.
- `label` (text): What is being chosen.
- `placeholder` (text), default `Choose…`: Shown before anything is chosen.

```mdx
<Select bind="from" options={pluck(accounts, "id")} labels={pluck(accounts, "name")} label="From" />
```

### `<Series>`

One named run of values inside a <Chart>.

- `name` (text), required: What the values are, for the legend.
- `values` (list), required: The numbers, one per label.

### `<Show>`

Content shown only while a condition holds; it follows the variables the condition reads.

- `when` (any), required: The condition, such as `{left < 0}`.
- Content: What to show.

```mdx
<Show when={left < 0}>

You are over budget.

</Show>
```

### `<Slider>`

Drags a number variable between `min` and `max`, and shows its value. Use it for a what-if the user explores, such as a monthly saving.

- `bind` (variable name), required: The number variable it changes.
- `min` (number), required: The lowest value.
- `max` (number), required: The highest value.
- `step` (number): The smallest change; any value between `min` and `max` when left out.
- `label` (text): What it changes.
- `format` (text), default `number`: How numbers show: `number`, `money`, or `percent` (of a fraction).
- `symbol` (text), default `$`: The currency symbol `money` shows, such as `£` or `€`.

```mdx
<Slider bind="saving" min={0} max={2000} step={50} label="Monthly saving" format="money" />
```

### `<Sparkline>`

A small line without axes, for the shape of a run of numbers beside its name; use a `<Chart>` when the reader needs the values.

- `values` (list), required: The numbers, oldest first.
- `label` (text): What the numbers are, for screen readers.
- `height` (number), default `32`, from 16 to 96: Its height.
- `tone` (text), default `accent`: The line: `accent`, `positive`, `warning`, or `negative`.
- `format` (text), default `number`: How numbers show: `number`, `money`, or `percent` (of a fraction).
- `symbol` (text), default `$`: The currency symbol `money` shows, such as `£` or `€`.

```mdx
<Sparkline values={pluck(months, "spent")} label="Spent each month" format="money" />
```

### `<Spinner>`

Shows that something is still being worked out, such as while you wait for the application.

- `label` (text), default `Loading`: What is happening.

### `<Stack>`

Content in a column.

- `gap` (number), default `3`: Space between items, from 0 to 8.
- Content: The items, top to bottom.

### `<Stat>`

A headline number with a label, and optionally its change.

- `label` (text), required: What the number is.
- `value` (any), required: The number, or text such as `{money(left)}`.
- `format` (text), default `number`: How numbers show: `number`, `money`, or `percent` (of a fraction).
- `symbol` (text), default `$`: The currency symbol `money` shows, such as `£` or `€`.
- `delta` (any): The change, such as `{-120}` or `"+4% vs May"`; it shows an arrow.
- `good` (text), default `up`: Which direction is good news: `up` or `down`.
- `trend` (list): How it got there: numbers to draw as a small line.
- `caption` (text): A quieter line under the number.

```mdx
<Stat label="Left to spend" value={left} format="money" delta={-120} />
```

### `<Stepper>`

Changes a number variable in steps with − and + buttons, for small counts or exact amounts; use a `<Slider>` to explore a range.

- `bind` (variable name), required: The number variable it changes.
- `step` (number), default `1`: How much one press changes it.
- `min` (number): The lowest value.
- `max` (number): The highest value.
- `label` (text): What it changes.
- `format` (text), default `number`: How numbers show: `number`, `money`, or `percent` (of a fraction).
- `symbol` (text), default `$`: The currency symbol `money` shows, such as `£` or `€`.

```mdx
<Stepper bind="rent" step={50} min={0} label="Rent" format="money" />
```

### `<Tab>`

One view inside `<Tabs>`.

- `label` (text), required: What its button says.
- Content: What the view shows.

### `<Tabs>`

Shows one of several views of the same thing, with a button for each. Put a `<Tab>` inside it for every view.

- `bind` (variable name): A number variable that holds the open tab, counted from 0, when something else reads or sets it. It keeps its own otherwise.
- Content: A `<Tab>` for each view.

```mdx
<Tabs>
<Tab label="This month">

You have spent {money(spent)}.

</Tab>
<Tab label="This year">

You have spent {money(year)}.

</Tab>
</Tabs>
```

### `<Text>`

Text styled with `class`, such as `text-xs text-muted` or `text-3xl font-bold text-positive`. Formulas inside it follow their variables.

- Content: The text, with Markdown and `{formulas}`.

```mdx
<Text class="text-3xl font-bold">{money(left)}</Text>
```

### `<TextField>`

A field where the user types text into a variable, such as a note.

- `bind` (variable name), required: The text variable it writes.
- `label` (text): What to type.
- `placeholder` (text): Shown while the field is empty.
- `max` (number): The most characters it takes.

### `<Toggle>`

Turns a true-or-false variable on and off, as a switch or, with `kind="checkbox"`, a checkbox.

- `bind` (variable name), required: The variable it turns on and off.
- `label` (text), required: What it turns on.
- `kind` (text), default `switch`: `switch` or `checkbox`.

```mdx
<Toggle bind="round_up" label="Round purchases up to save" />
```

### `<Var>`

Declares an input variable the user can change, with its starting value. Inputs and buttons write it; formulas, text, and charts that read it follow it. It shows nothing.

- `name` (text), required: The variable's name: letters, digits, and underscores.
- `value` (any), required: The starting value.

```mdx
<Var name="rent" value={1800} />
```

### `<View>`

A box for layouts the other components do not cover. Style it with `class`: flex direction, gaps, padding, sizes, rounded corners, borders, and colour roles. It lays its content out in a column unless `class` says `flex-row`.

- Content: Anything: text, figures, inputs, and other views.

```mdx
<View class="flex-row items-center gap-3 rounded-xl p-4 bg-surface">
  <Text class="flex-1 font-semibold">Rent</Text>
  <Text class="text-muted">{money(rent)}</Text>
</View>
```

## Styling

The built-in components already match the application, so style only what they do not cover. Every component takes a `class` of Tailwind utilities: layout (`flex-row`, `items-center`, `gap-3`, `grid grid-cols-2`), spacing (`p-4`, `mt-2`), size (`w-full`, `min-h-24`), type (`text-sm`, `font-semibold`, `text-center`), and shape (`rounded-xl`, `border`). With `<View>`, `<Text>`, and `<Pressable>` you can build layouts the other components do not have.

- Colours are roles, never values: `bg-surface`, `text-muted`, `border-line`, `bg-accent/20` for 20% opacity. Each role takes the application's own colour and follows light and dark appearance, so do not write hex colours or palette names such as `bg-blue-500`.
- A `class` can be a formula: `class={left < 0 ? "text-negative" : "text-positive"}`.
- Positioning (`absolute`, `fixed`, `z-…`, offsets, negative margins) and scrolling (`overflow-auto`, `overflow-scroll`) are refused, so your content stays in its own box.

| Role        | For                                                   |
| ----------- | ----------------------------------------------------- |
| `accent`    | Primary buttons, selected options, links, and meters. |
| `on-accent` | Text and icons on an accent background.               |
| `positive`  | Good news, such as money left over.                   |
| `warning`   | Something to watch, such as a budget nearly spent.    |
| `negative`  | Bad news, such as an overspent budget.                |
| `surface`   | Behind cards, stats, fields, and secondary buttons.   |
| `line`      | Hairlines: dividers, chart baselines, meter tracks.   |
| `muted`     | Secondary text: labels, captions, and axis values.    |
| `series-1`  | The first chart series.                               |
| `series-2`  | The second chart series.                              |
| `series-3`  | The third chart series.                               |
| `series-4`  | The fourth chart series.                              |
| `series-5`  | The fifth chart series.                               |
| `series-6`  | The sixth chart series.                               |
| `series-7`  | The seventh chart series.                             |
| `series-8`  | The eighth chart series.                              |

## Rules

- Keep it small: one or two ideas per answer. A document is limited to 65536 bytes, 1500 elements, and 128 variables, and a chart to 500 points.
- Label everything: a chart's title or the sentence before it says what it shows, and every number says what it is.
- Choose the chart by its job: `bar` to compare categories, `line` or `area` for change over time, `pie` or `donut` for parts of a whole with at most 8 slices.
- Use `format="money"` or `money()` for amounts.
- Pick inputs by their job: `<Slider>` to explore a range, `<Stepper>` for small counts or exact steps, `<Choice>` for one of a few options, `<Toggle>` for on and off, and fields for typed values.
- Build lists from the data with `<Each>`, so they stay right when it changes, rather than writing each line out.
- When something is wrong in a document, the application may send you the problems, each with its line and column. Fix them and send the whole document again.

## Example

```mdx
Here is where your month stands. Change the rent to see what is left.

<Var name="rent" value={1800} />
<Var name="groceries" value={600} />
<Let name="spent" value={rent + groceries} />
<Let name="left" value={4200 - spent} />

<Row equal>
  <Stat label="Spent" value={spent} format="money" />
  <Stat label="Left" value={left} format="money" delta={left - 1500} />
</Row>

<Slider bind="rent" min={1000} max={2500} step={50} label="Rent" format="money" />

<Chart type="donut" labels={["Rent", "Groceries", "Left"]} values={[rent, groceries, max(left, 0)]} format="money" />

<Show when={left < 0}>

<Callout kind="warning">You would overspend by **{money(-left)}**.</Callout>

</Show>

<Button action="apply" value={rent}>Use this rent</Button>
```
