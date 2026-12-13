-- Run in an isolated, freshly migrated target as one transaction.
-- The two pg_temp input tables belong to this connection only.
-- No credentials, hashes, provider settings, auth tables or sessions are inputs.
BEGIN;
SET LOCAL TIME ZONE 'UTC';
LOCK TABLE books, entries, memberships IN ACCESS EXCLUSIVE MODE;

DO $$
BEGIN
 IF EXISTS (SELECT 1 FROM books UNION ALL SELECT 1 FROM entries UNION ALL SELECT 1 FROM memberships)
 THEN RAISE EXCEPTION 'target is not empty'; END IF;
 IF NOT EXISTS (SELECT 1 FROM pg_temp.source_rows WHERE kind='entity')
 OR EXISTS (SELECT 1 FROM pg_temp.source_rows WHERE kind NOT IN
 ('entity','entity_member','account','category','envelope','envelope_goal','life_goal','monthly_allocation','payee','budget_template','budget_template_line',
  'transaction','transaction_line','transfer','ledger_account','ledger_period_lock','journal','journal_line','agent_view'))
 THEN RAISE EXCEPTION 'empty extract or unsupported table'; END IF;
 IF EXISTS (SELECT 1 FROM pg_temp.source_rows WHERE data->>'id' IS NULL OR jsonb_typeof(data)<>'object')
 OR EXISTS (SELECT 1 FROM pg_temp.source_rows GROUP BY kind,(data->>'id')::uuid HAVING count(*)>1)
 THEN RAISE EXCEPTION 'invalid or duplicate source identity'; END IF;
 IF EXISTS (SELECT 1 FROM pg_temp.source_rows CROSS JOIN LATERAL jsonb_each(data) f
   WHERE f.key LIKE '%Minor' AND f.value<>'null'::jsonb AND
   (jsonb_typeof(f.value)<>'number' OR f.value::text !~ '^-?[0-9]+$' OR abs(f.value::text::numeric)>9007199254740991))
 THEN RAISE EXCEPTION 'unsafe minor units'; END IF;
 IF EXISTS (SELECT 1 FROM pg_temp.source_rows WHERE kind='monthly_allocation' AND
    (data->>'envelopeId' IS NULL OR data->>'allocatedMinor' IS NULL OR (data->>'allocatedMinor')::bigint=0
     OR data->>'month' IS NULL OR (data->>'month')::int NOT BETWEEN 190001 AND 999912
     OR (data->>'month')::int%100 NOT BETWEEN 1 AND 12))
 OR EXISTS (SELECT 1 FROM pg_temp.source_rows WHERE kind='monthly_allocation' GROUP BY data->>'envelopeId',data->>'month' HAVING count(*)>1)
 OR EXISTS (SELECT 1 FROM pg_temp.source_rows WHERE kind='budget_template_line' GROUP BY data->>'templateId',data->>'envelopeId' HAVING count(*)>1)
 THEN RAISE EXCEPTION 'invalid allocation'; END IF;
 IF EXISTS (SELECT 1 FROM pg_temp.identity_map i WHERE NOT EXISTS
 (SELECT 1 FROM auth.emails e JOIN auth.accounts a ON a.id=e.account_id
  WHERE e.account_id=i.kit AND e.verified_at IS NOT NULL AND a.disabled_at IS NULL))
 THEN RAISE EXCEPTION 'mapping lacks verified active account'; END IF;
 IF EXISTS (SELECT 1 FROM pg_temp.source_rows WHERE kind='account' AND (
 data->>'balanceSource' IS DISTINCT FROM 'transactions' OR data->>'plaidConnectionId' IS NOT NULL))
 THEN RAISE EXCEPTION 'valuation or linked bank needs separate migration'; END IF;
END $$;

INSERT INTO books(id,owner_id,details)
 SELECT (data->>'id')::uuid,i.kit,(data||jsonb_build_object('ownerId',i.kit))::text
 FROM pg_temp.source_rows s LEFT JOIN pg_temp.identity_map i ON i.legacy=(data->>'ownerId')::uuid
 WHERE kind='entity';

INSERT INTO memberships(id,book_id,account_id,role)
 SELECT (data->>'id')::uuid,(data->>'entityId')::uuid,i.kit,
 CASE WHEN data->>'role' IN ('admin','editor','accountant','viewer') THEN data->>'role' END
 FROM pg_temp.source_rows s LEFT JOIN pg_temp.identity_map i ON i.legacy=(data->>'userId')::uuid
 WHERE kind='entity_member';

INSERT INTO entries(id,book_id,kind,payload)
 SELECT (data->>'id')::uuid,(data->>'entityId')::uuid,
 CASE kind WHEN 'ledger_account' THEN 'chart' WHEN 'ledger_period_lock' THEN 'lock'
 WHEN 'life_goal' THEN 'lifeGoal' WHEN 'agent_view' THEN 'view' WHEN 'envelope_goal' THEN 'envelopeGoal'
 WHEN 'budget_template' THEN 'template' WHEN 'monthly_allocation' THEN 'allocation' ELSE kind END,
 (CASE kind
 WHEN 'life_goal' THEN (data-'answersJson')||jsonb_build_object('answers',(data->>'answersJson')::jsonb)
 WHEN 'account' THEN data||'{"__className__":"Account"}'
 WHEN 'payee' THEN data||'{"__className__":"Payee"}'
 WHEN 'agent_view' THEN data||jsonb_build_object('userId',(SELECT kit FROM pg_temp.identity_map WHERE legacy=(data->>'userId')::uuid))
 WHEN 'budget_template' THEN data||jsonb_build_object('lines',coalesce((SELECT jsonb_agg(l.data ORDER BY l.data->>'envelopeId')
 FROM pg_temp.source_rows l WHERE l.kind='budget_template_line' AND l.data->>'templateId'=s.data->>'id'),'[]'::jsonb))
 WHEN 'journal' THEN data||jsonb_build_object('lines',(SELECT jsonb_agg(l.data ORDER BY (l.data->>'lineNumber')::int)
 FROM pg_temp.source_rows l WHERE l.kind='journal_line' AND l.data->>'journalId'=s.data->>'id'))
 WHEN 'transaction' THEN data||jsonb_build_object(
 'transferId',(SELECT x.data->>'id' FROM pg_temp.source_rows x WHERE x.kind='transfer' AND s.data->>'id' IN (x.data->>'fromTransactionId',x.data->>'toTransactionId')),
 'lines',(SELECT jsonb_agg(l.data ORDER BY (l.data->>'sortOrder')::int)
 FROM pg_temp.source_rows l WHERE l.kind='transaction_line' AND l.data->>'transactionId'=s.data->>'id'))
 ELSE data END)::text
 FROM pg_temp.source_rows s WHERE kind NOT IN ('entity','entity_member','budget_template_line','journal_line','transaction_line','transfer');

CREATE TEMP VIEW staged AS SELECT id,book_id,kind,payload::jsonb v FROM entries;
DO $$
BEGIN
 IF EXISTS (SELECT 1 FROM staged WHERE kind='view' AND v->>'userId' IS NULL)
 OR EXISTS (SELECT 1 FROM memberships m JOIN books b ON m.book_id=b.id WHERE b.owner_id=m.account_id)
 THEN RAISE EXCEPTION 'ambiguous identity'; END IF;
 IF EXISTS (SELECT 1 FROM staged e CROSS JOIN LATERAL (VALUES
 ('account',e.v->>'accountId'), ('envelope',e.v->>'envelopeId'), ('category',e.v->>'categoryId'),
 ('payee',e.v->>'payeeId'),('chart',e.v->>'ledgerAccountId'),('chart',e.v->>'defaultLedgerAccountId'),
 ('journal',e.v->>'reversalOfJournalId')) f(kind,ref)
 WHERE ref IS NOT NULL AND NOT EXISTS(SELECT 1 FROM staged p WHERE p.id=ref::uuid AND p.book_id=e.book_id AND p.kind=f.kind))
 THEN RAISE EXCEPTION 'missing or cross-book parent'; END IF;
 IF EXISTS (SELECT 1 FROM staged g JOIN books b ON b.id=g.book_id WHERE g.kind='lifeGoal' AND (
   g.v->>'envelopeId' IS NULL OR jsonb_typeof(g.v->'answers') IS DISTINCT FROM 'object'
   OR coalesce((g.v->>'growthBps')::integer,-1) NOT BETWEEN 0 AND 2000
   OR coalesce((g.v->>'targetMinor')::bigint,0)<=0 OR coalesce(trim(g.v->>'title'),'')=''
   OR g.v->>'currencyCode' IS DISTINCT FROM b.details::jsonb->>'baseCurrencyCode'
   OR coalesce(g.v->>'kind','') NOT IN ('travel','invest','savingsTarget','homeForFamily','firstHome','emergencyFund','custom')
   OR coalesce(g.v->>'targetDate','') !~ '^[0-9]{4}-[0-9]{2}-[0-9]{2}(T00:00:00([.]000)?Z)?$'
   OR (g.v->>'targetDate')::date IS NULL
   OR NOT EXISTS(SELECT 1 FROM staged t WHERE t.kind='envelopeGoal' AND t.book_id=g.book_id
    AND t.v->>'envelopeId'=g.v->>'envelopeId' AND t.v->>'kind'='targetByDate'
    AND t.v->>'targetDate'=g.v->>'targetDate' AND t.v->>'amountMinor'=g.v->>'targetMinor')))
 OR EXISTS (SELECT 1 FROM staged WHERE kind IN ('lifeGoal','envelopeGoal') GROUP BY kind,v->>'envelopeId' HAVING count(*)>1)
 THEN RAISE EXCEPTION 'invalid goal or target mismatch'; END IF;
 IF EXISTS (SELECT 1 FROM pg_temp.source_rows s WHERE kind='budget_template_line' AND
   (data->>'allocatedMinor' IS NULL OR NOT EXISTS (SELECT 1 FROM staged t JOIN staged e ON e.book_id=t.book_id
   WHERE t.kind='template' AND t.id=(s.data->>'templateId')::uuid AND e.kind='envelope' AND e.id=(s.data->>'envelopeId')::uuid)))
 THEN RAISE EXCEPTION 'orphan or cross-book template line'; END IF;
 IF EXISTS (SELECT 1 FROM pg_temp.source_rows s LEFT JOIN staged p ON p.kind=split_part(s.kind,'_',1)
 AND p.id=coalesce(data->>'transactionId',data->>'journalId')::uuid
 WHERE s.kind IN ('transaction_line','journal_line') AND (p.id IS NULL OR
 (s.kind='transaction_line' AND (data->>'amountMinor' IS NULL OR data->>'baseAmountMinor' IS NULL)) OR
 (s.kind='journal_line' AND (data->>'baseDebitMinor' IS NULL OR data->>'baseCreditMinor' IS NULL
  OR (data->>'baseDebitMinor')::bigint<0 OR (data->>'baseCreditMinor')::bigint<0
  OR ((data->>'baseDebitMinor')::bigint=0)=((data->>'baseCreditMinor')::bigint=0))) OR
 (data->>'envelopeId' IS NOT NULL AND NOT EXISTS (SELECT 1 FROM staged WHERE id=(data->>'envelopeId')::uuid AND kind='envelope' AND book_id=p.book_id)) OR
 ((data->>'ledgerAccountId' IS NOT NULL OR s.kind='journal_line') AND NOT EXISTS (SELECT 1 FROM staged WHERE id=(data->>'ledgerAccountId')::uuid AND kind='chart' AND book_id=p.book_id))))
 THEN RAISE EXCEPTION 'orphan or cross-book split'; END IF;
 IF EXISTS (SELECT 1 FROM pg_temp.source_rows t WHERE kind='transfer' AND
 (SELECT count(*)=2 AND count(DISTINCT book_id)=1 FROM staged WHERE kind='transaction' AND v->>'transferId'=t.data->>'id') IS NOT TRUE)
 THEN RAISE EXCEPTION 'missing or cross-book transfer leg'; END IF;
 IF EXISTS (SELECT 1 FROM staged t WHERE kind='transaction' AND (
 (v->>'amountMinor') IS NULL OR (v->>'baseAmountMinor') IS NULL OR (v->>'accountId') IS NULL OR jsonb_typeof(v->'lines') IS DISTINCT FROM 'array' OR
 (v->>'amountMinor')::bigint IS DISTINCT FROM (SELECT sum((l->>'amountMinor')::bigint) FROM jsonb_array_elements(v->'lines') l) OR
 (v->>'baseAmountMinor')::bigint IS DISTINCT FROM (SELECT sum((l->>'baseAmountMinor')::bigint) FROM jsonb_array_elements(v->'lines') l)))
 THEN RAISE EXCEPTION 'split totals differ'; END IF;
 IF EXISTS (SELECT 1 FROM staged a WHERE kind='account' AND
 (v->>'balanceMinor')::bigint IS DISTINCT FROM (SELECT coalesce(sum((t.v->>'amountMinor')::bigint),0)
 FROM staged t WHERE t.kind='transaction' AND t.v->>'accountId'=a.id::text))
 THEN RAISE EXCEPTION 'register does not reconcile'; END IF;
 IF EXISTS (SELECT 1 FROM staged WHERE kind='journal' AND (jsonb_typeof(v->'lines') IS DISTINCT FROM 'array'
 OR (SELECT sum((l->>'baseDebitMinor')::bigint-(l->>'baseCreditMinor')::bigint) FROM jsonb_array_elements(v->'lines') l) IS DISTINCT FROM 0))
 THEN RAISE EXCEPTION 'journal does not balance'; END IF;
END $$;
DROP VIEW pg_temp.staged;
COMMIT;
