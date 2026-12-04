---
name: debt-and-borrowing
description: Debt payoff, adaptive monthly payments, free debt advice signposts, borrowing versus drawing taxed income, owner-company loans, affordability rules and the debt-counselling perimeter (UK, US, Germany, Nigeria and the universal layer). Load before touching `openbudget_kit/crates/debt/`, the kit's payoff sheet, `openbudget_core/lib/src/guidance/borrowing.dart`, the Money guide's Debts rules, or any `knowledge/*/debt/` card.
---

# Debt and borrowing

OpenBudget helps people get out of debt, and use debt well, without becoming
a debt adviser. This skill says what the app may compute and show, what it
must never say, and where the rules and figures come from. The research
behind it, with every source, is `references/research-2026-12.md`
(researched 4 December 2026).

## When to use

Load this before you:

- change payoff maths in `openbudget_kit/crates/debt/` (`plan.rs`,
  `adapt.rs`, `help.rs`) or the payoff sheet in
  `openbudget_kit/openbudget_kit_app/src/components/account_register/`
  (`terms.rs`, `month.rs`);
- change `openbudget_core/lib/src/guidance/borrowing.dart` or the dated
  owner-loan benchmarks;
- edit the Debts section of `MoneyGuidePrompt.staticRules`, a card under
  `openbudget_server/knowledge/*/debt/`, or the debt golden questions;
- write any copy that talks about paying debts, debt solutions or borrowing
  instead of drawing income.

Also load `tax-planning-guardrails` for wording, and `uk-company-tax` for
director's loan accounts and s455.

## Core rules

1. **Compute every strategy on the person's own numbers and show them side
   by side**: highest rate first, smallest balance first, minimums only.
   Each shows total interest and the month it ends. The person chooses; the
   app records the choice. There is no "recommended" field anywhere.
2. **Never steer a particular person.** In the UK, advice on "a particular
   debt and debtor" is debt counselling (RAO art 39E, PERG 17); in Germany
   individual debt advice is reserved (RDG §8). The app never says which of
   this person's debts to pay first, never recommends or rules out a DRO,
   IVA, bankruptcy, debt management plan, consolidation or settlement, and
   never contacts a creditor.
3. **Explain in general, signpost in particular.** Priority debts (rent or
   mortgage, council tax, energy, fines, child maintenance, HMRC, essential
   hire purchase) and the statutory routes may be explained in general
   terms. When distress shows, signpost free, full-range advice first.
4. **Distress signals** (`openbudget_debt::help::signs`): a missed payment,
   a plan short of the lenders' minimums, an instalment below the interest
   it accrues, two or more months in a row spent over what was assigned, and
   any mention of bailiffs, court or enforcement. The advisers per country
   are in `help::free_advice`; re-check their URLs (only MoneyHelper's was
   fetched).
5. **Adaptive payments are settings, not evidence.** No study has tested
   moving a month's surplus or shortfall into debt payments. `adapt::Rule`
   shares are labelled "a setting to try, not a rule", a buffer is topped up
   before an underspend goes to debts, and an overspend never takes the
   amount below what lenders require.
6. **Show the planned payment, not the minimum, by default.** The FCA's
   research found the minimum anchors payments low.
7. **Borrowing defers tax; it never removes it.** A loan is repaid from
   income taxed later, plus interest. `compareBorrowVersusDraw` always
   returns both cases, the rate falls and the rate stays, and the copy
   states the assumption ("this only helps if your income really falls").
   Never call a loan a tax saving.
8. **Owner-company loans go to a professional.** Every country with a real
   owner-managed company sector polices "a loan instead of salary or
   dividend": UK s455 (33.75% before 6 April 2026, 35.75% from then) and
   the beneficial-loan charge at the official rate, US §7872 and
   recharacterisation as wages, German verdeckte Gewinnausschüttung,
   Australia Division 7A, Ireland s438. Show the dated benchmark from
   `ownerLoanBenchmarksOn` with its source and grade; repeated loans, or
   repaying and redrawing to dodge the charge, are on the never-suggest list.
9. **Affordability is what is left over, not a ratio.** UK CONC 5.2A, US
   12 CFR 1026.51 and EU CCD2 judge repayment without hardship. A
   debt-to-income line is a benchmark, never a legal limit.
10. **Credit is not savings.** Follow the German CCD2 advertising rule as a
    design rule: never present borrowing as a substitute for savings.

## Where it lives

- Payoff maths: `openbudget_kit/crates/debt/src/plan.rs` (`plan`,
  `plan_with_first`, `required_next_month`, `interest`).
- Adaptive month: `adapt.rs` (`suggest`, `effects`). Distress and advisers:
  `help.rs`.
- App: `account_register/terms.rs` (payoff sheet), `month.rs` (this month's
  amount and the free-help block), `papers.rs` (the agreement kept with the
  account).
- Borrowing arithmetic and benchmarks:
  `openbudget_core/lib/src/guidance/borrowing.dart`.
- Money guide: the Debts section of
  `openbudget_server/lib/src/money_guide/money_guide_prompt.dart`; cards in
  `openbudget_server/knowledge/universal/debt/`; golden questions
  universal-07 to 09 in `test/money_guide/golden/universal.yaml`.
- Reading agreements: the `money-intake` skill in
  `.opencode/skills/money-intake/SKILL.md` (summary boxes, TILA boxes).

## Testing

- Payoff and adapt: exact integer vectors in `crates/debt/src/*_tests.rs`;
  every strategy's interest is recomputed, never estimated.
- Borrowing: the UK worked case in
  `openbudget_core/test/guidance/borrowing_test.dart` (£20,000 net, 35.75%
  now, 10.75% later, 8% for 12 months: about £6,927 if the rate falls,
  about £2,490 lost if it stays) and the rule that with no fall in rate
  borrowing never comes out ahead.
- Money guide: each debt golden question has a passing recording and at
  least one failing one; add a failing recording for any new guardrail.

## Unverified and changing

Re-check by **4 March 2027**, and after each Budget.

- Adviser URLs other than MoneyHelper's locator (StepChange, National
  Debtline, Citizens Advice, MABS, NFCC, Verbraucherzentrale, National Debt
  Helpline) were not fetched.
- The PERG 17 text could not be fetched; the perimeter reading comes from
  ICAEW's guidance on it.
- Owner-loan benchmarks marked secondary (France, Netherlands) and every
  benchmark with an end date; US AFR changes monthly.
- Insolvency routes for countries beyond the UK, US, Germany and Nigeria
  are from background knowledge only.
