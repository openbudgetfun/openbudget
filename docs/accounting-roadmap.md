# Accounting and tax roadmap

OpenBudget is growing from an envelope budget into the owner's whole financial back
office: personal budgeting, the bookkeeping Xero does today, and the return preparation an
accountant does. The UK target is an owner who can leave Xero and personally handle business
VAT, limited-company year-end accounts and personal Self Assessment. This document fixes the
scope decisions and the build order. The rules
themselves live in the domain skills under `.claude/skills/`; load the matching skill before
touching any of this work.

## Scope decisions

| Decision      | Choice                                                                                                              |
| ------------- | ------------------------------------------------------------------------------------------------------------------- |
| Jurisdictions | UK, US (federal), Nigeria and Germany; growing to 20 countries plus a universal layer (`docs/tax-jurisdictions.md`) |
| Entities      | Individuals, sole traders and limited companies in each                                                             |
| Xero jobs     | Bookkeeping, invoices and bills, VAT and sales tax returns, payroll                                                 |
| Filing        | UK owner filing is the target below; other jurisdictions and UK payroll remain **prepare only**.                    |
| Migration     | Import Xero CSV and report exports; no Xero API connection                                                          |

## UK owner filing target

LeptosKit client launch is a distribution milestone, not evidence that accounting or filing
is ready. Release each UK filing journey only after its readiness gates below pass. Until
then, show the user what remains and use an appropriate existing filing route; a checklist
alone does not complete a return. The choice to retain an accountant or filing agent remains
the user's, based on their circumstances.

Today the ledger has charts, journal posting and reversal, period locks and a trial balance;
the tax packs calculate figures from transaction lines. Xero import, full financial
statements, document and bank reconciliation, and these end-to-end filing journeys remain
to be built and verified. Existing tax pack findings below still need correction.

Build and verify in this order:

1. **VAT first.** Rehearse Xero export and import using a UK Demo Company; verify native
   headers before finalising parsers. Produce evidence tying the trial balance, profit and
   loss, balance sheet, aged receivables and payables, bank balances and VAT control to the
   source. Compare all nine VAT boxes against a prior closed return offline. Support the
   applicable VAT scheme and period based on the business's facts. Deliver a digitally
   linked journey from records to submission, either directly or through compatible
   bridging software. See HMRC's [VAT end-to-end guide](https://developer.service.hmrc.gov.uk/guides/vat-mtd-end-to-end-service-guide/),
   [digital record rules](https://www.gov.uk/charge-reclaim-record-vat/keeping-vat-records)
   and [compatible and bridging software guidance](https://www.gov.uk/guidance/find-software-thats-compatible-with-making-tax-digital-for-vat).
2. **Companies House statutory accounts.** Prepare the applicable accounts and disclosures,
   obtain director approval, and support filing separately from the tax return. Compare a
   prior closed annual filing offline. [Companies House guidance](https://www.gov.uk/government/publications/filing-your-companies-house-accounts/life-of-a-company-part-1-accounts)
   describes the filing routes and the move to software filing in April 2028.
3. **HMRC Company Tax Return.** Prepare the CT600, supplementary pages, computations and
   accounts for the actual accounting period, with iXBRL where applicable; support the HMRC
   submission separately. Compare a prior closed filing offline. See [HMRC's company filing guidance](https://www.gov.uk/government/publications/corporation-tax-commercial-software-suppliers)
   and [accounts format rules](https://www.gov.uk/government/publications/company-tax-returns-format-for-accounts-forming-part-of-an-online-return).
4. **Personal Self Assessment.** Prepare and support submission of SA100 and the schedules
   required by the person's facts, including director salary and dividends where relevant;
   compare a prior closed return offline. Use MTD for Income Tax only when mandated for the
   person. See [Self Assessment guidance](https://www.gov.uk/self-assessment-tax-returns)
   and [MTD applicability](https://www.gov.uk/guidance/use-making-tax-digital-for-income-tax/using-making-tax-digital-for-income-tax-for-the-first-time).

For every journey, retain source records, mappings, reconciliations, adjustments and prior
filing evidence for accountant handover. Require human review before submission and retain
each authority's receipt and status. A rejection is actionable; an unknown outcome must be
checked with the authority before retrying. Never re-file an accepted period; follow the
authority's amendment process instead. Offline rehearsals use demo or synthetic data and do
not transmit books externally. Never use personal books for training. Production credentials,
access and live filings are future steps, outside this roadmap update.

## What prepare-only scope leaves to the user

Some returns cannot be typed into a government portal by hand, so a prepare-only app cannot
complete them alone. The app must say so where it applies:

- **UK RTI payroll**: FPS and EPS must be sent by HMRC-recognised payroll software.
- **Germany**: Mein ELSTER entry by hand works for the income tax, EÜR and UStVA checklists;
  GmbH returns are prepared as amounts only.

Filing outside the UK owner target (for example ERiC for ELSTER) remains a separate decision.

Every figure is guidance for the user to check. A qualified professional should review the
first year of returns produced for each entity before the app replaces one.

## Build order

Deliver the UK target in the order above, with its ledger, import and tax dependencies as
needed. The following workstreams also cover the broader prepare-only scope. Each ships in
reviewable pull requests, with appropriate unit, widget and Patrol tests.

1. **Correct the existing tax packs.** Fix the audit findings below, with the skills' test
   vectors as regression tests.
2. **Complete the ledger foundation** (`double-entry-ledger`). Business entities get an accounting mode:
   chart-of-accounts templates per country and entity, immutable balanced journals, period
   locks, statement-line bank reconciliation, transaction and functional currency with
   realised and unrealised FX, and ledger-derived trial balance, profit and loss, balance
   sheet and cash flow. Envelope budgets read from the ledger rather than duplicating it.
3. **Contacts, invoices and bills.** Customer and supplier records, sales invoices, bills,
   credit notes, payments and allocations, gap-free numbering, legally complete invoice
   PDFs per country (German e-invoice formats ahead of the 2027 and 2028 mandates), and aged
   receivables and payables.
4. **VAT and sales tax** (`uk-vat-payroll`, `germany-tax`, `nigeria-tax`). Tax codes on
   every document line, VAT control accounts, the UK nine-box return and its schemes, the
   German UStVA by Kennzahl, the Nigerian monthly VAT return, and exports for bridging
   software.
5. **Payroll** (`uk-vat-payroll`). A UK PAYE, NIC and student-loan engine accepted against
   HMRC's published payroll test data, pay runs, payslips, and RTI figures. Other
   countries' payroll follows the same contract later.
6. **Returns.** Box-by-box checklists from the ledger: UK SA100 and supplementary pages,
   the CT600 computation and FRS 105 accounts figures, US 1040 with Schedules C and SE and
   Form 1120-S, German ELSTER forms keyed by Kennzahl, and Nigerian personal and company
   returns.
7. **Xero import** (`xero-migration`). Capture real exports from a Xero demo company as
   fixtures first, then import in the skill's order with trial-balance, aged AR/AP and
   bank tie-outs as hard gates.
8. **Assistant guardrails** (`tax-planning-guardrails`). Per-country perimeter rules,
   wording rules and the never-suggest list in the system prompt and MCP instructions,
   disclaimers on every opportunity, and rule versions recorded on proposals. This phase
   is part of the Money guide design (`docs/money-guide.md`).

## Audit findings in the current tax packs

Found while writing the skills on 5 November 2026. Source quality is in each skill.

### United Kingdom (`crates/openbudget-core/src/tax.rs`)

- Company tax runs on the 6 April tax year instead of the company's accounting period and
  the 1 April financial year.
- Capital allowances are AIA only: no £1m cap, pools, writing-down allowances, full
  expensing, first-year allowances or balancing charges.
- No associated companies, short-period or straddle handling, director's loan account or
  s455 charge (35.75% for loans from 6 April 2026), or dividend-legality check.
- The personal allowance taper uses total income instead of adjusted net income.
- Student loan repayments are not rounded down to whole pounds, and the base ignores the
  £2,000 unearned-income rule. A person cannot hold an undergraduate plan and a
  postgraduate loan together.
- Payments on account are half the balance instead of the statutory rule (50% of last
  year's income tax and Class 4, with the £1,000 and 80% exemptions).
- SA103F box references are wrong where the trading allowance applies (boxes 73 and 76).
- Business-use apportionment is applied to sales VAT as well as input VAT.
- The director salary comparison skips the lower earnings limit and Employment Allowance,
  and some thresholds are inline numbers instead of rule data.
- The FY2027 assumption text is stale: the rates are already held at 19% and 25%.

### United States (`crates/openbudget-core/src/tax.rs`)

- Tax is computed by bracket formula; the IRS Tax Table applies below $100,000 taxable
  income.
- NIIT MAGI adds back tax-exempt interest; it should add back only the foreign earned
  income exclusion.
- QBI drops to zero above the threshold instead of phasing in the wage and property limits.
- The $1,500 home-office cap is applied to the regular method as well as the simplified one.
- Missing: qualifying surviving spouse, the Schedule 1-A deductions, the SALT cap, CTC and
  EITC, AMT, additional Medicare tax on wages, negative AGI, S corporations and payroll.

### Nigeria (`crates/openbudget-core/src/tax.rs`)

- Only 2026 is supported; 2025 income still uses the old PITA and CITA regime.
- The minimum effective tax rate threshold is ₦50bn; section 57 says ₦20bn or a
  multinational group member.
- The small-company turnover ceiling is fixed at ₦50m. The gazetted Acts conflict
  (₦50m in the NTA, ₦100m in the NTAA), so it must be a configurable rule with a warning.
- Medical services are described as exempt; they are zero-rated. Land and buildings are
  exempt.
- Excess input VAT can be refunded on request, not only carried forward.
- Statute section citations for the small-company definitions are unverified.

### Germany (`crates/openbudget-core/src/tax.rs`)

- Filing deadlines ignore the §108 AO weekend roll-forward (for example 28 February 2027
  falls on a Sunday).
- Kirchensteuer is a fixed 9%; Bavaria and Baden-Württemberg levy 8%, so it is a profile
  input.
- The Arbeitnehmer-Pauschbetrag and the Basisrente cap are not applied per spouse on joint
  assessment, and the Basisrente headroom ignores statutory pension contributions.
- Children are not modelled, so Soli and Kirchensteuer overstate for parents.
- Every sole trader is treated as a Gewerbebetrieb; Freiberufler owe no Gewerbesteuer and
  file Anlage S.
- The Kleinunternehmer test checks the current year only; it needs the prior-year and
  current-year limits.
- Company lines cite KSt 1 instead of Anlage GK and ZVE, and no category carries its
  ELSTER Kennzahl.

### Assistant (`openbudget_kit_backend/src/api/agent.rs`)

- The system prompt has no per-country perimeter rules, wording rules or never-suggest
  list, and "building wealth" sits on the investment-advice line.
- The MCP path bypasses the system prompt and returns opportunities without disclaimers.
- Opportunity titles are imperatives ("Use your pension annual allowance", "Harvest
  capital losses") and are hard-coded rather than localised.
- Proposals do not record the rule version they were made under.
