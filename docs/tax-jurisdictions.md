# Tax jurisdictions: from four countries to the world

November 2026 design proposal. The current Rust implementation is in [tax.rs](../crates/openbudget-core/src/tax.rs). The expansion plans below describe proposed work.
Companion: [`money-guide.md`](money-guide.md), which designs the assistant that explains these rules.

This proposal covers a two-tier approach to jurisdiction support, including country selection, the data needed for each pack and evidence requirements.

Contents:

1. [Decisions at a glance](#1-decisions-at-a-glance)
2. [Two tiers](#2-two-tiers)
3. [The 20 countries](#3-the-20-countries)
4. [The country-pack contract](#4-the-country-pack-contract)
5. [The evidence bar](#5-the-evidence-bar)
6. [The pipeline for a new country](#6-the-pipeline-for-a-new-country)
7. [Keeping packs current](#7-keeping-packs-current)
8. [The universal layer](#8-the-universal-layer)
9. [Risks and open questions](#10-risks-and-open-questions)

## 1. Decisions at a glance

1. **Two tiers.** Twenty countries get a full pack: computed returns, box-by-box checklists, opportunities and a filing calendar. Every other servable country gets the universal layer: entity defaults, VAT/GST/sales-tax rates, tax-tagged categories and an exportable tax-ready summary. Nigeria keeps its full pack as a 21st, maintained country.
2. **The 20** are the IMF's top 20 economies by nominal GDP. Russia is out because it is sanctioned, and China because it is very hard to serve. Poland and Taiwan, the next two, take their places. The UK, US and Germany are already built, which leaves 17 new packs.
3. **US state income tax is out.** The federal pack keeps detecting when a state return is likely and saying so. A sub-national tax is in when it is computed on the national return, and out when it is a separate return under its own law ([section 3.4](#34-sub-national-taxes)).
4. **One contract.** `TaxRulePack` grows to carry a manifest of what it covers, a versioned rule set with caveats, profile questions as data, a filing calendar, digital-asset rules and a map from universal categories. The four existing packs move onto it before any new country starts.
5. **Evidence before code.** Every pack starts as research that produces a skill: primary sources, test vectors, and an unverified list. Primary figures may compute anything. A secondary figure may compute a liability, but only with a visible caveat. Inferred, background and announced figures never compute. The unverified list is data that the app and the Money guide show.
6. **Maturity is visible.** A pack ships as `preview`. It becomes `reviewed` only after a qualified professional checks a year of its output. The four existing packs are `preview` today.
7. **Universal reference data** should work offline, with changes reviewed alongside the Rust code.
8. **The export is a ZIP of CSVs** behind a short-lived signed download link that the app opens with `url_launcher`. It adds no native dependency, so it needs no store release.
9. **Prepare only, as before.** No pack files anything. Direct filing stays a separate decision ([`accounting-roadmap.md`](accounting-roadmap.md)).

## 2. Two tiers

| Capability                                  | Full-pack country                                             | Universal-layer country                                                                                                                                    |
| ------------------------------------------- | ------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Entity defaults (currency, time zone, year) | Yes                                                           | Yes                                                                                                                                                        |
| Tax categories on lines and envelopes       | The pack's catalogue, each mapped to a return box             | The universal catalogue ([section 8.6](#86-universal-tax-categories))                                                                                      |
| VAT, GST or sales tax                       | Computed return by box, with schemes and thresholds           | Rates for reference, collected and paid totals by rate and quarter                                                                                         |
| Income and company tax                      | Computed liability, bands, credits, already-paid, balance due | Not computed                                                                                                                                               |
| Opportunities                               | Yes, under `tax-planning-guardrails`                          | None                                                                                                                                                       |
| Filing calendar                             | Computed deadlines with weekend and holiday roll-forward      | Tax-year start and end only                                                                                                                                |
| Crypto and capital gains                    | Gains under the country's own matching rules and exemptions   | Proceeds, cost and gain under a stated default method, with a caveat that local rules may differ                                                           |
| Tax-ready summary export                    | Yes                                                           | Yes                                                                                                                                                        |
| Money guide                                 | Rules, the user's figures and opportunities, cited            | Budgeting, the user's totals and universal facts. It declines country tax figures ([`money-guide.md`](money-guide.md#73-jurisdiction-states-and-refusals)) |

A country can also be **unserved**: comprehensively sanctioned, or blocked by counsel. It appears in no picker ([section 8.8](#88-countries-we-do-not-serve)).

## 3. The 20 countries

### 3.1 Method

Start from the IMF World Economic Outlook, October 2026 edition: 2025 nominal GDP in US dollars ([IMF DataMapper, NGDPD](https://www.imf.org/external/datamapper/NGDPD@WEO); ranked table read from [Worldometer's copy of that edition](https://www.worldometers.info/gdp/gdp-by-country/imf-2025-nominal-worldwide/) on 13 November 2026). Then apply three tests:

1. **Legal.** No comprehensive or sectoral sanctions that stop us serving residents or taking their payments.
2. **Practical.** The app stores list OpenBudget there, at least one payment rail works (store billing, Stripe or Solana USDC), we can lawfully hold residents' financial data on our servers, and an AI feature needs no prior licence.
3. **Meaningful.** Residents or small businesses file returns that our entity kinds (`individual`, `soleTrader`, `company`) map onto.

A country that fails test 1 or 2 is replaced by the next country in the ranking that passes all three.

### 3.2 The ranking and the verdicts

| Rank | Country        | 2025 GDP (US$) | Verdict                                                                |
| ---- | -------------- | -------------- | ---------------------------------------------------------------------- |
| 1    | United States  | 30.86tn        | **In**, built (federal)                                                |
| 2    | China          | 19.63tn        | **Out**, very hard ([section 3.3](#33-exclusions-and-hard-cases))      |
| 3    | Germany        | 5.12tn         | **In**, built                                                          |
| 4    | Japan          | 4.45tn         | **In**                                                                 |
| 5    | United Kingdom | 4.01tn         | **In**, built                                                          |
| 6    | India          | 3.91tn         | **In**                                                                 |
| 7    | France         | 3.38tn         | **In**                                                                 |
| 8    | Russia         | 2.57tn         | **Out**, sanctioned                                                    |
| 9    | Italy          | 2.55tn         | **In**                                                                 |
| 10   | Canada         | 2.32tn         | **In**, with provinces except Quebec's own return at first             |
| 11   | Brazil         | 2.28tn         | **In**                                                                 |
| 12   | Spain          | 1.91tn         | **In**, with the autonomous-community scales                           |
| 13   | South Korea    | 1.88tn         | **In**                                                                 |
| 14   | Australia      | 1.84tn         | **In**                                                                 |
| 15   | Mexico         | 1.84tn         | **In**                                                                 |
| 16   | Türkiye        | 1.60tn         | **In**                                                                 |
| 17   | Indonesia      | 1.45tn         | **In**                                                                 |
| 18   | Netherlands    | 1.32tn         | **In**                                                                 |
| 19   | Saudi Arabia   | 1.27tn         | **In**, business-led ([section 3.3](#33-exclusions-and-hard-cases))    |
| 20   | Switzerland    | 1.06tn         | **In**, with cantons ([section 3.3](#33-exclusions-and-hard-cases))    |
| 21   | Poland         | 1.04tn         | **In**, replaces China                                                 |
| 22   | Taiwan         | 0.92tn         | **In**, replaces Russia                                                |
| 23   | Belgium        | 0.73tn         | First alternate                                                        |
| 24   | Argentina      | 0.68tn         | Second alternate                                                       |
| 25   | Ireland        | 0.68tn         | Third alternate, the obvious pick if the owner prefers English sources |

Ranks 20 and 21 swap between editions: the October 2025 edition put Poland 20th and Switzerland 21st. Both are in, so the set does not depend on the edition. Nigeria (not in the top 25) keeps its pack and its maintenance, outside the 20.

### 3.3 Exclusions and hard cases

The facts below come from background knowledge and press. Each country's research task (T1) must confirm them from primary sources before any code depends on them.

- **Russia: out.** UK, EU and US sanctions, and none of our payment rails (Apple and Google billing, Stripe) work for Russian residents. Universal-layer data exists, with `servable: false` until counsel decides ([section 8.8](#88-countries-we-do-not-serve)).
- **China: out, very hard.** Personal financial information is sensitive personal information under PIPL, so holding it outside China needs a security assessment, a standard contract or certification. Apps in the China storefront need an MIIT filing. Public generative-AI services need a CAC filing. Google Play and Plaid are absent. Revisit only with a local partner. China stays in the universal layer, so someone keeping Chinese books from outside China can still use it, but the app is not distributed in the China storefront.
- **Saudi Arabia: in, business-led.** Individuals pay no personal income tax on employment income, so the personal-return section is `notApplicable`, with a short explainer card. The pack's weight is in business taxes: zakat for Saudi- and GCC-owned shares, corporate income tax for foreign-owned shares, VAT and withholding tax. Research must settle how zakat is computed on a Gregorian financial year against the Hijri year.
- **Switzerland: in, with cantons.** The return is cantonal: each of the 26 cantons assesses its own tax and the federal direct tax together, and about 2,100 communes apply their own multiplier. The pack ships the federal tax plus the six most populous cantons (Zurich, Bern, Vaud, Aargau, St. Gallen, Geneva), which hold more than half of residents. The commune multiplier is a profile input. Each further canton is one table task. In an unsupported canton, the personal and company sections fall back to the universal layer, and VAT stays full.
- **Taiwan: in.** It is listed as "Taiwan" in the country picker, as the app stores list it. The primary sources are in Traditional Chinese.
- **Türkiye: in.** High inflation brings yearly bracket revaluation and inflation-adjusted company accounts. Research must check how often figures change during a year.
- **Netherlands: in.** The Box 3 regime for savings and investments has been in transition since the Supreme Court rulings. Box 3 ships `partial`, with caveats, until a stable system is enacted.
- **South Korea: in.** Virtual-asset income tax has been deferred more than once. Research records its status as an `announced` caveat, and it never computes until enacted.
- **India: in.** Research must confirm whether the Income-tax Act 2025 replaces the 1961 Act for years starting 1 April 2026. If it does, the pack carries both regimes keyed by year, the way the Nigeria pack handles its 2026 change.
- **Brazil: in.** The consumption-tax reform (CBS and IBS replacing PIS, COFINS, ICMS and ISS) phases in over several years, and personal income tax changed for 2026. It is the highest-churn pack, so it is built last in its batch.

### 3.4 Sub-national taxes

**Rule:** a sub-national tax is in when the national return computes it, or when the return most residents file cannot be completed without it. A sub-national tax with its own return under its own law is out.

| Country       | Sub-national tax                                                    | Decision                                                                                |
| ------------- | ------------------------------------------------------------------- | --------------------------------------------------------------------------------------- |
| United States | 41 states and DC with wage income tax, plus local taxes             | **Out.** Detection only, as the `us-federal-tax` skill already says.                    |
| Canada        | Provincial and territorial tax on the T1; Quebec files its own TP-1 | **In** for the provinces on the T1. Quebec's TP-1 is a separate task in the same batch. |
| Spain         | Autonomous-community half of the IRPF scale                         | **In.** The Basque Country and Navarre (foral regimes) are `signpostOnly`.              |
| Italy         | Regional and municipal surcharges                                   | **In.** Regional rates are tables; the municipal rate is a profile input.               |
| Switzerland   | Cantonal and communal tax on the cantonal return                    | **In** for six cantons first ([section 3.3](#33-exclusions-and-hard-cases)).            |
| Japan         | Resident tax computed from the national return figures              | **In.**                                                                                 |
| South Korea   | Local income tax as a share of the national tax                     | **In.**                                                                                 |

US state income tax stays out for four reasons:

- 42 separate regimes, each with its own conformity to federal changes.
- Local taxes in New York City, Ohio municipalities and Pennsylvania.
- About forty more packs to keep current every year.
- Nine states have no wage income tax at all.

State sales-tax base rates are in the universal layer as subdivision data. Revisit after batch B2 with usage data. If it comes back, California and New York go first.

### 3.5 Build order

| Batch  | Countries, in order                              | Why this batch, and this place in the order                                                                                                                                                                                                           |
| ------ | ------------------------------------------------ | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **B1** | Australia, Canada, India                         | English primary sources and common-law shapes the GB and US packs already use: withholding plus self-assessment, and a GST that looks like VAT. Australia is the simplest. India has the most crypto users and the most complexity.                   |
| **B2** | France, Italy, Spain, Poland, Netherlands        | One shared EU VAT layer (reverse charge, intra-community supplies, OSS) serves all five and Germany. The Netherlands goes last because Box 3 is still moving.                                                                                         |
| **B3** | Japan, South Korea, Taiwan, Switzerland          | Sources outside the Latin script, and stricter reservations of tax advice to licensed professionals (research to confirm; see [`money-guide.md`](money-guide.md#74-reusing-tax-planning-guardrails)). Switzerland's cantons are the largest data job. |
| **B4** | Mexico, Brazil, Indonesia, Türkiye, Saudi Arabia | The most regulatory churn: Brazil's reform, Türkiye's inflation and Saudi zakat. Mexico goes first because it reuses B2's Spanish-language review.                                                                                                    |

Research for batch N+1 runs while batch N is coded.

## 4. The country-pack contract

### 4.1 What a pack is

Keep jurisdiction calculations and versioned rule data in `crates/openbudget-core`. Use integer minor units and make each result reproducible from the same inputs.

### 4.2 The interface

`TaxJurisdiction` stays an enum and gains one value per pack. Exhaustive switches in `TaxRules.forJurisdiction` and in chart-template selection then fail to compile until a pack is fully wired, which is the check we want. `TaxReport` and `TaxReportView` gain `rulesVersion`, `maturity`, `coverage` and `caveats`. `TaxReportLine` gains `section`, so the app can group lines by return section.

### 4.3 Sections

| Section          | A `full` section must produce                                                                                                                                                   |
| ---------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `personalReturn` | Taxable income by source, allowances, bands, credits, sub-national tax where [section 3.4](#34-sub-national-taxes) puts it in, tax already paid, balance due, return references |
| `selfEmployment` | Profit under the country's basis (cash or accruals), allowances, social contributions on self-employment, and the figures the personal return takes                             |
| `companyReturn`  | Taxable profit for an accounting period, rate periods and straddles, reliefs, the corporate tax and its payment dates                                                           |
| `indirectTax`    | Return boxes per period, registration threshold check, the schemes the pack supports, and output and input tax from line data                                                   |
| `capitalGains`   | Gains under the country's matching rules, exemptions, allowances, loss rules and rates                                                                                          |
| `digitalAssets`  | `DigitalAssetRules` ([section 4.8](#48-digital-assets-and-capital-gains)) and their effect on the report                                                                        |
| `filingCalendar` | Every return and payment deadline for each entity kind, rolled forward by the country's rule                                                                                    |
| `payroll`        | Out of scope for this program; `notBuilt` everywhere except where the accounting roadmap builds it                                                                              |

`partial` means the section computes, but the manifest names what it leaves out, and a caveat says so in the report. `signpostOnly` means the pack explains and points to a professional, and computes nothing. `notApplicable` means the tax does not exist for that entity kind there (Saudi personal income tax). The manifest is what the app shows on the tax overview, and what the Money guide reads to decide what it may answer.

### 4.4 Entity kinds and regimes

| `EntityKind` | Sections computed                                                          | Notes                                                                                                                         |
| ------------ | -------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------- |
| `individual` | `personalReturn`, `capitalGains`, `digitalAssets`                          | Linked sole trades feed in through `TaxInput.linked`, as today.                                                               |
| `soleTrader` | `selfEmployment`, `indirectTax`                                            | Its profit lands on the linked individual's personal return. Its own report shows the business schedule and the indirect tax. |
| `company`    | `companyReturn`, `indirectTax`, company `capitalGains` and `digitalAssets` | It is assessed on accounting periods from the entity's financial year end, never on the personal tax year.                    |

The three kinds stay. Country legal forms and regimes are a `regime` choice on the profile, declared by the pack as `TaxRegime` data. Examples: France's micro-entrepreneur versus réel, Italy's forfettario versus ordinario, India's presumptive schemes, Japan's blue versus white return, Brazil's MEI and Simples Nacional, Germany's Freiberufler versus Gewerbe (today's `einkunftsArt`), and a US S corporation election. Partnerships and trusts are out of scope. A pack marks them `signpostOnly` in its explainer.

Every pack's profile also asks two common questions that the guardrails require before any lever: whether the person is tax resident in the country, and whether they are a US person.

### 4.5 Tax years, accounting periods and versions

- **Individual tax year:** fixed per pack (`taxYear(startYear)`), with the authority's label (`2026/27`, `2026`, `FY2027`). `startYear` remains the key of every table.
- **Company periods:** the entity's financial year end defines the accounting period. The pack splits a period across rate years where rates changed, as the GB pack must do for the 1 April financial year.
- **Versions:** a `TaxRuleSet` per year carries `revision`. Any change to a figure of a published year bumps it, with a developer changeset saying what changed. Reports, exports and proposals record `rulesVersion` (`AgentProposal.rulesVersion` already exists). A closed year is never edited silently.
- **Unsupported years** throw `UnsupportedTaxYearException`, as today. The app shows "rules for 2027 are not in yet", and the universal summary still works.

### 4.6 Profiles as data

Each pack declares its profile questions for a shared LeptosKit form.
Use `crates/messages/catalog/app_en.arb` for localized questions and test stored profiles for compatibility.

### 4.7 Categories and the universal map

Pack categories stay as they are: codes prefixed by country (`fr.se.frais_de_deplacement`), labels in the authority's own language, and a `reportReference` box. Each pack also maps the universal catalogue onto its own codes, so a line tagged before the pack existed (or in another entity) lands in the right box. When a line carries a universal code, the report uses the mapped code. The server accepts universal codes on every entity ([section 8.6](#86-universal-tax-categories)).

### 4.8 Digital assets and capital gains

Crypto is where OpenBudget's wallets meet tax law, so this section is part of the contract, not an add-on.

A proposed lot engine in `crates/openbudget-core/src/tax.rs` matches disposals to acquisitions by each method. It keeps quantities as `BigInt` base units and money as integer minor units in the entity's base currency. The server feeds it from `wallet_transaction` rows and crypto account transactions. Each pack turns the engine's matched disposals into report lines under its own rules. Where data is missing (an unpriced token, an unknown cost, a transfer between the user's own wallets that looks like a disposal), the report carries a caveat and counts the affected rows. It never guesses.

### 4.9 What does not change

`TaxInput`, `TaxEntry`, integer minor units, basis-point rates, round-down slices, `TaxOpportunity` (with the guardrail fields [`money-guide.md`](money-guide.md#74-reusing-tax-planning-guardrails) adds), the server's `TaxService` flow, and prepare-only filing.

## 5. The evidence bar

### 5.1 Grades

Every figure, rule and deadline in a skill and in a table carries the grade the existing skills already use:

- **[P] primary:** statute, official gazette, the authority's own page, form or instructions, or the authority's published calculator or worked example.
- **[S] secondary:** a Big Four or law-firm summary, a reputable tax publisher, or an intergovernmental compilation (OECD, EU) for figures it does not itself enact.
- **[I] inferred:** derived by the researcher from P or S material, or a design inference.
- **[B] background:** known but not fetched in this research.
- **announced:** published as policy and not yet law. It is a flag that sits on top of a grade.

### 5.2 What each grade may do

| Grade     | Computes a liability     | Computes an opportunity saving | Shown to the user                               |
| --------- | ------------------------ | ------------------------------ | ----------------------------------------------- |
| P         | Yes                      | Yes                            | Source link and verified-on date                |
| S         | Yes, with a caveat       | No                             | "From a secondary source" badge on the line     |
| I or B    | No; marks "needs review" | No                             | The caveat, and the line shows no figure        |
| announced | Never                    | Never                          | "Announced, not yet law" with the expected date |

A pack reaches `reviewed` only when every figure its `full` sections use is P.

### 5.3 Test vectors

Each skill's `references/test-vectors.md` carries numbered vectors, and the tests encode every one with zero tolerance unless the vector states one. For each section and each supported year, the minimum is:

- a zero or below-threshold case;
- both sides of every band edge, threshold and taper, to one minor unit;
- a typical case and a high-income case;
- one case per regime the pack supports;
- at least one **official** vector where the authority publishes a calculator or worked example (HMRC, BMF, ATO and CRA all do). Its source and the date it was run go in the vector.

Vectors are computed twice by the researcher, once by hand from the formula and once with independent integer arithmetic, before any pack code exists. That is the method the German skill used. Proposed cross-pack tests check that:

- every `TaxJurisdiction` has a pack and every pack's sections match its manifest;
- category codes carry the country prefix and are unique;
- every universal code maps or is declared unmapped;
- every `TaxRuleSet` has sources, a `verifiedOn` date and unique caveat ids, and every caveat has a `recheckBy` date;
- profile JSON round-trips and every question's ARB key exists;
- reports are deterministic;
- deadlines never fall on a rest day the pack knows.

### 5.4 The unverified list in the product

The skill's "Unverified and changing" section is the researcher's reasoning. The pack's `TaxRuleCaveat` rows are what the product shows:

- The report screen gets a "What we could not verify" section listing the caveats that touch the sections and figures the report used. Lines computed from S figures carry a badge.
- A `preview` pack shows a banner: "Preview: these figures have not yet been checked by a tax professional."
- Tool results and MCP payloads carry the caveats, so an external agent sees them too.
- The Money guide must mention any caveat that touches a figure it quotes ([`money-guide.md`](money-guide.md#73-jurisdiction-states-and-refusals)).

### 5.5 Maturity

`preview` is the shipping state for every new pack. `reviewed` needs a qualified professional in the country to check one year of output for each entity kind the pack covers, against real or realistic books. The owner records it, not an agent, by setting the manifest's maturity in a reviewed pull request that names the reviewer's qualification (never the person).

## 6. The pipeline for a new country

Every country goes through the same five steps.

1. **Research → skill.** A research agent writes `.claude/skills/<country>-tax/`. It holds a `SKILL.md` with the core rules, a "Where it lives" section and an "Unverified and changing" section, and references for:
   - rates and allowances per year;
   - the return form map;
   - self-employment;
   - company tax;
   - indirect tax;
   - capital gains and crypto;
   - the filing calendar;
   - the advice perimeter (who may give tax advice there);
   - test vectors.

   Figures come from primary sources first and carry grades, and the research date is stated. No pack code is written in this step.
2. **Tables, profile, categories, calendar.** The pack skeleton: `TaxRuleSet` and typed tables for the current and previous year, the profile and its questions, categories with return references and the universal map, the chart-of-accounts template, deadlines, and a `preview` manifest.
3. **Computation.** One task per section group, each encoding the skill's vectors as tests.
4. **Money guide.** Knowledge cards from the skill, a perimeter card, and at least 20 golden questions that pass the eval ([`money-guide.md`](money-guide.md#8-evaluation)).
5. **Professional review** (owner): `preview` → `reviewed`.

Load the new skill before touching that country's code, as the root `CLAUDE.md` requires for the existing ones.

## 7. Keeping packs current

- **Every year table must exist before its year starts**, or as soon as the authority publishes the figures. Each skill records its country's annual cycle and when next year's figures appear (for example: IRS inflation adjustments each autumn, the UK Budget each autumn, India's Union Budget on 1 February, Australia's Budget in May). One "add `<cc>` `<year>` tables" task per country per year is a standing, well-scoped task: research the delta, add the table, add vectors, then bump revisions where needed.
- **Provisional years.** When a year starts before its figures are published, a pack may add a `provisional` rule set that repeats the previous year's figures. It is labelled "provisional: uses 2026 figures" on every screen, export and Money guide answer, and is replaced as soon as figures exist. It is never silent.
- **Mid-year changes** (an emergency budget, a court ruling) get a revision bump and a caveat while they settle.
- **Review dates.** A future freshness check needs versioned country data and explicit review dates. No scheduled check currently runs.
- **In the app**, a report whose `verifiedOn` is more than 12 months old shows "rules last checked on …" in amber.
- **Cost:** about 21 tasks a year for the year tables, plus re-checks. They suit the cheapest implementation rung once the researcher has written the delta into the skill.

## 8. The universal layer

### 8.1 What it holds

For every ISO 3166-1 country:

- English name, `servable` flag, currencies (the first is the default), time zones (the first is the default);
- the individual tax year (start month and day, and the calendar it follows) and the default company year end;
- indirect tax: kind (`vat`, `gst`, `salesTax`, `consumptionTax`, `none`), local name, exact rates with labels and effective dates, the registration threshold when known, the default return frequency, and optional subdivision rates;
- the tax authority's name and URL;
- sources, grades, `verifiedOn`, `recheckBy` and caveats.

### 8.2 Storage: generated core constants, not a table

| Option                                       | For                                                                      | Against                                                                                                   |
| -------------------------------------------- | ------------------------------------------------------------------------ | --------------------------------------------------------------------------------------------------------- |
| **Generated constants in `openbudget-core`** | Available offline, reviewed with code and covered by deterministic tests | Rate changes require a new release                                                                        |
| Postgres reference table                     | Hot updates                                                              | A migration, admin tooling, an app fetch before entity creation, and two sources of truth with core logic |

**Decision: generated constants.** Effective dates let a known future rate change land ahead of time, so a release is rarely urgent.
Proposed country files would live alongside the shared Rust data. Keep a separate source file per country, with a reproducible build and a consistency check.

### 8.3 Country file format

Illustrative values, not research:

```json
{
  "code": "XX",
  "name": "Example Republic",
  "servable": true,
  "currencies": ["XXC"],
  "timeZones": ["Region/City"],
  "individualTaxYear": {
    "startMonth": 1,
    "startDay": 1,
    "calendar": "gregorian"
  },
  "companyYearEndDefault": { "month": 12, "day": 31 },
  "indirectTax": {
    "kind": "vat",
    "localName": "Value Added Tax",
    "rates": [
      {
        "label": "standard",
        "ratePerMillion": 160000,
        "from": "2020-01-01",
        "source": 0
      },
      {
        "label": "reduced",
        "ratePerMillion": 80000,
        "from": "2020-01-01",
        "appliesTo": "food and medicines",
        "source": 0
      }
    ],
    "registrationThreshold": {
      "amountMinor": 500000000,
      "currency": "XXC",
      "period": "rolling12Months",
      "source": 1
    },
    "returnFrequency": "monthly",
    "subdivisions": []
  },
  "authority": {
    "name": "Example Revenue Authority",
    "url": "https://revenue.example"
  },
  "sources": [
    {
      "title": "VAT Act, section 5",
      "url": "https://revenue.example/vat-act",
      "grade": "primary",
      "retrievedOn": "2026-11-20"
    },
    {
      "title": "Registration guide",
      "url": "https://revenue.example/register",
      "grade": "primary",
      "retrievedOn": "2026-11-20"
    }
  ],
  "verifiedOn": "2026-11-20",
  "recheckBy": "2027-07-01",
  "caveats": []
}
```

- `calendar` is a CLDR calendar identifier (`gregorian` for almost every country; `persian`, `ethiopic`, `islamic`, `islamic-umalqura`, and so on), and the schema rejects unknown values. Nepal's Bikram Sambat has no CLDR identifier, so it is spelled `bikram-sambat`. Some countries' tax years follow another calendar (Iran, Nepal, Ethiopia, Afghanistan). For those the entity's Gregorian `fiscalYearEnd` is the nearest approximation, with a caveat on screen. None of the 20 needs this.
- `ratePerMillion` is the exact rate as an integer in millionths of the taxed amount: 1% is `10000`, so fractional rates such as Québec's 9.975% QST (`99750`) or Minnesota's 6.875% sales tax (`68750`) are never rounded. A source and grade back every rate, and a source appears in `sources` once only — the parser rejects a repeated caveat or source and fails the generator and CI.
- `subdivisions` carries ISO 3166-2 codes with their own rates: US state sales-tax base rates, Canadian provincial GST/HST/PST, Indian state codes where they matter. Local rates (US counties and cities) are out: the user enters the rate on the receipt.
- `CurrencyCode` grows from 27 values to every active ISO 4217 currency, generated from `iso4217.json`. BTC stays. The FX provider (currencyapi.com) prices most of them. A currency it does not price works as a base currency, and cross-currency writes ask for a manual rate through the existing `FxRateUnavailableException` path.

### 8.4 Sources

| Field                    | Source, in order of preference                                                                                                        |
| ------------------------ | ------------------------------------------------------------------------------------------------------------------------------------- |
| Country list and names   | ISO 3166-1 via the IANA tz `iso3166.tab` [P]                                                                                          |
| Currencies and exponents | ISO 4217 list published by SIX, the maintenance agency [P]                                                                            |
| Time zones               | IANA tz database `zone.tab` [P], plus a short hand-kept list of defaults for countries with several zones                             |
| Tax years                | The tax authority [P]; otherwise a secondary compilation [S]                                                                          |
| EU VAT rates             | The European Commission's published table of VAT rates in the member states [P]; where it and a national VAT act differ, the act wins |
| OECD members' rates      | OECD Consumption Tax Trends tables [S], confirmed against the authority [P] where reachable                                           |
| Everyone else            | The tax authority [P]; a Big Four indirect-tax guide or the PwC Worldwide Tax Summaries as [S] when the authority is unreachable      |

Take facts only, cite them, and copy no prose. Every S field carries a caveat, and the app shows "from a secondary source" next to it.

### 8.5 Freshness

- Each country has a `recheckBy` date: at most 12 months away, and earlier when a known change is coming. The weekly freshness workflow ([section 7](#7-keeping-packs-current)) reports overdue countries by region.
- A standing task per region per half-year re-verifies the rates of the countries that are overdue. It suits a cheap research agent, with a diff of what changed in the PR body.
- Rates are effective-dated, never overwritten. A change adds a row with `from`, and the old row gains `to`. Exports of past years therefore use the rates that applied then.

### 8.6 Universal tax categories

A proposed country-neutral catalogue in `crates/openbudget-core/src/tax.rs`, with codes prefixed `universal.`:

- **Income:** employment, self-employment turnover, interest, dividends, rent, pensions, capital gains, digital-asset disposals, digital-asset income (staking, mining, airdrops), other.
- **Business expenses:** cost of goods, office, rent, utilities, phone and internet, software, travel, vehicle, meals, professional fees, insurance, equipment, wages, bank fees, marketing, training, other.
- **Reliefs and contributions:** pension, charitable gifts, medical, education, childcare, mortgage interest, social contributions.
- **Tax paid:** income tax withheld, tax instalments, VAT/GST paid on purchases, VAT/GST collected on sales.
- **Out of scope:** transfers, loans, gifts received, owner capital and drawings.

The server accepts universal codes on every entity. Entities in a country with no pack use only these. Each pack maps them to its own codes ([section 4.7](#47-categories-and-the-universal-map)). Labels are ARB keys.

### 8.7 Tax-ready summary export

`TaxSummaryService` builds one `TaxSummaryView` for any entity and year. A pack country uses the pack's tax year; any other country uses the universal tax year, or the entity's financial year for companies. It holds:

- a header: entity kind, country, base currency, period, generated-at time, `rulesVersion` (pack countries) or `verifiedOn` (universal), and the disclaimer key;
- totals by category for income, expenses (after business-use share), reliefs and tax paid;
- VAT/GST collected and paid, by rate and by quarter, from `salesTaxMinor` on lines;
- digital assets per wallet: proceeds, cost, gain, the matching method used, and the caveats;
- FX notes: lines converted from another currency, the rate sources used, and manual rates;
- the count of uncategorised lines.

**Export:** `tax.createExportLink(entityId, startYear)` returns a URL with a signed token. The token is an HMAC over user, entity, year and expiry, valid for 10 minutes, and needs no table. A Relic web route serves a ZIP containing:

- `summary.csv`: the view above;
- `lines.csv`: every transaction line in the period, with date, payee, description, amount and currency, base amount, FX rate, rate date and rate source, category code and label, business-use share, sales tax, and envelope;
- `README.txt`: what each column means, the FX method, the rules version and the disclaimer.

Amounts are decimal strings at the currency's exponent, never floats. A test asserts that `lines.csv` sums to `summary.csv`. The app opens the link with `url_launcher`, which it already depends on, so the feature needs no native change and no store release. A PDF summary for accountants is a later task.

### 8.8 Countries we do not serve

The `servable` flag hides a country from every picker and blocks entity creation there. Which countries are blocked is a legal decision for counsel ([section 10](#10-risks-and-open-questions), Q1). Until counsel answers, the default list is the jurisdictions under comprehensive UK, EU or US sanctions on the day we ship, plus Russia and Belarus, which are under broad sectoral sanctions.

## 10. Risks and open questions

### Risks

1. **Maintenance outgrows the build.** Twenty-one packs need about 21 year-table tasks a year, plus mid-year changes, plus Money guide cards. If the freshness workflow's issues go unworked, packs drift silently. Mitigation: the `recheckBy` issues, amber "last checked" labels, and provisional years that say so. Budget a standing slice of each month for upkeep before starting the next batch.
2. **Advice-perimeter law.** Germany reserves individual tax advice (StBerG §5), and research is expected to find similar reservations elsewhere, Japan and France among them. A strong Money guide on the wrong side of such a law is a legal risk, not a bug. Mitigation: a perimeter card per country, `signpostOnly` sections where law requires, and counsel review before each country's guide goes live.
3. **Professional review is the bottleneck.** `reviewed` needs a qualified person per country. Without one, a country stays `preview` indefinitely. That is honest, but it caps what we can claim.

### Open questions for the owner

| #  | Question                                                                                                            | Default if not answered                                                                   |
| -- | ------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------- |
| Q1 | Which jurisdictions does OpenBudget block outright? It depends on where the company is incorporated and on counsel. | Comprehensive UK, EU or US sanctions targets on the day we ship, plus Russia and Belarus. |
| Q2 | Is Taiwan acceptable as the 20th, or should Ireland (English sources, euro, many expats) take its place?            | Taiwan, by the ranking rule.                                                              |
| Q3 | Who reviews each pack professionally, and is a paid review per country in budget?                                   | Packs ship as `preview` until a review happens.                                           |
| Q4 | Should US state income tax return once the batches are done, starting with California and New York?                 | No; revisit after B2 with usage data.                                                     |
