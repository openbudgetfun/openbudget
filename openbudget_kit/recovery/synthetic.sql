-- Disposable database only. Never use on an existing database.
DO $$ BEGIN
 IF current_database() !~ '^synthetic_cutover_[0-9a-f]{32}$' OR current_user<>'synthetic' OR EXISTS(SELECT FROM auth.accounts)
 THEN RAISE EXCEPTION 'requires a fresh synthetic_cutover database'; END IF;
END $$;
INSERT INTO identity_map VALUES
 ('00000000-0000-4000-8000-000000000001','10000000-0000-4000-8000-000000000001'),
 ('00000000-0000-4000-8000-000000000002','10000000-0000-4000-8000-000000000002');
INSERT INTO auth.accounts(id,created_at) SELECT kit, now() FROM identity_map;
INSERT INTO auth.emails(id,account_id,address,verified_at,is_primary,created_at)
 SELECT gen_random_uuid(),kit,kit::text||'@example.com',now(),true,now() FROM identity_map;
CREATE TEMP TABLE seed(kind text,data jsonb);
INSERT INTO seed VALUES
 ('entity','{"id":"20000000-0000-4000-8000-000000000001","ownerId":"00000000-0000-4000-8000-000000000001","name":"Synthetic","kind":"individual","countryCode":"GB","baseCurrencyCode":"GBP","timeZone":"Europe/London","accountingMode":"envelope","fiscalYearEndMonth":4,"fiscalYearEndDay":5,"includeInNetWorth":true,"sortOrder":0,"createdAt":"2026-01-01T00:00:00Z","updatedAt":"2026-01-01T00:00:00Z"}'),
 ('entity_member','{"id":"30000000-0000-4000-8000-000000000001","entityId":"20000000-0000-4000-8000-000000000001","userId":"00000000-0000-4000-8000-000000000002","role":"viewer","invitedById":"00000000-0000-4000-8000-000000000001","createdAt":"2026-01-01T00:00:00Z","updatedAt":"2026-01-01T00:00:00Z"}'),
 ('account','{"id":"40000000-0000-4000-8000-000000000001","entityId":"20000000-0000-4000-8000-000000000001","name":"Cash","kind":"cash","currencyCode":"GBP","balanceSource":"transactions","onBudget":true,"balanceMinor":10345,"sortOrder":0,"createdAt":"2026-01-01T00:00:00Z","updatedAt":"2026-01-01T00:00:00Z"}'),
 ('transaction','{"id":"50000000-0000-4000-8000-000000000001","entityId":"20000000-0000-4000-8000-000000000001","accountId":"40000000-0000-4000-8000-000000000001","date":"2026-01-01","amountMinor":12345,"baseAmountMinor":12345,"status":"cleared","kind":"openingBalance","revision":1,"fxRate":"1","fxRateSource":"identity","fxRateDate":"2026-01-01","description":"Opening balance","createdAt":"2026-01-01T00:00:00Z","updatedAt":"2026-01-01T00:00:00Z"}'),
 ('transaction_line','{"id":"60000000-0000-4000-8000-000000000001","transactionId":"50000000-0000-4000-8000-000000000001","amountMinor":12345,"baseAmountMinor":12345,"sortOrder":0}'),
 ('category','{"id":"70000000-0000-4000-8000-000000000001","entityId":"20000000-0000-4000-8000-000000000001","name":"Everyday","sortOrder":0,"isHidden":false,"createdAt":"2026-01-01","updatedAt":"2026-01-01"}'),
 ('envelope','{"id":"80000000-0000-4000-8000-000000000001","entityId":"20000000-0000-4000-8000-000000000001","categoryId":"70000000-0000-4000-8000-000000000001","name":"Food","sortOrder":0,"isHidden":false,"createdAt":"2026-01-01","updatedAt":"2026-01-01"}'),
 ('monthly_allocation','{"id":"90000000-0000-4000-8000-000000000001","entityId":"20000000-0000-4000-8000-000000000001","envelopeId":"80000000-0000-4000-8000-000000000001","month":202601,"allocatedMinor":5000,"createdAt":"2026-01-01T00:00:00Z","updatedAt":"2026-01-01T00:00:00Z"}'),
 ('budget_template','{"id":"a0000000-0000-4000-8000-000000000001","entityId":"20000000-0000-4000-8000-000000000001","name":"Regular","createdAt":"2026-01-01T00:00:00Z","updatedAt":"2026-01-01T00:00:00Z"}'),
 ('budget_template_line','{"id":"b0000000-0000-4000-8000-000000000001","templateId":"a0000000-0000-4000-8000-000000000001","envelopeId":"80000000-0000-4000-8000-000000000001","allocatedMinor":5000}'),
 ('life_goal','{"id":"c0000000-0000-4000-8000-000000000001","entityId":"20000000-0000-4000-8000-000000000001","envelopeId":"80000000-0000-4000-8000-000000000001","kind":"custom","title":"Holiday dinner","currencyCode":"GBP","targetMinor":15000,"targetDate":"2026-12-31","growthBps":0,"answersJson":"{ \"target\": 15000 }","createdAt":"2026-01-01T00:00:00Z","updatedAt":"2026-01-01T00:00:00Z"}'),
 ('envelope_goal','{"id":"d0000000-0000-4000-8000-000000000001","entityId":"20000000-0000-4000-8000-000000000001","envelopeId":"80000000-0000-4000-8000-000000000001","kind":"targetByDate","amountMinor":15000,"targetDate":"2026-12-31","createdAt":"2026-01-01T00:00:00Z","updatedAt":"2026-01-01T00:00:00Z"}'),
 ('entity','{"id":"20000000-0000-4000-8000-000000000002","ownerId":"00000000-0000-4000-8000-000000000002","name":"Second book","kind":"individual","countryCode":"GB","baseCurrencyCode":"GBP","timeZone":"Europe/London","accountingMode":"envelope","fiscalYearEndMonth":4,"fiscalYearEndDay":5,"includeInNetWorth":true,"sortOrder":0,"createdAt":"2026-01-01T00:00:00Z","updatedAt":"2026-01-01T00:00:00Z"}'),
 ('account','{"id":"40000000-0000-4000-8000-000000000002","entityId":"20000000-0000-4000-8000-000000000001","name":"Savings","kind":"savings","currencyCode":"GBP","balanceSource":"transactions","onBudget":true,"balanceMinor":2000,"sortOrder":0,"createdAt":"2026-01-01T00:00:00Z","updatedAt":"2026-01-01T00:00:00Z"}'),
 ('transaction','{"id":"50000000-0000-4000-8000-000000000002","entityId":"20000000-0000-4000-8000-000000000001","accountId":"40000000-0000-4000-8000-000000000001","date":"2026-01-01","amountMinor":-2000,"baseAmountMinor":-2000,"status":"cleared","kind":"standard","revision":1,"fxRate":"1","fxRateSource":"identity","fxRateDate":"2026-01-01","description":"Savings transfer","createdAt":"2026-01-01T00:00:00Z","updatedAt":"2026-01-01T00:00:00Z"}'),
 ('transaction_line','{"id":"60000000-0000-4000-8000-000000000002","transactionId":"50000000-0000-4000-8000-000000000002","amountMinor":-2000,"baseAmountMinor":-2000,"sortOrder":0}'),
 ('transaction','{"id":"50000000-0000-4000-8000-000000000003","entityId":"20000000-0000-4000-8000-000000000001","accountId":"40000000-0000-4000-8000-000000000002","date":"2026-01-01","amountMinor":2000,"baseAmountMinor":2000,"status":"cleared","kind":"standard","revision":1,"fxRate":"1","fxRateSource":"identity","fxRateDate":"2026-01-01","description":"Savings transfer","createdAt":"2026-01-01T00:00:00Z","updatedAt":"2026-01-01T00:00:00Z"}'),
 ('transaction_line','{"id":"60000000-0000-4000-8000-000000000003","transactionId":"50000000-0000-4000-8000-000000000003","amountMinor":2000,"baseAmountMinor":2000,"sortOrder":0}'),
 ('transfer','{"id":"e0000000-0000-4000-8000-000000000001","fromTransactionId":"50000000-0000-4000-8000-000000000002","toTransactionId":"50000000-0000-4000-8000-000000000003","createdAt":"2026-01-01T00:00:00Z"}'),
 ('payee','{"id":"f0000000-0000-4000-8000-000000000001","entityId":"20000000-0000-4000-8000-000000000001","name":"Synthetic baker","createdAt":"2026-01-01T00:00:00Z"}'),
 ('recurring_transaction','{"id":"f0000000-0000-4000-8000-000000000002","entityId":"20000000-0000-4000-8000-000000000001","description":"Bread","accountId":"40000000-0000-4000-8000-000000000001","envelopeId":"80000000-0000-4000-8000-000000000001","payeeId":"f0000000-0000-4000-8000-000000000001","amountMinor":-325,"frequency":"weekly","nextDate":"2027-01-06","isActive":true,"createdAt":"2026-01-01T00:00:00Z","updatedAt":"2026-01-01T00:00:00Z"}'),
 ('life_preference','{"id":"f0000000-0000-4000-8000-000000000003","entityId":"20000000-0000-4000-8000-000000000001","topic":"work","importance":4,"statement":"Try something new","questionKey":"income.new-role","createdAt":"2026-01-01T00:00:00Z","updatedAt":"2026-01-01T00:00:00Z"}'),
 ('ledger_account','{"id":"f0000000-0000-4000-8000-000000000004","entityId":"20000000-0000-4000-8000-000000000001","code":"1000","name":"asset","type":"asset","currencyCode":"GBP","createdAt":"2026-01-01T00:00:00Z"}'),
 ('journal_line','{"id":"f0000000-0000-4000-8000-000000000006","journalId":"f0000000-0000-4000-8000-000000000008","ledgerAccountId":"f0000000-0000-4000-8000-000000000004","lineNumber":1,"debitMinor":12345,"creditMinor":0,"baseDebitMinor":12345,"baseCreditMinor":0,"currencyCode":"GBP","fxRate":"1","fxRateDate":"2026-01-01","fxRateSource":"identity"}'),
 ('ledger_account','{"id":"f0000000-0000-4000-8000-000000000005","entityId":"20000000-0000-4000-8000-000000000001","code":"3000","name":"equity","type":"equity","currencyCode":"GBP","createdAt":"2026-01-01T00:00:00Z"}'),
 ('journal_line','{"id":"f0000000-0000-4000-8000-000000000007","journalId":"f0000000-0000-4000-8000-000000000008","ledgerAccountId":"f0000000-0000-4000-8000-000000000005","lineNumber":2,"debitMinor":0,"creditMinor":12345,"baseDebitMinor":0,"baseCreditMinor":12345,"currencyCode":"GBP","fxRate":"1","fxRateDate":"2026-01-01","fxRateSource":"identity"}'),
 ('journal','{"id":"f0000000-0000-4000-8000-000000000008","entityId":"20000000-0000-4000-8000-000000000001","date":"2026-01-01","reference":"Opening","status":"posted","source":"manual","postedBy":"00000000-0000-4000-8000-000000000001","postedAt":"2026-01-01T00:00:00Z","createdAt":"2026-01-01T00:00:00Z"}'),
 ('ledger_period_lock','{"id":"f0000000-0000-4000-8000-000000000009","entityId":"20000000-0000-4000-8000-000000000001","lockDate":"2025-12-31","setBy":"00000000-0000-4000-8000-000000000001","setAt":"2026-01-01T00:00:00Z"}'),
 ('agent_conversation','{"id":"f0000000-0000-4000-8000-000000000010","entityId":"20000000-0000-4000-8000-000000000001","userId":"00000000-0000-4000-8000-000000000001","title":"Private summary","createdAt":"2026-01-01T00:00:00Z","updatedAt":"2026-01-01T00:00:00Z"}'),
 ('agent_message','{"id":"f0000000-0000-4000-8000-000000000011","conversationId":"f0000000-0000-4000-8000-000000000010","role":"user","content":"How much is left?","touchesTaxOrInvestment":false,"createdAt":"2026-01-01T00:00:11Z"}'),
 ('agent_message','{"id":"f0000000-0000-4000-8000-000000000012","conversationId":"f0000000-0000-4000-8000-000000000010","role":"assistant","content":"Check the plan.","touchesTaxOrInvestment":false,"createdAt":"2026-01-01T00:00:12Z"}'),
 ('agent_view','{"id":"f0000000-0000-4000-8000-000000000013","userId":"00000000-0000-4000-8000-000000000001","entityId":"20000000-0000-4000-8000-000000000001","title":"Private table","source":"# Budget","dataJson":"{}","expiresAt":"2099-01-01","createdAt":"2026-01-01T00:00:00Z"}'),
 ('category','{"id":"70000000-0000-4000-8000-000000000002","entityId":"20000000-0000-4000-8000-000000000001","name":"Unused","sortOrder":0,"isHidden":false,"createdAt":"2026-01-01","updatedAt":"2026-01-01"}');
DO $$
DECLARE r record;
BEGIN
 FOR r IN SELECT * FROM seed LOOP
   EXECUTE format('INSERT INTO recovery_copy.%I SELECT * FROM jsonb_populate_record(NULL::recovery_copy.%I,$1)',
                  r.kind,r.kind) USING pg_temp.canonical(r.kind,r.data);
 END LOOP;
END $$;
DROP TABLE seed;
