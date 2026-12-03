---
openbudget_app: fix
---

# Sheet titles fill the space beside their close control

`calm::sheet_title` adds `min-w-0 flex-1` and uses the new `theme::SHEET_TITLE`, which is `text-2xl` below 360 points instead of a page title's `text-3xl`. LeptosKit's web styles give every element `flex-shrink: 0`, and a browser sizes a heading at its one-line width, so a long sheet title in a header row pushed past the sheet. Focusing the title then scrolled the sheet's content sideways. A plain `shrink` was not enough: native layout then measured "Add transaction" at exactly its one-line width and broke it onto two lines by rounding, which pushed Payee under the keypad's footer on a 320 by 568 phone. A zero basis avoids that. A calm unit test resolves the title's classes and asserts the basis, grow, shrink and minimum width. The register tests gain an empty-budget fixture (`entityId` `empty`) that opens "Add a spending account" and checks that the title stays beside its close control at 320, 390 and 430.
