# Borrowing beats taxed income only on timing

Across all 18 jurisdictions researched, borrowing almost never saves tax. It moves tax to a later date. Interest relief goes to borrowing that produces taxable income, such as a business, a let property or (narrowly) investments, and almost never to consumer debt or the family home. The exceptions are capped and specific: the US $750,000 mortgage cap and a temporary 2025–2028 deduction for car-loan interest, the Netherlands' capped mortgage-interest deduction, Italy's 19% credit, Kenya's KES 360,000 deduction, India's ₹2 lakh, Nigeria's deduction for loans to develop an owner-occupied house, Japan's housing-loan credit and Ireland's half-value 2026 credit. Every country with a meaningful owner-managed company sector polices the "take a loan instead of salary or dividend" move. Examples are the UK's 35.75% s455 charge and 3.75% benefit-in-kind rate, US §7872 and recharacterisation as wages, Germany's verdeckte Gewinnausschüttung, Australia's Division 7A, Ireland's s438, the Netherlands' €500,000 excessive-borrowing rule, and Brazil's new dividend withholding. A genuine saving exists only when the user's marginal rate will really fall before the loan is repaid, by more than the interest costs. OpenBudget can show that arithmetic as a side-by-side calculation the user chooses from. It cannot recommend which debt to pay or which insolvency route to take: in the UK that is regulated debt counselling. The behavioural evidence supports default avalanche ordering with a visible snowball alternative, a planned payment shown instead of the minimum, automated fixed payments, and watching for relapse after consolidation. On the tooling side, one MIT-licensed skill pack has a deterministic engine worth porting, and the US government tax engines are public domain. PolicyEngine and OpenFisca are AGPL and should be used only as test oracles. Benchmarks show frontier models still file wrong whole returns often enough that tax must be computed in code.

## Interest relief follows income, not need, in every jurisdiction

In all four core jurisdictions, interest is deductible only when the loan produces taxable income. **UK individuals get no relief on main-residence or consumer interest.** ITA 2007 s383 limits relief to the listed loan types ([legislation.gov.uk s383](https://www.legislation.gov.uk/ukpga/2007/3/section/383)). The useful listed types are loans to buy into or lend to a trading close company or a partnership, and that relief is capped by s24A at the greater of **£50,000 and 25% of adjusted total income** ([s24A](https://www.legislation.gov.uk/ukpga/2007/3/section/24A)). Residential buy-to-let finance costs get no deduction. Instead they earn a **20% basic-rate tax reduction** on the lowest of finance costs, property profits and adjusted total income above the personal allowance ([ITTOIA s272A](https://www.legislation.gov.uk/ukpga/2005/5/section/272A)). Sole traders deduct interest only on borrowing that is wholly and exclusively for the trade ([ITTOIA s34](https://www.legislation.gov.uk/ukpga/2005/5/section/34)). HMRC disallows interest to the extent the account is overdrawn because drawings exceeded capital plus profits ([BIM45700](https://www.gov.uk/hmrc-internal-manuals/business-income-manual/bim45700)). One correction to the brief: **the £500 cash-basis interest cap was abolished from 2024/25**. GOV.UK says the reform "removes this interest restriction entirely" ([GOV.UK cash basis](https://gov.uk/government/publications/expanding-the-income-tax-cash-basis-for-self-employed-individuals-and-partnerships/expanding-the-cash-basis)). Companies deduct interest under the loan relationship rules ([CTA 2009 Part 5](https://www.legislation.gov.uk/ukpga/2009/4/part/5)). Interest owed to a participator that stays unpaid 12 months after the period end is deductible only when paid ([CTA 2009 s375](https://www.legislation.gov.uk/ukpga/2009/4/section/375)). The Corporate Interest Restriction bites only above **£2m** of net interest ([TIOPA Part 10](https://www.legislation.gov.uk/ukpga/2010/8/part/10)), so it never reaches an owner-managed company.

**The US is the main exception to the no-home-relief pattern, and OBBBA made it permanent.** The current §163(h)(3)(F) text has no end date for the **$750,000** acquisition-debt cap or for the suspension of home-equity interest ([26 USC 163](https://www.law.cornell.edu/uscode/text/26/163)). Home-equity interest is deductible only if the money bought, built or substantially improved the home that secures it ([IRS Pub 936](https://www.irs.gov/publications/p936)). Mortgage insurance premiums count as interest again from 2026, phasing out between $100,000 and $109,000 of AGI. A new §68 haircut cuts itemized deductions by 2/37 for taxpayers in the 37% bracket ([Thomson Reuters](https://tax.thomsonreuters.com/news/what-obbb-means-for-your-clients-itemized-deductions/)). Most households get no benefit at all: the 2026 standard deduction is **$32,200 joint and $16,100 single** ([Rev. Proc. 2025-32](https://www.irs.gov/pub/irs-drop/rp-25-32.pdf)), so the app must compute itemized minus standard before it calls anything a "tax saving".

OBBBA also added a **car-loan interest deduction of up to $10,000 a year for 2025–2028**. It covers new, US-assembled personal vehicles bought on a first-lien loan, and it phases out by $200 per $1,000 of MAGI above $100,000 ($200,000 joint) ([Nellen, SJSU](https://www.sjsu.edu/people/annette.nellen/163h_OBBB_Changes.pdf)). Investment interest is capped at net investment income, with the excess carried forward ([26 USC 163(d)](https://www.law.cornell.edu/uscode/text/26/163)). Student-loan interest is capped at **$2,500**, with a 2026 phase-out of $85,000–$100,000 single and $175,000–$205,000 joint ([IRS Topic 456](https://www.irs.gov/taxtopics/tc456); [Rev. Proc. 2025-32](https://www.irs.gov/pub/irs-drop/rp-25-32.pdf)).

The rule the app most needs is tracing. Interest is classified "solely by reference to the use of such proceeds" ([Treas. Reg. §1.163-8T](https://www.law.cornell.edu/cfr/text/26/1.163-8T)). A HELOC that pays off credit cards therefore produces non-deductible personal interest. So does a pass-through that borrows and distributes cash to fund personal spending ([CLA on Notice 89-35](https://www.claconnect.com/en/resources/blogs/debtfinanced-distributions-and-interest-tracing-rules)). Business interest goes on Schedule C. The §163(j) limit exempts anyone under **$32m** of average receipts in 2026 ([IRS §163(j) update](https://www.irs.gov/node/153731)).

**Germany blocks the "lever up to invest" argument by statute.** Capital-income expenses are replaced by the flat €1,000 Sparer-Pauschbetrag, and actual Werbungskosten such as loan interest are expressly excluded ([§20(9) EStG](https://www.gesetze-im-internet.de/estg/__20.html)). §32d(2) lifts the block in two cases: for holdings of at least 25%, or 1% with significant entrepreneurial influence, on application; and for interest paid to a 10%-plus shareholder, which is then taxed at the personal tariff ([§32d EStG](https://www.gesetze-im-internet.de/estg/__32d.html)). Business interest faces three brakes:

- **Überentnahmen.** When drawings exceed profit plus contributions, 6% of the excess is non-deductible, capped at actual interest minus €2,050 ([§4(4a) EStG](https://www.gesetze-im-internet.de/estg/__4.html)).
- **Gewerbesteuer add-back.** A quarter of interest above **€200,000** is added back for trade tax ([§8 GewStG](https://www.gesetze-im-internet.de/gewstg/__8.html)).
- **Zinsschranke.** It applies only to net interest of €3m or more, which is a Freigrenze, not an allowance ([§4h EStG](https://www.gesetze-im-internet.de/estg/__4h.html)).

Owner-occupied and consumer interest is private expenditure, and rental interest is Werbungskosten. Both rules come from §9 and §12 EStG, which were not re-read in this research.

**Nigeria's 2026 Act keeps an unusual home-loan deduction.** Under NTA 2025 s30(2)(a)(iv), "interest on loans for developing an owner-occupied residential house" is deductible ([NTA 2025 gazette](https://africacheck.org/sites/default/files/media/documents/2025-07/NIGERIA-TAX-ACT-2025.pdf)). Tenants instead get rent relief of 20% of rent, capped at ₦500,000, and owner-occupiers cannot claim it ([KPMG](https://assets.kpmg.com/content/dam/kpmg/ng/pdf/2025/06/The%20Nigeria%20Tax%20Act%20(NTA),%202025.pdf)). Whether "developing" covers buying a finished house with a mortgage is unresolved, so the app should flag it rather than assert it. Business interest is deductible under s20, subject to the Third Schedule.

The universal-layer countries follow the same logic. The 2025–2026 changes below would make stale training data give wrong answers:

| Country | Owner-occupied home interest (verified) | What changed recently | Source |
| --- | --- | --- | --- |
| Ireland | Mortgage Interest Tax Credit only: 2026 at half value, max **€625**, for balances of €80k–€500k on 31 Dec 2022 | No extension beyond 2026 announced | [Revenue](https://www.revenue.ie/en/personal-tax-credits-reliefs-and-exemptions/land-and-property/mortgage/index.aspx) |
| Netherlands | Deductible, but only at a capped rate of **37.56%** in 2026 | Bracket threshold €78,426 | [Belastingdienst](https://www.belastingdienst.nl/wps/wcm/connect/nl/koopwoning/content/tariefsaanpassing-eigen-woning) |
| Italy | **19%** credit on up to €4,000 of interest | Art. 16-ter cap above €75k income; sources conflict on whether mortgage interest is excluded | [PMI.it](https://www.pmi.it/impresa/contabilita-e-fisco/414804/detrazione-mutuo-nel-730-spese-ammesse-e-compilazione-modello.html); [FiscoeTasse](https://www.fiscoetasse.com/new-rassegna-stampa/986-detrazioni-irpef-cosa-cambia-dal-2025.html) |
| Japan | Housing-loan credit, not a deduction | Extended to homes occupied by **31 Dec 2030**; income cap ¥20m | [MLIT](https://www.mlit.go.jp/jutakukentiku/house/jutakukentiku_house_tk2_000017.html) |
| India | Up to **₹2 lakh** for self-occupied property, now under s22 of the Income-tax Act 2025 | New Act in force from 1 April 2026; education-loan interest moves to s129 | [Income Tax Dept](https://www.incometaxindia.gov.in/documents/d/guest/english-salient-features-of-new-income-tax-act-pdf); [AUBSP](https://www.aubsp.com/income-tax-act-2025-section-22/) |
| Kenya | Up to **KES 360,000** a year | Cap raised Dec 2024; construction loans covered from Finance Act 2025 | [PwC Kenya](https://taxsummaries.pwc.com/Kenya/Individual/Deductions) |
| UAE | No personal income tax | Companies: 30% of EBITDA, with a safe harbour for net interest up to AED 12m | [PwC UAE](https://taxsummaries.pwc.com/United-Arab-Emirates/Corporate/Deductions) |

For Canada, Australia, France, Spain, South Africa, Singapore and Brazil, the notes record the expected rule (no home relief, with interest relief for business, rental or investment borrowing), but no primary source was opened. The same applies to the corporate EBITDA caps in those countries. Treat all of these as unverified until checked.

## Owner-company loans defer tax at best, and every regime prices the escape route

### UK: a refundable 35.75% deposit and a 3.75% benefit charge

The UK has five overlapping rules for a director who borrows from their own company:

- **s455 charge.** A director's loan still outstanding 9 months and 1 day after the accounting period end triggers s455 tax at **35.75%** on loans made from 6 April 2026, and 33.75% on loans made from April 2022 to April 2026 ([HMRC CT online issues](https://www.gov.uk/guidance/changes-and-issues-affecting-the-corporation-tax-online-service); [CTM61505](https://www.gov.uk/hmrc-internal-manuals/company-taxation-manual/ctm61505)). It is refunded 9 months and 1 day after the end of the period in which the loan is repaid ([CTM61610](https://www.gov.uk/hmrc-internal-manuals/company-taxation-manual/ctm61610)).
- **30-day and arrangements rules.** Repayments of £5,000 or more are matched against new loans made within 30 days. Repayments on loans of £15,000 or more are also disregarded if arrangements to redraw existed ([CTM61640](https://www.gov.uk/hmrc-internal-manuals/company-taxation-manual/ctm61640)).
- **Return-payment TAAR.** Since 30 October 2024, a targeted anti-avoidance rule denies relief where the "repayment" flows back to the participator.
- **Beneficial loan charge.** Above **£10,000**, the loan is a taxable benefit at the official rate of **3.75%** in both 2025/26 and 2026/27, with Class 1A NIC on top ([HMRC official rates](https://www.gov.uk/government/publications/rates-and-allowances-beneficial-loan-arrangements-hmrc-official-rates)).
- **Write-off.** A written-off loan is taxed as a distribution ([ITTOIA s415](https://www.legislation.gov.uk/ukpga/2005/5/section/415)).

Two traps matter for implementation. HMRC's own CT online service will not apply 35.75% until 6 April 2027. GOV.UK's consumer page still shows 33.75% ([stale page](https://www.gov.uk/directors-loans/you-owe-your-company-money)). The rate must come from the rule pack, not from a fetched help page.

Behind these rules sits the disguised-remuneration regime. ITEPA Part 7A taxes loans routed through trusts, umbrella companies or offshore entities as employment income ([ITEPA Part 7A](https://www.legislation.gov.uk/ukpga/2003/1/part/7A)). The **Loan Charge Settlement Scheme**, first published July 2026, offers up to **£70,000** of total reduction and instalments over up to 5 years. It does not reduce late-payment interest ([GOV.UK settlement scheme](https://www.gov.uk/guidance/find-out-about-the-loan-charge-settlement-scheme)). The repo's never-suggest list already bans repeated borrowing to avoid dividend tax and repay-and-redraw cycles.

### The US, Germany and Nigeria use different legal tools for the same purpose

**US.** The US tests whether a payment is a bona fide loan. If it is not, it becomes a constructive dividend: double tax with no corporate deduction ([The Tax Adviser](https://www.thetaxadviser.com/issues/2017/may/identifying-constructive-dividends-shareholders/)). For S-corporation owners who work in the business it becomes wages. The IRS cites *Greenlee*, where unsecured, interest-free demand "loans" repaid only by paper offset were wages. It also cites *Glass Blocks* and *Watson*, where a $24,000 salary alongside large distributions was recast ([IRS S-corp guidance](https://www.irs.gov/node/7676)). Below-market loans impute interest under §7872, with a **$10,000** de minimis for corporation-shareholder loans unless tax avoidance is a principal purpose ([26 USC 7872](https://www.law.cornell.edu/uscode/text/26/7872)). The December 2026 short-term AFR is **4.60%** annual ([Rev. Rul. 2026-24](https://www.irs.gov/pub/irs-drop/rr-26-24.pdf)).

**Germany.** A GmbH loan to its shareholder without a prior written contract, market interest, a repayment schedule and a real intention to repay becomes a vGA. A vGA does not reduce company income ([§8 KStG](https://www.gesetze-im-internet.de/kstg_1977/__8.html)). The arm's-length counter-proof is a fixed rate that an unrelated lender would have offered, judged when the loan is granted ([IWW on BFH I R 12/04](https://www.iww.de/asr/archiv/gmbh-zinsen-fuer-fremduebliches-gesellschafter-darlehen-keine-vga-f20775)).

**Nigeria.** Nigeria has no explicit deemed-dividend rule for loans to directors. The new Act does give the revenue service tools to recharacterise them:

- s21(i) denies deductions for connected-party payments that breach the transfer-pricing regulations;
- s191 targets artificial transactions;
- s192 requires related-party transactions to be at arm's length;
- s10(1) lets the service treat undistributed profits of a company controlled by five or fewer individuals as distributed ([NTA 2025](https://africacheck.org/sites/default/files/media/documents/2025-07/NIGERIA-TAX-ACT-2025.pdf)).

The universal layer needs a dated rate table, because most of these regimes key off a benchmark that moves every quarter or year:

| Country | Mechanism on a loan from the company to the owner | Current benchmark | Source |
| --- | --- | --- | --- |
| Canada | s80.4 imputed interest benefit | **3%** (Q4 2026) | [CRA](https://www.canada.ca/en/revenue-agency/services/tax/prescribed-interest-rates/2026-q4.html) |
| Australia | Div 7A unfranked deemed dividend unless repaid or put on a complying loan (7 years unsecured, 25 years secured) by the lodgment day | **8.37%** (2025-26), **8.77%** (2026-27) | [ATO](https://www.ato.gov.au/tax-rates-and-codes/division-7a-benchmark-interest-rate); [ATO Div 7A loans](https://www.ato.gov.au/businesses-and-organisations/corporate-tax-measures-and-assurance/private-company-benefits-division-7a-dividends/in-detail/division-7a-loans) |
| Ireland | s438: 20% on the grossed-up loan, about 25% of the loan; refundable | BIK on employee loans 4% (home), 13.5% (other) | [Revenue s438 note](https://www.charteredaccountants.ie/taxsource/1997/en/act/pub/0039/nfg/sec0438-nfg.html); [Revenue BIK](https://www.revenue.ie/en/employing-people/benefit-in-kind-for-employers/other-benefits/preferential-loans.aspx) |
| Netherlands | Debts to own BVs above **€500,000** on 31 Dec taxed in box 2 (24.5% / 31%) | Threshold, not a rate | [SRA](https://www.sra.nl/nieuws/259001/advieswijzers/advieswijzer-dga-taks-lenen-bij-vennootschap-wet-excessief-lenen-2026) |
| France | Interest on shareholder current accounts deductible only up to the TMP rate, and only if capital is fully paid up | **4.45%** for year-ends 30 Nov–30 Dec 2026 | [LégiFiscal](https://www.legifiscal.fr/actualites-fiscales/4750-comptes-courants-associes-taux-maximum-deduction-interets-clotures-4e-trimestre-2026.html) |
| Spain | Related-party loans valued at market | Legal rate **3.25%** (2026) | [OCU](https://www.ocu.org/dinero/renta-impuestos/noticias/interes-legal-demora) |
| Italy | Presumed interest at the legal rate (unverified) | **1.6%** from 1 Jan 2026 | [Fiscal Focus](https://www.fiscal-focus.it/quotidiano/il-quotidiano/articoli-fisco/interessi-legali-2026-il-tasso-scende-all-1-6-dal-ravvedimento-operoso-alle-successioni-cosa-cambia,3,180025) |
| Japan | Shortfall below the benchmark taxed as salary; ¥5,000 de minimis | **1.3%** for loans made in 2026, 0.9% for 2025 | [NTA No. 2606](https://www.nta.go.jp/taxes/shiraberu/taxanswer/gensen/2606.htm) |
| India | Deemed dividend for holders of 10% or more, up to accumulated profits | Slab rates | [TaxClue](https://taxclue.in/blog/deemed-dividend-section-2-22e-ita-2025) |
| South Africa | Official rate drives the s64E(4) deemed dividend, s7C and the fringe benefit | **8.25%** from 1 Oct 2026 | [SARS](https://www.sars.gov.za/legal-pub-irt-03-interest-rates-table-3) |
| Kenya | Fringe benefit tax / low-interest benefit | **8%** (Jul–Sep 2026); Q4 conflict, 8% or 9% | [RegFollower](https://regfollower.com/kenya-kra-sets-8-interest-rate-for-fringe-benefits-non-resident-loans-through-year-end/) |
| Singapore | Director loans taxed as employment income; loans made purely as a shareholder are exempt | 3-month SORA + 1.5 points | [IRAS](https://www.iras.gov.sg/media/docs/default-source/e-tax/etaxguide_iit_benefits_to_company_directors_from_interestfreeloan_2026-01-30.pdf) |
| Brazil | New dividend withholding of **10%** above R$50,000 a month from Jan 2026; interest on equity (JCP) withholding 17.5%; IOF on company loans | About 3.37% a year plus 0.38% IOF | [Mayer Brown](https://www.mayerbrown.com/pt/insights/publications/2025/12/enactment-of-law-no-15270-2025-which-establishes-dividend-taxation-expands-the-exemption-threshold-and-introduces-a-minimum-tax-on-high-incomes); [Demarest](https://www.demarest.com.br/wp-content/uploads/2026/01/Client-Alert-LEI-COMPLEMENTAR-No-224-2025-vf2.pdf); [Antecipa Fácil](https://antecipafacil.com.br/iof-em-operacoes-de-credito-para-empresas) |
| UAE | Interest on related-party loans used to fund dividends or capital returns is non-deductible | Exception where the lender is taxed at 9% or more | [PwC UAE](https://taxsummaries.pwc.com/United-Arab-Emirates/Corporate/Deductions) |

Brazil deserves an eval case. Its first dividend tax in decades creates a fresh incentive to route cash through loans. Treat that as a recharacterisation risk, not a planning opportunity.

### The neutral arithmetic: borrowing wins only when tomorrow's rate is lower

A loan is not income in any of these systems, but it must be repaid from income that is taxed later. So "borrow instead of drawing taxed income" has three possible benefits:

- **A falling marginal rate.** This is the only real saving, and only if the fall is genuinely expected: a sabbatical, retirement, or crossing back below the UK £100,000 taper band, where the effective rate is 60% between £100,000 and £125,140 ([GOV.UK](https://www.gov.uk/income-tax-rates/income-over-100000)). The High Income Child Benefit Charge is a similar cliff between £60,000 and £80,000 ([GOV.UK HICBC](https://www.gov.uk/child-benefit-tax-charge)).
- **Avoiding a penalty tax on breaking a wrapper.** Examples are US 401(k) early-withdrawal tax and selling appreciated assets.
- **Pure liquidity**, which is not a tax effect at all.

The test the app can show is: borrowing wins if the after-tax cost of the interest, grossed up at the future rate, is less than the tax difference between drawing now and drawing later.

The UK worked case uses 2026/27 dividend rates of 10.75%, 35.75% and 39.35% ([Budget 2025 OOTLAR](https://www.gov.uk/government/publications/budget-2025-overview-of-tax-legislation-and-rates-ootlar/budget-2025-overview-of-tax-legislation-and-rates-ootlar)). It shows how large the effect can be, and how strongly it depends on the assumption that the rate will fall:

| £20,000 net need, 2026/27 rates | Gross dividend | Tax |
| --- | --- | --- |
| Draw now at the higher dividend rate (35.75%) | £31,128 | £11,128 |
| Borrow at an illustrative 8% for a year, then draw next year at the basic rate (10.75%) | £22,409 + £1,793 to fund the interest | £2,409 + £193 |
| Difference if the band room really exists next year | | **about £6,900 saved** |
| Difference if the rate does not fall | | **about £1,600 lost** (pure interest) |

A company loan used for the same purpose adds the benefit-in-kind cost (£750 of benefit on £20,000, about £300 of tax at 40% plus £112.50 Class 1A). It adds £7,150 of refundable s455 if the loan is not cleared 9 months after the year end. Done once, as timing, it is legitimate. Repeated, or repaid and redrawn within 30 days, it is a never-suggest pattern.

The US version is starker. A 22%-bracket 30-year-old who withdraws $10,000 from a 401(k) loses about $3,200 to income tax and the 10% additional tax. A plan loan of up to the lesser of 50% of the vested balance and $50,000 avoids that if it is repaid within 5 years. It becomes a taxable deemed distribution on default or job loss unless rolled over by the return due date, and IRAs cannot lend at all ([IRS plan loans](https://irs.gov/retirement-plans/plan-participant-employee/retirement-topics-loans)).

"Buy, borrow, die" lending against appreciated securities avoids realising gains and relies on the step-up in basis at death. J.P. Morgan's own example shows a large terminal-wealth gap ([J.P. Morgan](https://www.jpmorgan.com/insights/investing/investment-strategy/how-the-buy-borrow-die-strategy-works)). FINRA warns that lenders can issue maintenance calls "without giving you any notice", forcing taxable sales, and that rates "can change every day" ([FINRA](https://www.finra.org/investors/insights/securities-backed-lines-credit)). The app should describe these mechanics and their risks but never compute a personal "buy, borrow, die" saving without a professional-review flag.

In Nigeria, with the policy rate held at **23%** and October 2026 inflation at 14.06% ([Techeconomy on MPC 308](https://techeconomy.ng/why-cbn-retains-mpr-at-23-percent)), consumer and digital loan rates make the borrowing side of the comparison almost always lose. The app should never assume otherwise without the user's actual APR.

To present this neutrally, the app should do five things. Show both columns with the rates used and their dates. State the assumption that drives the result in words ("this only helps if your income really drops next year"). Show the loss case next to the saving case. Attach the anti-avoidance conditions that apply. End with a signpost to an accountant or Steuerberater, never with a recommendation. In Germany and for a GmbH, the repo already makes the salary-versus-dividend comparison signpost-only under §5 StBerG, and the loan variant should follow suit.

### Lending to your own company is the legitimate mirror image, with conditions

The reverse direction is a recognised extraction route in the UK. The company deducts commercial-rate interest and withholds **20%** income tax, reported quarterly on a CT61 ([ITA s874](https://www.legislation.gov.uk/ukpga/2007/3/section/874); [CT61](https://www.gov.uk/government/publications/corporation-tax-return-of-income-tax-on-company-payments-ct61)). The director receives savings income that can fall in the £5,000 starting-rate band and the Personal Savings Allowance. Interest above a reasonable commercial return can be treated as a distribution ([CTA 2010 s1000](https://www.legislation.gov.uk/ukpga/2010/4/section/1000)). No official guidance on what counts as "commercial" was found.

Germany closes the equivalent route. A shareholder holding 10% or more who lends to their own GmbH is taxed on the interest at the personal tariff (up to 45% plus Soli), not the 25% flat rate ([§32d EStG](https://www.gesetze-im-internet.de/estg/__32d.html)). That removes most of the advantage over a dividend.

Nigeria caps interest on connected-party debt, now including domestic debt, at 30% of EBITDA. PwC says this in the same summary that states "there is currently no thin capitalisation regulation in Nigeria", without reconciling the two ([PwC Nigeria](https://taxsummaries.pwc.com/Nigeria/Corporate/Deductions); [Arise News](https://www.arise.tv/new-tax-act-tightens-rules-on-intercompany-loans-raises-compliance-pressure-on-firms/)). A small company with little EBITDA could lose most of the deduction.

### Student loans turn the overpayment logic upside down

**UK.** Repayments depend on income, not the balance: 9% above the threshold (6% for Postgraduate). The 2026/27 thresholds are £26,900 for Plan 1, £29,385 for Plan 2 and £25,000 for Plan 5 ([GOV.UK thresholds](https://www.gov.uk/repaying-your-student-loan/when-you-start-repaying)). Balances are written off after 25, 30 or **40** years by plan ([GOV.UK write-off](https://www.gov.uk/repaying-your-student-loan/when-your-student-loan-gets-written-off-or-cancelled)). Take a Plan 5 borrower earning £30,000 with a £45,000 balance at 4.1%. They repay about £450 a year while about £1,845 of interest accrues, so voluntary overpayment mostly reduces the amount written off. The app should project the balance to the write-off date before showing any "pay this off" framing.

**US.** From 1 July 2026, new borrowers are limited to the Repayment Assistance Plan (1–10% of AGI, forgiveness after 30 years) or a Tiered Standard plan. PAYE and ICR close in July 2028 ([NCLC](https://library.nclc.org/article/major-july-changes-federal-student-loan-repayment)). Forgiveness under income-driven plans after 2025 is generally taxable again, while PSLF and death or disability discharges are not ([Taxpayer Advocate](https://www.taxpayeradvocate.irs.gov/news/tax-tips/what-to-know-about-student-loan-forgiveness-and-your-taxes/2026/03/); [26 USC 108](https://www.law.cornell.edu/uscode/text/26/108)). Any user heading toward forgiveness needs a modelled "tax bomb". Settled consumer debt is also income, excluded only to the extent of insolvency ([26 USC 108](https://www.law.cornell.edu/uscode/text/26/108)).

**Germany.** The BAföG loan share is interest-free. Repayment is capped at **€10,010** and is cleared after 77 monthly payments even if less was repaid ([DSW FAQ](https://www.studierendenwerke.de/fileadmin/user_upload/FAQ_BAfoeG_01-2026.pdf)). It belongs at the bottom of any overpayment order.

## Regulators judge affordability by what is left over, not by a fixed ratio

All four core regimes now define affordability as being able to repay without hardship. No regime uses a hard debt-to-income cap.

**UK.** CONC 5.2A requires lenders to check that the borrower can repay over the life of the agreement:

- without borrowing to do so;
- without missing other contractual or statutory payments;
- without a significant adverse effect on their finances ([FCA CONC 5.2A](https://www.handbook.fca.org.uk/handbook/CONC/5/2A.html)).

Card customers in persistent debt, meaning they paid more in interest and charges than principal over 18 months, must be contacted at 18 and 27 months and offered a faster repayment route at 36 months ([CONC 6.7](https://www.handbook.fca.org.uk/handbook/CONC/6/7.html)). Buy-now-pay-later has been regulated since **15 July 2026**, but agreements made before that date are exempt ([FCA BNPL](https://www.fca.org.uk/firms/regulating-buy-now-pay-later)). The app should therefore record each BNPL agreement's start date.

**US.** The General QM rule **dropped the 43% DTI cap** in favour of price-based APR-over-APOR thresholds. In 2026 a first-lien loan of $137,958 or more loses QM status at 2.25 points over APOR ([CFPB](https://www.consumerfinance.gov/rules-policy/final-rules/qualified-mortgage-definition-under-truth-lending-act-regulation-z-general-qm-loan-definition/); [Federal Register 2025-22773](https://www.govinfo.gov/content/pkg/FR-2025-12-15/html/2025-22773.htm)). Card issuers must test ability to pay using at least one of three measures: debt-to-income, debt-to-assets, or residual income after debt payments ([12 CFR 1026.51](https://www.law.cornell.edu/cfr/text/12/1026.51)). Those three are the regulator-recognised measures the app should show. Any DTI line should be labelled a benchmark, not a legal limit.

**EU and Germany.** CCD2 applies from **20 November 2026**. Germany's transposition, in force that day, makes four changes ([BR-Drs. 209/26](https://dserver.bundestag.de/brd/2026/0209-26.pdf); [IWW](https://www.iww.de/fmp/forderungsrecht/verbraucherkredit-neue-verbraucherkreditrichtline-innationales-recht-umgesetzt-f174594)):

- the lender must find repayment "wahrscheinlich" (likely);
- a loan whose effective rate is more than double the market rate, or more than 12 points above it, is void as usurious;
- a lender cancelling an overdraft must offer **12 equal monthly instalments** before enforcing;
- lenders must offer forbearance to borrowers in difficulty and refer the over-indebted to debt advice.

Its new credit-advertising rule requires the warning "Achtung! Kreditaufnahme kostet Geld" and bans presenting credit as a substitute for savings. The Money Guide should adopt that as a design rule even though the law targets advertisers.

**Elsewhere.** Australia brought BNPL under responsible-lending licensing from 10 June 2025 ([ASIC](https://www.asic.gov.au/regulatory-resources/credit/buy-now-pay-later-credit-contracts-credit-licensing)). Kenya's new rules for non-deposit-taking lenders cap recovery on defaulted loans at the outstanding principal plus limited interest and costs ([Bowmans](https://bowmanslaw.com/insights/kenya-non-deposit-taking-credit-provider-regulations-are-here-what-lenders-need-to-know/)). Nigeria's FCCPC digital-lending (DEON) rules require registration and price disclosure but set no interest cap ([Chambers](https://chambers.com/articles/digital-lending-regulations-2025-fccpc-oversight-by-aderonke-alex-adedipe)). Debt-service caps in Japan, Singapore, France and the UAE are widely cited but were not verified here.

### Statutory debt help is generous in the UK and Germany, and thin in Nigeria

| Jurisdiction | Main statutory routes (verified) | Key thresholds | Source |
| --- | --- | --- | --- |
| England and Wales | Debt Relief Order, Breathing Space, IVA, bankruptcy | DRO: debts under **£50,000**, assets under £2,000, vehicle under £4,000, **no fee** since April 2024, 12 months. Breathing Space: 60 days, entered only through an FCA-authorised adviser or a local authority. Bankruptcy fee £680 (not re-read) | [GOV.UK DRO](https://www.gov.uk/government/publications/getting-a-debt-relief-order); [SI 2020/1311](https://www.legislation.gov.uk/uksi/2020/1311/contents); [GOV.UK bankruptcy](https://www.gov.uk/apply-for-bankruptcy) |
| Scotland | MAP bankruptcy, full sequestration, Protected Trust Deed, Debt Arrangement Scheme | MAP up to £25,000; 6-month moratorium; mental-health moratorium **not yet commenced** | [AiB](https://aib.gov.uk/publications/scottish-statutory-debt-solutions-statistics-annual-edition/statutory-debt-solutions-legislation); [AiB 2024 Act](https://aib.gov.uk/policy-and-legislation/the-bankruptcy-and-diligence-scotland-bill) |
| US | Chapter 7 with means test; non-profit credit counselling | Counselling within 180 days before filing; fees total $338; FTC rule bans debt-relief firms from charging fees before results | [US Courts](https://www.uscourts.gov/court-programs/bankruptcy/bankruptcy-basics/chapter-7-bankruptcy-basics); [FTC TSR](https://ftc.gov/business-guidance/resources/debt-relief-services-telemarketing-sales-rule-guide-business) |
| Germany | Verbraucherinsolvenz with Restschuldbefreiung (discharge) | Discharge after **3 years**; certified out-of-court attempt required first; garnishment floor **€1,587.40/month** from 1 July 2026; protected-account (P-Konto) allowance €1,590 | [Verbraucherzentrale](https://www.verbraucherzentrale.de/wissen/geld-versicherungen/kredit-schulden-insolvenz/verbraucherinsolvenz-in-sechs-jahren-schuldenfrei-11417); [Pfändungsfreigrenzen 2026](https://www.gesetze-im-internet.de/pf_ndfreigrbek_2026/----.html); [VZ Hamburg](https://www.vzhh.de/themen/schulden/das-sind-die-aktuellen-pfaendungsfreigrenzen) |
| Nigeria | Bankruptcy Act 2004 only; no modern consumer scheme | Thresholds from a low-reliability source; unverified | [CFI.co](https://blog.cfi.co/banking/2026/06/declaring-bankruptcy-in-nigeria-process-consequences/) |

The UK priority-debt hierarchy decides what a user in arrears should hear first. Rent or mortgage arrears, council tax, energy, fines, child maintenance, HMRC debts and essential hire purchase come before cards and loans, because non-payment risks eviction, disconnection or enforcement ([MoneyHelper](https://www.moneyhelper.org.uk/en/money-troubles/dealing-with-debt/prioritising-your-debts)). Explaining that hierarchy in general terms is information. Ranking the user's own accounts with it is a different matter, which the next section covers. Insolvency routes for the other 14 countries are recorded in the notes from background knowledge only.

## Showing every option is guidance; picking one is debt counselling

**UK.** The boundary is sharpest here. Debt counselling is "giving advice to a borrower about the liquidation of a debt due under a credit agreement" and needs FCA permission ([RAO art 39E](https://www.legislation.gov.uk/uksi/2001/544/article/39E)). Negotiating with lenders on the borrower's behalf is debt adjusting ([art 39D](https://www.legislation.gov.uk/uksi/2001/544/article/39D)). The detailed guidance is in PERG 17, not PERG 2.7 as the brief assumed ([PERG 17.4](https://handbook.fca.org.uk/handbook/PERG/17/4.html)).

ICAEW's reading of PERG 17 sets out where the line falls. Advice must relate to "a particular debt and debtor". A balanced explanation that "does not steer the debtor to any particular course of action" is not regulated. Advising someone to prioritise one bill "over his other outstanding debts", or recommending or steering away from a debt management plan, is likely regulated. A referral to a provider offering "a full range of debt solutions" is not ([ICAEW guidance](https://icaew.com/-/media/corporate/files/technical/practice-resources/practice-finance-and-management/guidance-on-consumer-credit-debt-counselling.ashx)). The FCA's new targeted-support regime covers pensions and investments only, so it gives no cover for "people like you usually pay card X first". The PERG 17 text itself could not be fetched (the FCA site needs JavaScript), so the exact wording should be re-read before launch.

**US.** The boundary sits elsewhere. Debt-repayment maths is not advice about securities. Naming funds to sell or recommending margin borrowing approaches the Advisers Act unless the publisher exclusion from *Lowe v. SEC* applies ([Greenberg Traurig](https://www.gtlaw.com/en/insights/2024/8/no-need-for-seeking-alpha-to-seek-registration)). The SEC expects robo-advisers to disclose their algorithms' assumptions and limits ([SEC IM 2017-02](https://SEC.gov/investment/im-guidance-2017-02.pdf)). An app that implies it can "settle" or "reduce" debts, or refers users to settlement firms for a fee, moves into the FTC's debt-relief rule and state debt-adjuster licensing ([FTC TSR](https://ftc.gov/business-guidance/resources/debt-relief-services-telemarketing-sales-rule-guide-business); [Venable](https://www.venable.com/insights/publications/2010/07/reflections-on-five-years-of-the-uniform-debtmanag)). Undebt.it shows the market norm: avalanche and snowball side by side, and "Choose the method that best fits your financial and motivational needs" ([Undebt.AI](https://undebt.it/undebt-ai.php)).

**Germany.** Individual tax help is reserved to authorised persons ([§5 StBerG](https://www.gesetze-im-internet.de/stberg/__5.html)). Individual legal advice on debts is reserved to recognised debt-advice centres and consumer advice centres ([§8 RDG](https://www.gesetze-im-internet.de/rdg/__8.html)). The BGH's Smartlaw ruling suggests schematic generators fall outside legal services ([LTO](https://www.lto.de/recht/juristen/b/bgh-izr11320-vertragsgenerator-smartlaw-legal-tech-keine-unzulaessige-rechtsdienstleistung-rdg-rechtsberatung)).

**Nigeria.** Returns may be filed only by the taxpayer or an accredited tax agent ([Mondaq on NTAA s33](https://www.mondaq.com/nigeria/tax-authorities/1741550/the-role-of-accredited-tax-agents-under-the-nigeria-tax-administration-act-2025)). Robo-advice on capital-market products needs SEC registration with ₦10m of capital ([SEC Nigeria](https://sec.gov.ng/about/resources/checklists/individual-registration-requirements-for-each-cmo/robo-adviser-registration-requirements)).

The product rule that satisfies all four regimes is:

1. Compute every strategy on the user's own numbers.
2. Show them side by side with costs and dates.
3. Let the user choose and record that choice.
4. Explain priority debts and statutory remedies in general terms.
5. When distress signals fire, signpost free, full-range advice: MoneyHelper's locator, StepChange, Citizens Advice, National Debtline, US non-profit counselling, German Schuldnerberatung and Verbraucherzentralen. Distress signals include priority arrears, a negative monthly surplus, persistent card debt and any mention of enforcement.

The app must never recommend or steer away from a DRO, IVA, bankruptcy or debt management plan, never contact creditors, and never call a loan a tax saving.

## The evidence favours concentration, automation and watching for relapse

### Avalanche saves money, while concentrating on one debt keeps people going

Avalanche (highest rate first) always minimises interest. The behavioural evidence explains why people deviate from it, and how to use that. Gal and McShane studied about 6,000 debt-settlement clients. Closing off whole accounts, regardless of their size, "predicted successful debt elimination" ([Kellogg](https://www.kellogg.northwestern.edu/news_articles/2012/snowball-approach.aspx)). Amar et al. found people pay off their smallest debts first even when larger debts cost more. Showing the interest each debt had accrued helped them cut total debt faster ([Duke Scholars](https://scholars.duke.edu/publication/861394)). Kettle et al. showed that concentrating repayments on one account, rather than spreading them, raises motivation and repayment, most strongly when the target is the smallest account ([Netspar](https://www.netspar.nl/en/knowledge-hub/repayment-concentration-and-consumer-motivation-to-get-out-debt/)). The brief attributes the HBR 2016 article to Amar et al.; it actually reports Kettle and Trudel's work.

The synthesis is that the app should default to avalanche ordering after any promotion ends, show what a snowball order would cost in extra interest, and show accrued interest per debt. Whichever order the user picks, it should focus each month's extra payment on a single target account.

### The minimum payment drags repayments down, and changing the default works better than more information

Stewart showed that displaying the minimum payment anchors repayments downward ([Warwick WRAP](https://wrap.warwick.ac.uk/id/eprint/2552)). The FCA tested this at scale ([FCA research note](https://www.fca.org.uk/publication/research/research-note-helping-credit-card-users-repay-their-debt-summary-experimental-research.pdf)):

- About **1 in 4** UK card payments are at or near the minimum.
- Removing the minimum option in a hypothetical experiment raised repayments by nearly 20%.
- In a real trial on more than 40,000 new cards, changing the direct-debit set-up meant about 7 in 100 fewer people were paying the minimum by month 7. Total repayments did not change, because people offset the change elsewhere.
- Statement disclosures to nearly 30,000 people had no effect.
- At the minimum, £1,000 takes 18 years 9 months to repay.

The FCA's November 2026 evaluation of the persistent-debt rules found that card accounts in persistent debt fell from 7% to 3%. It concluded that "letters alone are unlikely to help customers who cannot afford to repay more" ([Eversheds Sutherland on EP26/1](https://www.eversheds-sutherland.com/en/global/insights/fca-ep26-1-reviews-credit-card-persistent-debt-rules)).

For OpenBudget, the plan amount should be the number on screen, with the minimum shown only as a floor. A fixed scheduled payment should be the baseline. Where the problem is affordability rather than behaviour, the right response is signposting, not nudging.

### Consolidation relapses within a year, and 0% deals depend on the fine print

A Federal Reserve study of Prosper borrowers found card utilisation about 12 points lower in the quarter of a consolidation loan. The gap "begins to revert almost immediately" and was down to about 1.7 points after a year. Total debt was about **13% higher** after three years ([Federal Reserve FEDS 2019-022](https://www.federalreserve.gov/econres/feds/files/2019022pap.pdf)). Any consolidation in the app should start a four-quarter watch on card balances.

US deferred-interest promotions charge interest back to the purchase date, usually at around 25% APR, on the full promotional balance if any of it remains at the end of the period ([CFPB](https://www.consumerfinance.gov/about-us/newsroom/consumer-financial-protection-bureau-encourages-retail-credit-card-companies-consider-more-transparent-promotions)). These promotions must be modelled separately from true 0% deals.

Holding cash while carrying card debt is rational up to a point. More than 80% of bills by value cannot be put on a card ([Boston Fed](https://www.bostonfed.org/publications/research-department-working-paper/2022/credit-card-debt-puzzle-liquid-assets-to-pay-bills.aspx)). That supports protecting a liquid buffer of at least a month's bills before sending money to overpayments. Experian UK suggests keeping card utilisation below 25% ([Experian UK](https://www.experian.co.uk/consumer/guides/credit-utilisation-ratio.html)). The UK's Standard Financial Statement spending guidelines, the benchmark debt advisers use, sit behind a MaPS login ([MaPS SFS](https://standard-financial-statement.maps.org.uk/en/use-the-sfs/spending-guidelines)). Scotland's Common Financial Tool publishes its essential-spending and contingency notes ([AiB](https://www.aib.gov.uk/publications/notes-for-guidance-common-financial-tool/7-essential-expenditure)).

### No study exists on varying repayments month to month, so the design has to be cautious

No app or study was found that formally varies debt payments with each month's budget surplus or shortfall. Undebt.it handles variation as one-off "snowflakes" (extra payments) and "negative snowflakes" (expected costs funded from the plan), then re-projects the timeline ([Undebt.it](https://undebt.it/blog/undebt-it-payoff-plans/)). A defensible OpenBudget design combines that with the FCA defaults evidence. Each month:

1. Pay every contractual minimum.
2. Add a fixed base extra amount, which is the automated baseline.
3. Add a smoothed share of last month's underspend, and subtract a share of any overspend, never drawing the buffer below its target.
4. Send the extra to the single target debt, then show the new payoff date and the cost of the change in interest and months.

In a zero-based budget, this is just a debt category that takes a share of "to be budgeted". The surplus-sharing parameters have no empirical basis yet. Treat them as product hypotheses to A/B test, not as evidence-backed settings.

### Credit agreements follow statutory templates, which makes extraction tractable

UK regulated agreements must contain the items in Schedule 1 of the Consumer Credit (Agreements) Regulations 2010 ([legislation.gov.uk](https://legislation.gov.uk/uksi/2010/1014/schedule/1)). US closed-end loans carry the Reg Z "federal box" ([eCFR §1026.18](https://www.ecfr.gov/current/title-12/chapter-X/part-1026/subpart-C/section-1026.18)). Card applications carry the §1026.60 table ([CFPB](https://www.consumerfinance.gov/rules-policy/regulations/1026/2026-01-01/60/)). EU agreements from 20 November 2026 use the CCD2 standard information form, with the key facts on the first page ([EUR-Lex](https://eur-lex.europa.eu/EN/legal-content/summary/consumer-credit-agreements-2023.html)). These map onto one schema:

| Field | UK source (SI 2010/1014 Sch 1) | US source (Reg Z) |
| --- | --- | --- |
| `agreement_type`, `regulated`, `secured_on` | Para 1 heading ("Fixed Sum Loan", "Hire Purchase"…) | Implied by the disclosure form |
| `lender`, `broker` | Para 2 | Creditor identity |
| `amount_of_credit` / `amount_financed` | Paras 5–6 | "Amount financed" |
| `rates[]`, `rate_type`, `reference_rate` | Para 11 | Variable-rate features |
| `apr` | Para 13 | "Annual percentage rate" |
| `total_amount_payable` / `total_of_payments`, `finance_charge` | Para 12 | "Total of payments", "finance charge" |
| `n_payments`, `frequency`, `payment_amount`, `final_payment` | Paras 14–15 | Payment schedule; balloon payments |
| `fees[]`, `default_rate`, `late_fee` | Paras 18–19 | Late charge; Schumer-box fees and penalty APR |
| `early_settlement`, `voluntary_termination` | Paras 28–30 (s94, s99/s100) | Prepayment penalty or rebate |
| `promo {rate, end_date, deferred_interest}` | Para 11 conditions | §1026.60 "intro" labelling |

UK PCP car finance adds a guaranteed minimum future value, a mileage limit and excess-mileage charges ([What Car?](https://www.whatcar.com/advice/buying/personal-contract-purchase-pcp-explained-car-finance-guide/n19714)). The extractor should recompute APR and total payable from the schedule and flag mismatches. Note that SI 2010/1014 is due to be revoked under FSMA 2023, so the UK field list could change.

For UK car finance agreements dated **6 April 2007 to 1 November 2024**, the app can say the user may fall within the FCA's redress scheme. The scheme is estimated at £9.1bn across 12.1m agreements, with an average payment of £829 ([Slaughter and May on PS26/3](https://www.slaughterandmay.com/insights/new-insights/fca-publishes-motor-finance-redress-scheme-policy-statement/)). Payouts are stalled pending Upper Tribunal hearings on 16–26 February 2027 ([Law News](https://www.lawnews.co.uk/featured-2/motor-finance-redress-where-the-fca-scheme-stands-as-its-november-milestones-pass/)). The app should tell users not to budget for a payment and not to pay a claims firm.

## Adopt one MIT engine, and treat AGPL engines as test oracles only

### Skills: one pack worth porting, several worth mining

Anthropic ships no personal-finance or tax skills. Its finance plugins target institutions. They are Apache-2.0 and model two patterns worth copying ([financial-services-plugins](https://github.com/anthropics/financial-services-plugins)). The first is a CI check (`scripts/check.py`) that fails when a bundled skill drifts from its source. The second is a disclaimer stating that nothing is investment, legal, tax or accounting advice and that "every output is staged for human sign-off".

| Repo | Licence | What it is | Quality signal | Verdict |
| --- | --- | --- | --- | --- |
| [algermakiputin/personal-finance-skills](https://github.com/algermakiputin/personal-finance-skills) | MIT | 17 skills including a router, debt-payoff-planner, envelope budget-planner, safe-to-spend and emergency fund | Deterministic Python engine; refuses to assume a missing APR is 0; flags APR above 36%; returns `non_amortizing` instead of inventing a payoff date; safety and referral references ([SKILL.md](https://github.com/algermakiputin/personal-finance-skills/blob/main/skills/debt-payoff-planner/SKILL.md)) | **Adapt**: port the engine to Rust or Dart, add multi-currency |
| [openaccountant/skills](https://github.com/openaccountant/skills) | MIT | 44 skills, personal and business, US-centric | Broad topic coverage, prose-driven | Mine topic lists and intake questions |
| [SkillMedev/personal-finance-mastery](https://github.com/SkillMedev/personal-finance-mastery) | MIT | 8 skills, US tax optimisation | Prose only, no calculator | Mine only |
| [mitchasegura-ux/budget-friend](https://github.com/mitchasegura-ux/budget-friend) | MIT | One skill with 18 chapters built from CFPB, FTC and IRS material | Keeps a sources file; dated tax figures | Mine its sourcing pattern |
| [6missedcalls/personal-finance-skill](https://github.com/6missedcalls/personal-finance-skill) | MIT | 75 tools including Plaid and brokerage trading | Policy-check engine and approval gates; claims 612 tests | Learn the gate pattern; avoid the trading scope |

No UK, German or Nigerian personal-tax skill was found in any community pack. OpenBudget's own researched skills are already deeper than anything public. Star counts and last-update dates were unavailable because the GitHub API was blocked during this research.

### MCP servers: copy the tool vocabulary, connect to official accounting servers

The Actual Budget MCP server (MIT) exposes tools such as budget-vs-actual, category-trends, cash-flow, spending-by-payee and net-worth ([actual-mcp](https://github.com/s-stefanov/actual-mcp)). That vocabulary is close to what the Money Guide needs as server-computed tools. Lunch Money's server caps bulk writes at 1–500 transactions ([lunchmoney-mcp](https://github.com/akutishevsky/lunchmoney-mcp)). A YNAB server uses a content-fingerprint conflict check ([ynab-mcp-server](https://github.com/calebl/ynab-mcp-server)). Both are good models for proposal-gated writes.

Official vendor servers exist for Xero (MIT), QuickBooks Online (Apache-2.0) and Stripe (MIT), and fit the migration path ([Xero](https://github.com/XeroAPI/xero-mcp-server); [Intuit](https://github.com/intuit/quickbooks-online-mcp-server); [Stripe](https://github.com/stripe/agent-toolkit)). Firefly III is AGPL, so its code should not be copied ([Firefly III](https://github.com/firefly-iii/firefly-iii)). No dedicated debt-calculator MCP server, and no Plaid or Monarch server, was verified.

### Rules-as-code: public-domain US engines, AGPL engines as test oracles

IRS Direct File is CC0 ([LICENSE](https://github.com/IRS-Public/direct-file)). The IRS Fact Graph, a declarative knowledge graph of the Internal Revenue Code, is public domain in the US ([fact-graph](https://github.com/IRS-Public/fact-graph)). PSL Tax-Calculator is CC0 ([Tax-Calculator](https://github.com/PSLmodels/Tax-Calculator)). All three can be ported freely to seed and test the US rule pack.

PolicyEngine UK and US and OpenFisca are **AGPL-3.0** ([policyengine-uk](https://github.com/PolicyEngine/policyengine-uk); [openfisca-core](https://github.com/openfisca/openfisca-core)). Linking them into a network service would oblige OpenBudget to publish its source. Using them offline for differential testing, or calling them as a separate service, avoids that. Nothing permissive exists for Germany or Nigeria.

The case for computing in code is now quantitative. On Column Tax's TaxCalcBench, the best TY2024 models filed fully correct federal returns only **62.75%** of the time. On the harder TY2025 set with PDFs and state returns, the leader reached 89.80% with web search, and Claude Opus 5.5 reached 70.00%. Per-line accuracy was far higher, and misapplying tax tables is a known failure ([TaxCalcBench](https://github.com/column-tax/tax-calc-bench)). Its MIT harness could be adapted to regression-test the US pipeline. No personal-finance, budgeting or non-US tax benchmark exists, so OpenBudget will need its own.

### Generative UI: a closed component schema bounds both errors and regulatory risk

Three open standards compete:

- **MCP Apps** (Apache-2.0, spec dated 2026-01-26) renders interactive tool UIs inside Claude, ChatGPT and other clients ([ext-apps](https://github.com/modelcontextprotocol/ext-apps)). Rust support exists in the `pmcp` crate ([docs.rs](https://docs.rs/crate/pmcp/2.9.0/source/src/types/ui.rs)).
- **A2UI** (Google, Apache-2.0) "expresses UI using data, not code" through a schema that "enforces strict capability boundaries for the agent" ([A2UI](https://github.com/google/A2UI)).
- **The Vercel AI SDK** is Apache-2.0 ([vercel/ai](https://github.com/vercel/ai)).

For a LeptosKit app, A2UI's idea fits best. Each skill declares the typed components it may emit, such as `debt_payoff_comparison`, `envelope_allocation_table`, `tax_estimate_breakdown`, `loan_vs_draw_comparison` and `proposal_card`. Server tools return JSON validated against that closed schema, LeptosKit renders the components natively, and every write goes through the existing proposal flow. The same tools can later be exposed as MCP Apps.

The schema is also a compliance control. A `debt_payoff_comparison` component that requires at least two strategies and has no "recommended" field cannot steer the user, whatever the model writes around it. No open-source finance-specific generative-UI example was found, and it is unknown whether A2UI has a Rust renderer.

## Conclusion

The research changes the central question. Instead of asking when borrowing beats taxed income, OpenBudget should ask whether the user's marginal rate will genuinely fall before the loan is repaid. Every regime studied either denies relief on personal borrowing or prices company-to-owner loans at a published benchmark. That makes the "borrow versus draw" feature mostly a dated rate table plus one inequality, which is cheap to build and easy to test. The hard part is the rate data. In this research alone it surfaced a stale official UK page, an HMRC system lagging its own law, conflicting Nigerian thresholds, an unresolved Kenyan quarterly rate and India's wholesale renumbering. Each of these belongs in a dated lookup with an eval case that fails on stale knowledge.

The second implication is that compliance can largely be designed into the interface rather than added through disclaimers. UK debt counselling, US debt-relief rules and German legal-services reservations all turn on whether the product steers the user, and the payoff evidence turns on what the screen shows by default. A typed component schema decides both. It can require plan amounts instead of minimums and side-by-side strategies instead of a recommendation, and it can trigger signposting when distress signals appear. The open gaps that most need a primary-source pass before launch are:

- the PERG 17 wording;
- the CONC 5.2A and 6.7 text;
- the UK Standard Financial Statement figures;
- the Italian art. 16-ter conflict;
- the Nigerian Third Schedule;
- consumer-credit and insolvency rules for the 14 universal-layer countries.
