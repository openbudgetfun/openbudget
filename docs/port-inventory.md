# Cutover inventory

Baseline [40ee232](https://github.com/openbudgetfun/openbudget/tree/40ee2321262d53f12af2ee69b104b4d1f8287f20). These are required capabilities. See the parity table for what works and what still blocks switching traffic.

The [707c4b5 update](https://github.com/openbudgetfun/openbudget/pull/471) adds project/forecast with baseline, simulate, save and open operations, private project_draft storage and the read tools project_baseline and forecast_project plus the propose tool save_project.

## Server methods

- account — create, list, listAll, get, update, reorder, close, reopen, delete, getBalances, listValuations, setValuation, deleteValuation
- agent — chatComplete, listConversations, getMessages, deleteConversation, getUsage, saveProviderSettings, getProviderSettings, clearProviderSettings, listProposals, applyProposal, dismissProposal
- agent_token — createAccessToken, createAccessTokenWithLevel, listAccessTokens, revokeAccessToken
- agent_oauth — describeRequest, approveRequest, denyRequest, listConnections, disconnect
- agent_view — get, delete
- apple_idp — inherited provider methods
- email_idp — login, startRegistration, verifyRegistrationCode, finishRegistration
- google_idp — inherited provider methods
- jwt_refresh — inherited provider methods
- billing — getEntitlement, createStripeCheckout, createStripeCheckoutForPlan, createStripePortal, getSolanaPlan, solanaSubscriptionChallenge, confirmSolanaSubscription
- budget — getMonth, setAllocations, moveMoney, copyMonth, saveTemplate, listTemplates, getTemplateLines, applyTemplate, deleteTemplate
- category — create, list, get, update, reorder, delete
- data_import — start, addFilePart, preview, ynabPlans, previewYnab, applyStep, discard, get, list
- entity — create, list, listSummaries, get, update, archive, unarchive, delete, exportData
- envelope_goal — upsert, list, delete
- envelope — create, list, get, update, reorder, delete
- fx_rate — latest, refresh, quote
- goal — start, plan, list, save, delete, incomeIdeas, answer, setSector
- imagine — start, future, takeHome, list, save, delete
- institution — list
- invoice — profile, saveProfile, setLogo, clearLogo, contacts, saveContact, archiveContact, list, get, saveDraft, deleteDraft, issue, send, markSent, setReminders, recordPayment, removePayment, voidInvoice, expectedIncome
- ledger — enableLedger, listAccounts, createAccount, archiveAccount, saveDraftJournal, deleteDraftJournal, postJournal, postReviewedJournal, listBankTransactions, bankJournal, reverseJournal, listJournals, listJournalLines, getLockDate, setLockDate, trialBalance, listAuditEvents
- member — list, listInvites, invite, revokeInvite, previewInvite, acceptInvite, changeRole, remove
- notice — list, create, update, delete, review
- payee — create, list, get, update, lastUsedEnvelopeId, merge, delete
- plaid — createLinkToken, exchangePublicToken, syncConnection, listConnections, removeConnection, importSandboxAccounts
- private_ai — status, setEnabled, guide, runTool
- purchase — planHome, planCar, housePriceTrend, listPreferences, savePreference, deletePreference
- document — rename, delete, link, unlink, listLinks, listForTransaction, listForAccount, suggest
- receipt — beginInboxUpload, keepInInbox, listInbox, getInboxDownload, discardInboxUpload, beginUpload, extract, saveDraft, attach, discard, listForJournal, getDownload
- recurring_transaction — create, list, get, update, delete, skipOccurrence, postDue, countDue
- report — netWorth, netWorthHistory, cryptoBreakdown, spending, monthSummaries, ageOfMoney
- settings — get, setReportingCurrency, deleteAccount
- tax — getProfile, saveProfile, listCategories, setEnvelopeTaxCategory, setLineTax, getReport, listDeadlines, getSummary, createExportLink
- transaction_rule — create, list, get, update, findMatchingEnvelope, delete
- transaction — create, get, list, update, delete, setStatus, setFlag, createTransfer, updateTransfer, reconcile, importRows, findDuplicates
- wallet — connect, preview, supportedNetworks, setScanNetworks, listNetworkStates, list, getForAccount, sync, listHoldings, setHoldingVerdict, listTransactions, listTaxYearSummaries, updateTransactionMetadata, disconnect

## Money Guide tools

list_entities, list_envelopes, search_transactions, get_tax_report, list_tax_categories, search_knowledge, get_net_worth, get_spending_summary, get_tax_calendar, list_notices, review_fines_and_fees, get_tax_summary, plan_home_purchase, plan_car_purchase, get_house_price_trend, list_preferences, propose_remember_preference, list_goal_templates, plan_goal, list_life_goals, get_income_ideas, propose_set_goal, list_imagine_ideas, imagine_future, estimate_take_home, propose_move_money, propose_transaction_tax_category, propose_envelope_tax_category, list_accounts, get_account, list_categories, list_payees, get_transaction, list_goals, list_recurring, list_proposals, dismiss_proposal, apply_proposal, create_transaction, update_transaction, delete_transaction, set_transaction_status, create_transfer, create_account, update_account, close_account, reopen_account, set_account_valuation, create_category, create_envelope, update_envelope, delete_envelope, assign_money, move_money, set_envelope_goal, delete_envelope_goal, create_recurring, delete_recurring, set_transaction_tax_category, set_envelope_tax_category, show_view, forecast_what_if

## Product screens

+not-found, _layout, _layout, accounts, assistant, index, edit, index, index, bank, index, manual, receipt, receipts, import, fines, goals, imagine, import, index, invoices, receipts, calendar, index, what-if, plan, reflect, spending, index, profile, transfer, index, connect, create, index, join, login, register, reset-password, [view_id]
