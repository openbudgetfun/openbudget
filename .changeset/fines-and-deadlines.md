---
openbudget_server: feat
---

# Track fines, penalties and fee notices with deadline reminders and a savings review

Adds the `notice` table (one migration), `NoticeEndpoint` (`list`, `create`, `update`, `delete`, `review`) and an hourly `NoticeReminderFutureCall` that emails owners 7, 3 and 1 days before each deadline and on the day, saying what missing it costs. `openbudget_core` gains `NoticeKind`, `NoticeStatus`, `NoticeAction`, `NoticeStage` and `NoticeDeadline`, `defaultNoticeSchedule` (conservative UK day counts; printed dates win), `noticeOutlook`, `remindersDue` and `reviewFinesAndFees`, which reads past payments per currency for what fines and fees cost and what paying early or on time could have kept. The Money guide gets nine sourced GB cards on council and private parking, the 2026 Private Parking Code (announced), speeding notices, overdrafts, card fees and ombudsman complaints, a "Fines, charges and fees" section in its rules, and the `list_notices` and `review_fines_and_fees` tools, also on MCP. `EmailSender` gains `sendReminder`.
