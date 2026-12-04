---
openbudget_core: feat
---

# Compare borrowing with drawing taxed income

`openbudget_core` gains `compareBorrowVersusDraw`, which sets the tax on
drawing a net amount now against borrowing it and drawing the repayment
later, and always returns both cases: the marginal rate falls, and the rate
stays. Borrowing only defers tax, so the comparison never reports a saving
without the matching cost when the rate does not fall.
`ownerLoanBenchmarks` dates the official rates that decide whether a loan
from a company to its owner is taxed (UK s455 and official rate, US AFR,
Canada prescribed rate, Australia Division 7A, Ireland s438, Japan, South
Africa, France), each with its source and grade.
