---
id: gb-company-filing-handoff
country: GB
title: A CT600 handoff needs accounts and computations in iXBRL
topics: [company, ct600, ixbrl, filing]
entityKinds: [company]
taxYears: []
grade: primary
verifiedOn: 2026-12-11
recheckBy: 2027-06-30
perimeter: taxIllustration
needsEvidence: true
announced: false
keywords: [
  CT600,
  iXBRL,
  filing,
  accountant handoff,
  commercial software,
  HMRC online service closed,
  accounts,
  computations,
  supplementary pages,
  Companies House 2028,
]
skill: uk-company-tax/references/ct600-and-filing.md
sources:
  - title: GOV.UK, Company Tax Return obligations
    url: https://www.gov.uk/guidance/company-tax-return-obligations
    grade: primary
  - title: HMRC, Changes and issues affecting the Corporation Tax online service
    url: https://www.gov.uk/guidance/changes-and-issues-affecting-the-corporation-tax-online-service
    grade: primary
  - title: Companies House, Update to accounts filing from April 2028
    url: https://www.gov.uk/government/news/companies-house-update-to-accounts-filing-from-april-2028
    grade: primary
---

A Company Tax Return is the CT600, any supplementary pages, the company
accounts and the tax computations. The accounts and computations must be in
Inline eXtensible Business Reporting Language (iXBRL) and are separate
instance documents.

HMRC's free online Corporation Tax filing service closed on 31 March 2026,
so a return is filed through commercial software or an agent. A
prepare-only handoff therefore includes: the populated CT600 data set and
supplementary pages; accounts content ready for iXBRL tagging; a
computation ready for tagging; and a box checklist. OpenBudget prepares
figures and a checklist but is not a recognised submission channel. The
handoff should mark every assumed or missing figure as an open item for the
accountant, not present it as a final return figure.

From April 2028, the 23 October 2026 Companies House notice requires all UK
companies to file accounts in iXBRL through commercial software, and web
and paper accounts filing closes for accounts from that date. The same
notice paused a mandatory profit and loss filing for small companies and
micro-entities from April 2028, so a P&L filing choice is not treated as
mandatory.
