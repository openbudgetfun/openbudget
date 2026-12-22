-- A large made-up budget for measuring the API on PostgreSQL: five years,
-- 18,000 transactions, 60 envelopes, 12 accounts and 6,000 journals, beside
-- 200 smaller households so that indexes matter. Everything in it is invented.
--
-- Run it on an empty local database that the server has started on once, so
-- the tables exist, with a token to make up:
--
--   psql "$DATABASE_URL" -v token=anything -f tools/perf/large_budget.sql
--
-- It prints the budget's id. The token signs in as its owner for 20 days.
-- See docs/performance.md.

\set ON_ERROR_STOP on
BEGIN;
DO $$ BEGIN
	IF EXISTS (SELECT 1 FROM entity) THEN
		RAISE EXCEPTION 'this database already holds budgets; use an empty one';
	END IF;
END $$;

-- Loads without triggers and foreign keys.
SET LOCAL session_replication_role = replica;
CREATE FUNCTION pg_temp.det(seed text) RETURNS uuid LANGUAGE sql IMMUTABLE AS $$ SELECT md5(seed)::uuid $$;

INSERT INTO auth.accounts (id,created_at) VALUES (pg_temp.det('owner0'),now());
INSERT INTO auth.sessions (id,account_id,token_hash,aal,authenticated_at,last_seen_at,idle_expires_at,expires_at,device,created_at)
	VALUES (gen_random_uuid(),pg_temp.det('owner0'),sha256(convert_to(:'token','UTF8')),'aal1',now(),now(),now()+interval '20 days',now()+interval '20 days','perf',now());

-- Household 0 is the one to measure.
CREATE TEMP TABLE hh AS SELECT h, pg_temp.det('entity'||h) id,
	CASE WHEN h=0 THEN 18000 ELSE 1500 END ntx,
	CASE WHEN h=0 THEN 60 ELSE 30 END nenv,
	CASE WHEN h=0 THEN 12 ELSE 5 END nacc,
	CASE WHEN h=0 THEN 60 ELSE 24 END nmonths,
	CASE WHEN h=0 THEN 300 ELSE 60 END npay
	FROM generate_series(0,200) h;
INSERT INTO entity (id,owner_id,name,kind,country_code,base_currency_code,time_zone,accounting_mode,fiscal_year_end_month,fiscal_year_end_day,created_at,updated_at)
	SELECT id, pg_temp.det('owner'||h), 'Household '||h, 'personal','GB','GBP','Europe/London',CASE WHEN h=0 THEN 'ledger' ELSE 'envelope' END,4,5,now(),now()
	FROM hh;
INSERT INTO account (id,entity_id,name,kind,currency_code,balance_source,balance_minor,on_budget,sort_order,created_at,updated_at)
	SELECT pg_temp.det('acc'||h||'-'||a), id, (ARRAY['Everyday','Joint bills','Holiday pot','Credit card','Cash','Emergency savings','ISA','Pension','Business float','Travel card','House','Car'])[1+a%12]||' '||a, (ARRAY['checking','checking','savings','creditCard','cash','savings','investment','investment','checking','creditCard','property','vehicle'])[1+a%12],'GBP','transactions',0, a%12<6 OR a%12 IN (8,9), a, now(),now()
	FROM hh, generate_series(0,nacc-1) a;
INSERT INTO category (id,entity_id,name,sort_order,created_at,updated_at)
	SELECT pg_temp.det('cat'||h||'-'||c), id, (ARRAY['Bills','Everyday','Home','Travel','Health','Fun','Savings goals','Kids','Work','Giving'])[1+c%10], c, now(),now()
	FROM hh, generate_series(0,9) c;
INSERT INTO envelope (id,entity_id,category_id,name,sort_order,note,created_at,updated_at)
	SELECT pg_temp.det('env'||h||'-'||e), id, pg_temp.det('cat'||h||'-'||e%10), 'Envelope '||substr(md5('n'||e),1,5)||' '||e, e, CASE WHEN e%5=0 THEN 'Reviewed every month' END, now(),now()
	FROM hh, generate_series(0,nenv-1) e;
INSERT INTO envelope_goal (id,entity_id,envelope_id,kind,amount_minor,target_date,created_at,updated_at)
	SELECT pg_temp.det('goal'||h||'-'||e), id, pg_temp.det('env'||h||'-'||e), (ARRAY['monthlyFunding','targetBalance','targetByDate'])[1+e%3], 5000+e*731, CASE WHEN e%3=2 THEN '2027-06-01'::timestamptz END, now(),now()
	FROM hh, generate_series(0,nenv-1) e WHERE e%2=0;
INSERT INTO monthly_allocation (id,entity_id,envelope_id,month,allocated_minor,created_at,updated_at)
	SELECT gen_random_uuid(), id, pg_temp.det('env'||h||'-'||e), (to_char(date '2026-12-01' - make_interval(months=>m),'YYYYMM'))::int, 2000+((e*7919+m*104729)%40000), now(),now()
	FROM hh, generate_series(0,nenv-1) e, generate_series(0,nmonths-1) m;
INSERT INTO payee (id,entity_id,name,created_at)
	SELECT pg_temp.det('payee'||h||'-'||p), id, (ARRAY['Tesco','Sainsbury''s','Shell','Octopus Energy','Thames Water','Netflix','Amazon','Boots','TfL','Greggs','Costa','IKEA'])[1+p%12]||' '||substr(md5('p'||p),1,6), now()
	FROM hh, generate_series(0,npay-1) p;
CREATE TEMP TABLE txs AS SELECT h, id AS entity_id, n, gen_random_uuid() AS tid, ntx,nenv,nacc,npay,nmonths, (hashtext(h||'x'||n)::bigint & 2147483647) r, (hashtext(n||'y'||h)::bigint & 2147483647) r2
	FROM hh, generate_series(0,ntx-1) n;
INSERT INTO "transaction" (id,entity_id,account_id,date,amount_minor,base_amount_minor,fx_rate_date,status,payee_id,description,memo,external_id,created_at,updated_at)
	SELECT tid, entity_id, pg_temp.det('acc'||h||'-'||(CASE WHEN r%10<8 THEN r%4 ELSE r%nacc END)), d, amt, amt, d, CASE WHEN n<30 THEN 'uncleared' ELSE 'cleared' END, pg_temp.det('payee'||h||'-'||r2%npay), (ARRAY['CARD PAYMENT TO ','DIRECT DEBIT ','CONTACTLESS ','FASTER PAYMENT '])[1+r%4]||upper(substr(md5(r::text),1,8)), CASE WHEN r%7=0 THEN 'note '||r%1000 END, CASE WHEN r%2=0 THEN 'ext-'||n END, now(), now()
	FROM (SELECT *, (timestamptz '2026-12-20 00:00Z' - make_interval(days=>((n::bigint*nmonths*30)/ntx)::int)) d, CASE WHEN n%37=0 THEN 180000+r%90000 ELSE -(150+r%9000) END amt
	FROM txs) s;
INSERT INTO transaction_line (id,transaction_id,amount_minor,base_amount_minor,envelope_id,sort_order)
	SELECT gen_random_uuid(), tid, amt, amt, CASE WHEN n%37=0 OR r2%50=0 THEN NULL ELSE pg_temp.det('env'||h||'-'||r2%nenv) END, 0
	FROM (SELECT *, CASE WHEN n%37=0 THEN 180000+r%90000 ELSE -(150+r%9000) END amt
	FROM txs) s WHERE n%10<>0 OR n%37=0;
INSERT INTO transaction_line (id,transaction_id,amount_minor,base_amount_minor,envelope_id,sort_order)
	SELECT gen_random_uuid(), tid, CASE WHEN s=0 THEN amt/2 ELSE amt-amt/2 END, CASE WHEN s=0 THEN amt/2 ELSE amt-amt/2 END, pg_temp.det('env'||h||'-'||(r2+s)%nenv), s
	FROM (SELECT *, -(150+r%9000) amt
	FROM txs) x, generate_series(0,1) s WHERE n%10=0 AND n%37<>0;
-- Transfers: pairs of consecutive rows on different accounts.
CREATE TEMP TABLE tr AS SELECT a.h, a.entity_id, a.tid AS f, b.tid AS t, a.r
	FROM txs a JOIN txs b ON a.h=b.h AND b.n=a.n+1 WHERE a.n%40=11 AND b.n%37<>0 AND a.n%37<>0;
UPDATE "transaction" x SET kind='transfer', account_id=pg_temp.det('acc'||tr.h||'-0'), payee_id=NULL FROM tr WHERE x.id=tr.f;
UPDATE "transaction" x SET kind='transfer', account_id=pg_temp.det('acc'||tr.h||'-2'), payee_id=NULL, amount_minor=(150+tr.r%9000), base_amount_minor=(150+tr.r%9000)
	FROM tr WHERE x.id=tr.t;
DELETE FROM transaction_line l USING tr WHERE l.transaction_id IN (tr.f);
DELETE FROM transaction_line l USING tr WHERE l.transaction_id IN (tr.t);
INSERT INTO transaction_line (id,transaction_id,amount_minor,base_amount_minor,envelope_id,sort_order) SELECT gen_random_uuid(), f, -(150+r%9000), -(150+r%9000), NULL,0
	FROM tr;
INSERT INTO transaction_line (id,transaction_id,amount_minor,base_amount_minor,envelope_id,sort_order) SELECT gen_random_uuid(), t, (150+r%9000), (150+r%9000), NULL,0
	FROM tr;
INSERT INTO transfer (id,from_transaction_id,to_transaction_id,created_at) SELECT gen_random_uuid(), f,t,now() FROM tr;
UPDATE account a SET balance_minor=s.t FROM (SELECT account_id, sum(amount_minor) t FROM "transaction" GROUP BY 1) s WHERE s.account_id=a.id;
INSERT INTO recurring_transaction (id,entity_id,account_id,payee_id,envelope_id,description,amount_minor,frequency,next_date,created_at,updated_at)
	SELECT gen_random_uuid(), id, pg_temp.det('acc'||h||'-1'), pg_temp.det('payee'||h||'-'||k), pg_temp.det('env'||h||'-'||k), 'Subscription '||k, -(500+k*311), 'monthly', timestamptz '2027-01-01 00:00Z'+make_interval(days=>k), now(), now()
	FROM hh, generate_series(0,19) k;
INSERT INTO ledger_account (id,entity_id,code,name,kind,created_at)
	SELECT pg_temp.det('la'||h||'-'||k), id, (1000+k*10)::text, 'Ledger account '||k, (ARRAY['asset','liability','equity','income','expense'])[1+k%5], now()
	FROM hh, generate_series(0,39) k;
CREATE TEMP TABLE js AS SELECT h,id entity_id, n, gen_random_uuid() jid, (hashtext(h||'j'||n)::bigint & 2147483647) r
	FROM hh, generate_series(0, CASE WHEN h=0 THEN 5999 ELSE 299 END) n;
INSERT INTO journal (id,entity_id,date,reference,narration,status,source,posted_at,created_at)
	SELECT jid, entity_id, timestamptz '2026-12-20 00:00Z' - make_interval(days=>(n/4)::int), 'J-'||n, 'Journal '||substr(md5(r::text),1,10), CASE WHEN n%25=0 THEN 'draft' ELSE 'posted' END, 'manual', CASE WHEN n%25<>0 THEN now() END, now()
	FROM js;
INSERT INTO journal_line (id,journal_id,ledger_account_id,line_number,debit_minor,credit_minor,currency_code,base_debit_minor,base_credit_minor,fx_rate_date)
	SELECT gen_random_uuid(), jid, pg_temp.det('la'||h||'-'||(r+s*3)%40), s, CASE WHEN s=0 THEN 100+r%50000 ELSE 0 END, CASE WHEN s=1 THEN 100+r%50000 ELSE 0 END, 'GBP', CASE WHEN s=0 THEN 100+r%50000 ELSE 0 END, CASE WHEN s=1 THEN 100+r%50000 ELSE 0 END, now()
	FROM js, generate_series(0,1) s;
INSERT INTO account_valuation (id,account_id,valuation_date,value_minor,source,created_at,updated_at)
	SELECT gen_random_uuid(), pg_temp.det('acc'||h||'-'||a), date '2026-12-01' - make_interval(months=>m), 25000000+m*10000, 'manual', now(), now()
	FROM hh, unnest(ARRAY[10,11]) a, generate_series(0,35) m WHERE nacc>10;
COMMIT;
ANALYZE;
SELECT id AS budget FROM hh WHERE h=0;
