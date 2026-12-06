---
name: fines-and-fees
description: UK parking penalties (council PCNs, private parking charges, POPLA and IAS), speeding notices (NIP, Section 172, fixed penalties), late payment and overdraft fees, complaints to the Financial Ombudsman, and OpenBudget's notice deadlines, reminders and savings review. Load before changing `openbudget_core/lib/src/notices/`, `openbudget_server/lib/src/notices/`, the fines and fees knowledge cards, the `list_notices` or `review_fines_and_fees` tools, the Money guide's fines rules, or the reader's `penalty_notice` intake.
---

# Fines and fees

OpenBudget reads a fine, penalty or fee letter, works out its dates, reminds the person before each one, guides them through paying or challenging, and counts what fines and fees cost. It is guidance, not legal advice, and it never pays or submits anything. Design: [`docs/fines-and-deadlines.md`](../../../docs/fines-and-deadlines.md).

Research date: 6 December 2026. Every figure below was read on the linked page that day unless marked otherwise.

## Rules the code encodes

| Notice                                  | Rule                                                                                                                                                                                                                                                                       | Source                                                                                                                                                                                                                                  |
| --------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Council PCN, England and Wales          | 50% off within 14 days (21 days when sent by post from a camera); 28 days to pay or challenge; Notice to Owner then 28 days for representations; notice of rejection then 28 days to appeal; charge certificate adds 50% with 14 days to pay; then court (£8) and bailiffs | [GOV.UK challenging](https://www.gov.uk/parking-tickets/challenging-a-ticket), [GOV.UK unpaid](https://www.gov.uk/parking-tickets/unpaid-parking-tickets), [London Councils](https://www.londoncouncils.gov.uk/node/6173)               |
| Council PCN tribunals                   | London Tribunals in London; Traffic Penalty Tribunal elsewhere in England and Wales; free; a win cancels the PCN                                                                                                                                                           | [GOV.UK appeal](https://www.gov.uk/appeal-against-a-penalty-charge-notice)                                                                                                                                                              |
| Council PCN, Scotland                   | 50% off within 14 days; 28 days to pay; second reminder usually 50% more; tribunal is the First-tier Tribunal for Scotland                                                                                                                                                 | [mygov.scot](https://www.mygov.scot/parking-bus-lane-fine/penalty-charge-notice)                                                                                                                                                        |
| Private parking charge                  | Cap £100; 40% off within 14 days; debt recovery fees capped at £70 (interim); appeal to the operator (normally 28 days), then POPLA within 28 days (BPA members) or IAS free within 21 days (IPC members)                                                                   | [Government response, Oct 2026](https://www.gov.uk/government/consultations/private-parking-code-of-practice/outcome/private-parking-code-of-practice-government-response), [Citizens Advice](https://www.citizensadvice.org.uk/law-and-courts/parking-tickets/appealing-a-parking-ticket/) |
| Private Parking Code 2026 (announced)   | Laid 20 October 2026, in force 21 days after issue; 5-minute consideration and 10-minute grace periods; £20 charge for listed slips; cancellation for breakdowns and medical emergencies                                                                                   | [Explanatory memorandum](https://www.gov.uk/government/publications/private-parking-code-of-practice-2026-explanatory-memorandum/private-parking-code-of-practice-2026-explanatory-memorandum)                                          |
| Speeding                                | NIP and Section 172 notice within 14 days; return the Section 172 within 28 days; ignoring it is MS90, 6 points; fixed penalty £100 and 3 points (SP30 is 3 to 6); unpaid fixed penalty +50% after 28 days; court up to £1,000 (£2,500 motorway)                           | [GOV.UK speeding](https://www.gov.uk/speeding-penalties), [endorsement codes](https://www.gov.uk/penalty-points-endorsements/endorsement-codes-and-penalty-points)                                                                      |
| Overdrafts                              | Since 6 April 2020: one annual interest rate, no fixed fees, unarranged no dearer than arranged, refused payment fees must match cost                                                                                                                                       | [FCA](https://www.fca.org.uk/news/press-releases/fca-confirms-biggest-shake-up-overdraft-market)                                                                                                                                        |
| Credit card fees                        | Default fee up to £12 each time for over limit, late or failed payment; reclaim above that                                                                                                                                                                                 | [MoneyHelper](https://www.moneyhelper.org.uk/en/everyday-money/credit/reclaiming-unfair-credit-card-charges)                                                                                                                            |
| Complaints                              | Firm has 8 weeks (15 days for payment services, e-money, fraud); ombudsman within 6 months of the final response; free                                                                                                                                                     | [Financial Ombudsman Service](https://www.financial-ombudsman.org.uk/consumers/how-to-complain/complain-financial-business)                                                                                                             |

## Product rules

- Count days conservatively: "within N days" of the notice date ends N - 1 days after it. A date printed on the letter wins.
- Round amounts owed up and savings down. Never sum across currencies.
- Paying ends a challenge: list a challenge deadline before the pay deadline on the same day, and say so before pay steps.
- Do not judge whether a particular challenge will win. Signpost Citizens Advice for court claims, county court judgments, enforcement agents, summonses, not-guilty pleas and possible bans.
- Reminders only for notices the person tracked, and they can turn them off per notice. The email says why it was sent.
- Never pay, sign, submit or send anything for the person. No payment integration.
- Card wording follows `tax-planning-guardrails`: no "you should", "best" or "guaranteed".

## Unverified and changing

Re-check by **28 February 2027**:

- The Private Parking Code 2026 commencement date and the transition for operators (not stated on 6 December 2026). When it is in force, set `announced: false` on `gb-fines-private-parking-code-2026` and check the POPLA and IAS time limits against it.
- The £70 debt recovery fee cap is interim; the government plans another consultation.
- IAS 21-day and POPLA 28-day limits come from Citizens Advice, not the services' own pages.
- The 21-day postal reduction period comes from London Councils and Citizens Advice; GOV.UK only says "in some cases". Council letters print their own dates.
- Northern Ireland rules were not researched; the defaults are for Great Britain.
- Operator and council names in `feePatterns` are a starting list, not a register.
