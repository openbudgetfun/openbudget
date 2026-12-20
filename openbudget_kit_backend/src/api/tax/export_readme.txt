OpenBudget tax summary export
=============================

Period: {year_label} ({start} to {end})
Country: {country}
Summary currency: {currency}
Generated at: {generated} UTC

What is in this file set
------------------------

summary.csv
    One row per figure of the tax-ready summary: the header facts, income,
    expense, relief and tax-paid totals by category, sales tax collected and
    paid (in total, by the rate each line implies, and by quarter), digital
    asset figures per wallet, and one row per exchange rate the converted
    lines used. The "detail" column holds the line count, date range or rate
    that belongs to the row.

lines.csv
    One row per transaction line dated inside the period. Transfers between
    your own accounts are left out: they are movements, not taxable events.
    The columns are:

    date             The transaction date (UTC).
    payee            Who the transaction was with, when one is set.
    description      The transaction's description.
    amount           The line amount in its own currency, as a decimal
                     string at that currency's exponent.
    currency         The account currency of the amount.
    base amount      What the line added to its category total in the
                     summary currency: net of any sales tax on the line,
                     converted at the transaction date's rate, and cut to
                     the business-use share. Empty for a line that fed no
                     total.
    fx rate          The rate the conversion applied, as summary currency
                     per one unit of the line's currency. Empty when no
                     conversion happened.
    fx rate date     The date of that rate. A rate can fall back up to seven
                     days behind the line when its own day has no stored
                     quote; staleness is reported in summary.csv.
    fx rate source   market, manual or identity.
    category code    The tax category the line is coded to, as your
                     country's rules name it. Empty when the line had no
                     category, or when its universal category has no home in
                     your country's rules - those lines are counted as
                     uncategorised and fed no total.
    category label   The category's name.
    business use %   The share of the line used for business. The base
                     amount is that share of the net amount.
    sales tax        Any sales tax (VAT, GST) included in the line, in the
                     summary currency, always a positive amount. Whether it
                     was charged to customers or paid on purchases follows
                     the line's category.
    envelope         The envelope the line is assigned to, when one is.

README.txt
    This file.

How the amounts are written
---------------------------

Every amount is a decimal string at its currency's exponent - {currency}
carries {exponent} decimal place{plural}, so 1234 at exponent 2 is written 12.34 and a
zero-decimal currency never shows one. Nothing here passes through floating
point; summing the base amounts of lines.csv by category code reproduces the
matching total in summary.csv.

How currency conversion works
-----------------------------

A line in another currency is converted once, at the rate stored for its
transaction date: exact decimal arithmetic, rounded half up a single time
into the summary currency's minor units. Rates come from the stored daily
quotes (units of currency per one US dollar, cross-rated through USD), which
is why a rate date can sit up to seven days behind a line and why summary.csv
reports the source and staleness of every rate used.

Which rules these figures follow
--------------------------------

{rules}

A company reports under its own financial year; a person reports under the
country's tax year.

The honest small print
----------------------

OpenBudget prepared this summary from the transaction lines you tagged. It
is a guide to help you or your accountant prepare a return - it is not tax
advice, and OpenBudget does not file anything. Wallet figures are FIFO
estimates on stored valuations, not a disposal computation, and your
jurisdiction's cost-basis and matching rules may differ. Check the figures
against your records before you file.
