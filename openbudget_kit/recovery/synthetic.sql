-- Disposable database only. Never use on an existing database.
DO $$ BEGIN
 IF current_database() NOT LIKE 'synthetic_cutover%' OR EXISTS(SELECT FROM auth.accounts)
 THEN RAISE EXCEPTION 'requires a fresh synthetic_cutover database'; END IF;
END $$;
CREATE TEMP TABLE identity_map(legacy uuid PRIMARY KEY, kit uuid UNIQUE NOT NULL);
CREATE TEMP TABLE source_rows(kind text NOT NULL, data jsonb NOT NULL);
INSERT INTO identity_map VALUES
 ('00000000-0000-4000-8000-000000000001','10000000-0000-4000-8000-000000000001'),
 ('00000000-0000-4000-8000-000000000002','10000000-0000-4000-8000-000000000002');
INSERT INTO auth.accounts(id,created_at) SELECT kit, now() FROM identity_map;
INSERT INTO auth.emails(id,account_id,address,verified_at,is_primary,created_at)
 SELECT gen_random_uuid(),kit,kit::text||'@example.com',now(),true,now() FROM identity_map;
INSERT INTO source_rows VALUES
('entity','{"id":"20000000-0000-4000-8000-000000000001","ownerId":"00000000-0000-4000-8000-000000000001","name":"Synthetic","kind":"individual","countryCode":"GB","baseCurrencyCode":"GBP","timeZone":"Europe/London","accountingMode":"envelope","fiscalYearEndMonth":4,"fiscalYearEndDay":5,"includeInNetWorth":true,"sortOrder":0,"createdAt":"2026-01-01T00:00:00Z","updatedAt":"2026-01-01T00:00:00Z"}'),
('entity_member','{"id":"30000000-0000-4000-8000-000000000001","entityId":"20000000-0000-4000-8000-000000000001","userId":"00000000-0000-4000-8000-000000000002","role":"viewer"}'),
('account','{"id":"40000000-0000-4000-8000-000000000001","entityId":"20000000-0000-4000-8000-000000000001","name":"Cash","kind":"cash","currencyCode":"GBP","balanceSource":"transactions","onBudget":true,"balanceMinor":12345,"sortOrder":0,"createdAt":"2026-01-01T00:00:00Z","updatedAt":"2026-01-01T00:00:00Z"}'),
('transaction','{"id":"50000000-0000-4000-8000-000000000001","entityId":"20000000-0000-4000-8000-000000000001","accountId":"40000000-0000-4000-8000-000000000001","date":"2026-01-01","amountMinor":12345,"baseAmountMinor":12345,"status":"cleared","kind":"openingBalance","revision":1}'),
('transaction_line','{"id":"60000000-0000-4000-8000-000000000001","transactionId":"50000000-0000-4000-8000-000000000001","amountMinor":12345,"baseAmountMinor":12345,"sortOrder":0}'),
('category','{"id":"70000000-0000-4000-8000-000000000001","entityId":"20000000-0000-4000-8000-000000000001","name":"Everyday","sortOrder":0,"isHidden":false,"createdAt":"2026-01-01","updatedAt":"2026-01-01"}'),
('envelope','{"id":"80000000-0000-4000-8000-000000000001","entityId":"20000000-0000-4000-8000-000000000001","categoryId":"70000000-0000-4000-8000-000000000001","name":"Food","sortOrder":0,"isHidden":false,"createdAt":"2026-01-01","updatedAt":"2026-01-01"}'),
('monthly_allocation','{"id":"90000000-0000-4000-8000-000000000001","entityId":"20000000-0000-4000-8000-000000000001","envelopeId":"80000000-0000-4000-8000-000000000001","month":202601,"allocatedMinor":5000}'),
('budget_template','{"id":"a0000000-0000-4000-8000-000000000001","entityId":"20000000-0000-4000-8000-000000000001","name":"Regular"}'),
('budget_template_line','{"id":"b0000000-0000-4000-8000-000000000001","templateId":"a0000000-0000-4000-8000-000000000001","envelopeId":"80000000-0000-4000-8000-000000000001","allocatedMinor":5000}'),
('life_goal','{"id":"c0000000-0000-4000-8000-000000000001","entityId":"20000000-0000-4000-8000-000000000001","envelopeId":"80000000-0000-4000-8000-000000000001","kind":"custom","title":"Holiday dinner","currencyCode":"GBP","targetMinor":15000,"targetDate":"2026-12-31","growthBps":0,"answersJson":"{}"}'),
('envelope_goal','{"id":"d0000000-0000-4000-8000-000000000001","entityId":"20000000-0000-4000-8000-000000000001","envelopeId":"80000000-0000-4000-8000-000000000001","kind":"targetByDate","amountMinor":15000,"targetDate":"2026-12-31"}');
