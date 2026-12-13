# Monthly Spending Cuts ("Saved from spending") & Tandem MCP Email Check

OpenBudget helps you set a monthly spending-reduction target and measure how
much less you actually spent compared to your baseline — without ever
connecting your email account to OpenBudget.

## What "Saved from spending" means

- **Baseline snapshot:** When you set a monthly spending-cut target (for
  example, reduce monthly spending by £200/month), OpenBudget snapshots your
  baseline monthly spending across the chosen lookback window (default 90 days)
  in `spending_cut_target`.
- **Saved from spending:** `max(0, baseline_monthly_spend - recent_30_day_spend)`.
  This tracks real expenditure reduction (e.g. spending £40/month on Coffee
  instead of £85/month = £45/month saved from spending), distinct from moving
  cash into a savings account.
- **Already reduced:** Highlights envelopes and merchants where recent 30-day
  spending is already lower than the prior monthly average.

## What OpenBudget surfaces automatically

1. **Recurring charges & subscriptions:** Combines scheduled recurring entries
   with detected weekly (strict cadence so coffee runs aren't misclassified),
   biweekly, monthly, quarterly, and yearly merchants — flagging recent price
   increases.
2. **Possible duplicates & overlaps:**
   - `same_window_duplicate`: matching charges within 3 days and ≤2% amount difference.
   - `duplicate_recurring`: the same recurring merchant billed across multiple accounts.
   - `overlapping_category`: multiple subscriptions in the same overlap bucket
     (video streaming including `Disney+`, music, cloud storage, AI tools, gyms, news).
3. **Rising categories:** Envelopes where recent 30-day spending jumped ≥15% and
   ≥10 units above prior monthly average.
4. **Frequent habit spend:** Recurring small purchases (4+ visits, e.g. coffee
   shops) with an illustrative "trim 1 in 4 visits" monthly saving.
5. **Enjoy-aware flexible envelope trims:** Reads your `"Do you enjoy this?"`
   preferences (`Enjoy`, `Neutral`, `Cut first`) from `life_preference` so
   categories you love stay protected while `Cut first` envelopes rank first.
6. **Avoidable fines & fees:** Rolls up parking penalties, late fees, and
   overdraft charges with conservative ceilings.

## Privacy guarantee: tandem MCP + email workflow (no Gmail in OpenBudget)

OpenBudget **never** connects to Gmail, Outlook, or any email provider and
**never** reads your inbox.

Instead, when you connect an email-enabled AI app (**Claude**, **ChatGPT**, or
**Gemini**) to OpenBudget over MCP (`POST /mcp`):

1. Run the `cut_spending` prompt or call `review_spending_cuts`.
2. OpenBudget returns structured spending findings, normalized merchant keys,
   clean `emailSearchTerms`, and ready-to-run `suggestedEmailQueries`, plus an
   interactive MCP Apps view saved at `/views/<id>`.
3. Your AI app cross-checks those merchants, dates, and amounts against your
   own email on your side — finding renewal reminders, price-increase emails,
   duplicate accounts, and receipts — without OpenBudget ever touching your inbox.
4. To save or update your monthly target from chat, the AI app calls
   `propose_set_spending_cut_target` (Suggest changes level) or
   `set_spending_cut_target` (Full control level).

> Guidance note: OpenBudget surfaces factual arithmetic from your transaction
> history and assumptions. It is budgeting guidance, not regulated financial,
> investment, or tax advice.
