---
openbudget_server: feat
---

# Purchase plans for homes and cars, remembered preferences, and guide tools

`openbudget_core` gains `src/purchase/`: amortisation (repayment, interest-only, part-and-part, rate reversion, overpayments, balloons), LTV bands, England and Northern Ireland SDLT, equity under low, expected and high growth, readiness checks, rent against buy, car finance costing with depreciation and a preference-weighted value judgement, and a month-by-month what-if with cuts and income needed. The server adds the `purchase` endpoint (`planHome`, `planCar`, `housePriceTrend`, preference CRUD), a UK HPI reader, the `life_preference` table (one migration), the `rememberPreference` proposal kind, five Money guide tools, prompt rules for big purchases, and four GB home cards plus a universal car finance card. The UK perimeter now reserves mortgage advice and credit broking.
