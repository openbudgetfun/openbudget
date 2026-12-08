# Fines, fees and deadline reminders

OpenBudget helps people stop paying more than they have to for fines, penalties and fees. Many of these get cheaper when paid early, dearer when ignored, and can be challenged within a fixed time. Missing a date is the expensive part, so the feature is about dates.

## What it does

1. **Read the letter.** Jot reads a photo of a parking ticket, penalty charge notice, speeding notice, fixed penalty, court fine or fee letter, front and back, and tracks it at once when the date of the notice and the amount were read: the note then shows what is due by when, every price from today on, what follows if it stays unpaid (`services::notices::escalation`), and Stop tracking. Reading the same letter again, such as with its back page, updates the notice already tracked (same reference, or same issuer and date of notice). A letter missing its date or amount is not tracked, and the note says what is missing.
2. **Work out the dates.** `defaultNoticeSchedule` in `openbudget_core` turns the notice date, kind and amount into price stages (reduced, full, increased) and dated actions (pay the reduced amount, challenge, name the driver, pay). Dates printed on the letter win over the defaults. Defaults count conservatively ("within 14 days" ends 13 days after the notice date) and amounts owed round up, so a reminder is never late and a cost is never understated.
3. **Remind.** `NoticeReminderFutureCall` emails the owner 7, 3 and 1 days before each deadline and on the day, from 08:00 in the budget's time zone, with what is due, by when, and what missing the date costs. Reminders are on by default for a notice the person tracks and can be turned off per notice. No SMTP, no emails.
4. **Guide.** The Money guide calls `list_notices` and `search_knowledge` and gives numbered steps to pay or challenge, with each step's deadline, from the cards in `openbudget_server/knowledge/gb/fines/` and `gb/fees/`. It never pays, signs or submits anything, does not judge whether a challenge will win, and points to Citizens Advice for court claims, enforcement agents or a possible ban.
5. **Count.** `reviewFinesAndFees` reads the last months of outgoing payments for fines and fees by description and payee, per currency. It reports what they cost, what paying early or on time could have kept (a ceiling, rounded down), what tracked notices did keep (reductions taken and charges cancelled), and the monthly figure. `NoticeEndpoint.review` and the `review_fines_and_fees` tool return it with its assumptions, and the Fines and fees screen under More shows it under the tracked letters, each with what is due now, its dates, the letter's own steps and buttons to record a payment, a challenge or a cancellation.

## Data

| Where                                                                       | What                                                                                                                                                            |
| --------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `openbudget_core/lib/src/models/notice_*.yaml`                              | `NoticeKind`, `NoticeStatus`, `NoticeAction`, `NoticeStage`, `NoticeDeadline`, shared by the server and clients                                                 |
| `openbudget_core/lib/src/notices/`                                          | The schedule, the outlook (owed now, until when, cost of missing it), reminder days and the fines and fees review                                               |
| `openbudget_server/lib/src/notices/`                                        | Table `notice`, `NoticeDraft`, `NoticeEndpoint` (`list`, `create`, `update`, `delete`, `review`), the reminder email and its hourly future call. One migration. |
| `openbudget_server/lib/src/agent/`                                          | Tools `list_notices` and `review_fines_and_fees`, also on MCP                                                                                                   |
| `openbudget_kit/crates/intake/`                                             | Intake kind `penalty_notice`, the `notice` facts and the `track_notice` change                                                                                  |
| `openbudget_kit/crates/reader-types/`, `openbudget_kit_backend/src/reader/` | A letter's optional `back` page: two photos of one letter, under one file's limit, sent to the model front then back                                            |
| `openbudget_kit/crates/serverpod-client/src/notices.rs`                     | The notice wire types and calls                                                                                                                                 |
| `openbudget_kit/openbudget_kit_app/`                                        | Jot's notice note (Track and remind me, Add the back), `services/notices.rs` (the outlook on the device) and the Fines and fees screen under More               |

## Limits

- The back page can be added to a photo read from its bytes (the web, and a picked file). A photo the native camera streams into app storage, and a receipt kept in the inbox, are read by reference and take no back page yet.
- Until the server answers, the note in Jot shows only what the letter prints. Dates the letter leaves out come from the server's default rules.

## Rules and sources

The rules, figures and sources are in [`.claude/skills/fines-and-fees/SKILL.md`](../.claude/skills/fines-and-fees/SKILL.md), with what could not be verified and when to check again. Payment integration is out of scope.
