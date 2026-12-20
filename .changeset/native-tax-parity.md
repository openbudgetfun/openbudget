---
openbudget: user_feat
---

# Bring back tax preparation on the native server

The native server prepares tax figures for the United Kingdom, the United States, Germany and Nigeria again. The four jurisdictions use the same rules, rounding and wording as before. A budget can save its tax profile, list the tax categories for its country, and code envelopes and transaction lines with a category, a business-use share and sales tax. It also gets a report with the year's liability, opportunities and caveats, plus the filing and payment dates due within the next year.

The evidence summary groups the year's coded spending by category, with VAT or sales tax and share disposals in first-in, first-out order. Amounts in another currency are converted at the day's rate.

A signed download link, valid for ten minutes, returns the summary and its CSV files as a ZIP. The server builds the ZIP on request and never stores it. For a country with no rule pack, the server still lists the universal categories, but reports and profiles are refused with a message that no tax rules are available. Figures are guidance to review before filing, not tax advice.

The assistant's tax tools (`get_tax_report`, `get_tax_summary`, `get_tax_calendar`, `list_tax_categories`) now answer with the same figures as the tax screens. Tax coding from the assistant or from an applied Money guide proposal goes through the same checks as the app: the code must belong to the budget's tax pack, and an editor can no longer set an envelope's tax category through the envelope edit tool.
