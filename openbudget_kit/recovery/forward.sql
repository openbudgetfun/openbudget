-- Run in an isolated, freshly migrated target as one transaction.
-- Load inventory.sql and projection.sql and the independently sealed inputs first.
-- No credentials, hashes, provider settings, auth tables or sessions are inputs.
BEGIN;
SET LOCAL TIME ZONE 'UTC';
SET LOCAL datestyle='ISO, YMD';
LOCK TABLE books, entries, memberships, personal_records, book_files, file_grants, daily_rates, institutions, institution_locations IN ACCESS EXCLUSIVE MODE;
LOCK TABLE auth.accounts, auth.emails IN SHARE MODE;

DO $$
BEGIN
 IF current_database() !~ '^synthetic_cutover_[0-9a-f]{32}$' OR current_user<>'synthetic'
 THEN RAISE EXCEPTION 'use a new synthetic database'; END IF;
 IF EXISTS (SELECT 1 FROM books UNION ALL SELECT 1 FROM entries UNION ALL SELECT 1 FROM memberships UNION ALL SELECT 1 FROM book_files UNION ALL SELECT 1 FROM personal_records UNION ALL SELECT 1 FROM file_grants
    UNION ALL SELECT 1 FROM daily_rates UNION ALL SELECT 1 FROM institutions UNION ALL SELECT 1 FROM institution_locations)
 THEN RAISE EXCEPTION 'target is not empty'; END IF;
 PERFORM pg_temp.verify_manifest();
 IF NOT EXISTS (SELECT FROM pg_temp.source_rows WHERE kind='entity')
 THEN RAISE EXCEPTION 'empty extract or unsupported table'; END IF;
 IF EXISTS (SELECT 1 FROM pg_temp.source_rows WHERE data->>'id' IS NULL OR jsonb_typeof(data)<>'object')
 OR EXISTS (SELECT 1 FROM pg_temp.source_rows GROUP BY kind,(data->>'id')::uuid HAVING count(*)>1)
 THEN RAISE EXCEPTION 'invalid or duplicate source identity'; END IF;
 IF EXISTS (SELECT 1 FROM pg_temp.source_rows CROSS JOIN LATERAL jsonb_each(data) f
   WHERE f.key LIKE '%Minor' AND f.value<>'null'::jsonb AND
   (jsonb_typeof(f.value)<>'number' OR f.value::text !~ '^-?[0-9]+$' OR abs(f.value::text::numeric)>9007199254740991))
 THEN RAISE EXCEPTION 'unsafe minor units'; END IF;
 IF EXISTS (SELECT FROM pg_temp.source_rows WHERE data IS DISTINCT FROM pg_temp.canonical(kind,data))
 THEN RAISE EXCEPTION 'noncanonical source row'; END IF;
 IF EXISTS (SELECT FROM pg_temp.source_rows s CROSS JOIN LATERAL
   (VALUES(data->>'userId'),(data->>'ownerId'),(data->>'postedBy'),(data->>'setBy'),(data->>'invitedById'),(data->>'actorId')) actor(ref)
   WHERE ref IS NOT NULL AND NOT EXISTS (SELECT FROM pg_temp.identity_map WHERE legacy=ref::uuid))
 THEN RAISE EXCEPTION 'unmapped identity'; END IF;
 IF EXISTS (SELECT FROM pg_temp.source_rows s WHERE
   (kind='entity' AND data->>'linkedPersonalEntityId' IS NOT NULL)
   OR (kind='transaction' AND (data->>'kind' NOT IN ('standard','openingBalance','balanceAdjustment')
       OR data->>'status' NOT IN ('cleared','uncleared','reconciled') OR (data->>'revision')::bigint<0))
   OR (kind='recurring_transaction' AND (data->>'frequency' NOT IN ('daily','weekly','biweekly','monthly','yearly')
     OR (data->>'amountMinor')::bigint=0))
   OR (kind='life_preference' AND ((data->>'importance')::int NOT BETWEEN 0 AND 5 OR data->>'questionKey' LIKE 'work.sector:%'))
   OR (kind='agent_view' AND (data->>'entityId' IS NULL OR jsonb_typeof((data->>'dataJson')::jsonb)<>'object'))
   OR (kind='agent_message' AND (data->>'role' NOT IN ('user','assistant') OR data->>'toolCallsJson' IS NOT NULL
       OR data->>'toolCallId' IS NOT NULL OR NOT EXISTS(SELECT FROM pg_temp.source_rows c
       WHERE c.kind='agent_conversation' AND c.data->>'id'=s.data->>'conversationId'))))
 THEN RAISE EXCEPTION 'unsupported row variant or orphan message'; END IF;
 IF EXISTS (SELECT FROM pg_temp.source_rows WHERE kind='ledger_period_lock' GROUP BY data->>'entityId' HAVING count(*)>1)
 OR EXISTS (SELECT FROM pg_temp.source_rows WHERE kind='life_preference' AND data->>'questionKey' IS NOT NULL
    GROUP BY data->>'entityId',data->>'questionKey' HAVING count(*)>1)
 OR EXISTS (SELECT FROM pg_temp.source_rows WHERE kind='journal_line'
    GROUP BY data->>'journalId',data->>'lineNumber' HAVING count(*)>1)
 OR EXISTS (SELECT FROM pg_temp.source_rows WHERE kind='transaction_line'
    GROUP BY data->>'transactionId',data->>'sortOrder' HAVING count(*)>1)
 THEN RAISE EXCEPTION 'ambiguous ordering or duplicate logical record'; END IF;
 IF EXISTS (SELECT 1 FROM pg_temp.source_rows WHERE kind='monthly_allocation' AND
    (data->>'envelopeId' IS NULL OR data->>'allocatedMinor' IS NULL OR (data->>'allocatedMinor')::bigint=0
     OR data->>'month' IS NULL OR (data->>'month')::int NOT BETWEEN 190001 AND 999912
     OR (data->>'month')::int%100 NOT BETWEEN 1 AND 12))
 OR EXISTS (SELECT 1 FROM pg_temp.source_rows WHERE kind='monthly_allocation' GROUP BY data->>'envelopeId',data->>'month' HAVING count(*)>1)
 OR EXISTS (SELECT 1 FROM pg_temp.source_rows WHERE kind='budget_template_line' GROUP BY data->>'templateId',data->>'envelopeId' HAVING count(*)>1)
 THEN RAISE EXCEPTION 'invalid allocation'; END IF;
 IF EXISTS (SELECT 1 FROM pg_temp.identity_map i WHERE NOT EXISTS
 (SELECT 1 FROM auth.emails e JOIN auth.accounts a ON a.id=e.account_id
  WHERE e.account_id=i.kit AND e.verified_at IS NOT NULL AND a.disabled_at IS NULL
    AND (a.locked_until IS NULL OR a.locked_until<=now())))
 THEN RAISE EXCEPTION 'mapping lacks verified active account'; END IF;
 IF EXISTS (SELECT 1 FROM pg_temp.source_rows WHERE kind='account' AND (
 data->>'balanceSource' NOT IN ('transactions','valuations') OR (data->>'balanceSource'='valuations'
 AND ((data->>'onBudget')::boolean OR data->>'ledgerAccountId' IS NOT NULL OR data->>'reconciledThroughDate' IS NOT NULL)) OR data->>'plaidConnectionId' IS NOT NULL OR data->>'plaidAccountId' IS NOT NULL))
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
 (SELECT target FROM pg_temp.inventory WHERE kind=s.kind),
 (CASE kind
 WHEN 'audit_event' THEN data||jsonb_build_object('actorId',(SELECT kit FROM identity_map WHERE legacy=(data->>'actorId')::uuid))
 WHEN 'data_import' THEN data||jsonb_build_object('userId',(SELECT kit FROM identity_map WHERE legacy=(data->>'userId')::uuid))
 WHEN 'wallet' THEN (data-ARRAY['address','descriptorCiphertext','descriptorNonce','scanNetworks','lastSignature','lastSyncError'])
 ||jsonb_build_object('archived',true,
 'holdings',coalesce((SELECT jsonb_agg(h.data ORDER BY h.data->>'id') FROM source_rows h
    WHERE h.kind='wallet_holding' AND h.data->>'walletId'=s.data->>'id'),'[]'),
 'transactions',coalesce((SELECT jsonb_agg(t.data-'rawJson' ORDER BY t.data->>'id') FROM source_rows t
    WHERE t.kind='wallet_transaction' AND t.data->>'walletId'=s.data->>'id'),'[]'))
 WHEN 'agent_proposal' THEN data||jsonb_build_object('userId',(SELECT kit FROM identity_map WHERE legacy=(data->>'userId')::uuid))
 WHEN 'invoice' THEN data||jsonb_build_object(
 'lines',coalesce((SELECT jsonb_agg(l.data ORDER BY (l.data->>'position')::bigint)
  FROM source_rows l WHERE l.kind='invoice_line' AND l.data->>'invoiceId'=s.data->>'id'),'[]'),
 'payments',coalesce((SELECT jsonb_agg(l.data ORDER BY (l.data->>'paidOn')::date,l.data->>'id')
  FROM source_rows l WHERE l.kind='invoice_payment' AND l.data->>'invoiceId'=s.data->>'id'),'[]'),
 'deliveries',coalesce((SELECT jsonb_agg(l.data ORDER BY (l.data->>'createdAt')::timestamptz,l.data->>'id')
  FROM source_rows l WHERE l.kind='invoice_delivery' AND l.data->>'invoiceId'=s.data->>'id'),'[]'))
 WHEN 'agent_conversation' THEN data||jsonb_build_object(
 'userId',(SELECT kit FROM pg_temp.identity_map WHERE legacy=(data->>'userId')::uuid),
 'messages',coalesce((SELECT jsonb_agg(l.data ORDER BY (l.data->>'createdAt')::timestamptz,l.data->>'id')
 FROM pg_temp.source_rows l WHERE l.kind='agent_message' AND l.data->>'conversationId'=s.data->>'id'),'[]'::jsonb))
 WHEN 'life_preference' THEN data||jsonb_build_object('yes',(data->>'importance')::int>=3)
 WHEN 'ledger_period_lock' THEN data||jsonb_build_object('setBy',(SELECT kit FROM pg_temp.identity_map WHERE legacy=(data->>'setBy')::uuid))
 WHEN 'life_goal' THEN (data-'answersJson')||jsonb_build_object('answers',(data->>'answersJson')::jsonb)
 WHEN 'account' THEN data||'{"__className__":"Account"}'
 WHEN 'payee' THEN data||'{"__className__":"Payee"}'
 WHEN 'project_draft' THEN data||jsonb_build_object('userId',(SELECT kit FROM pg_temp.identity_map WHERE legacy=(data->>'userId')::uuid))
 WHEN 'agent_view' THEN data||jsonb_build_object('userId',(SELECT kit FROM pg_temp.identity_map WHERE legacy=(data->>'userId')::uuid))
 WHEN 'budget_template' THEN data||jsonb_build_object('lines',coalesce((SELECT jsonb_agg(l.data ORDER BY l.data->>'envelopeId')
 FROM pg_temp.source_rows l WHERE l.kind='budget_template_line' AND l.data->>'templateId'=s.data->>'id'),'[]'::jsonb))
 WHEN 'journal' THEN data||jsonb_build_object(
 'postedBy',(SELECT kit FROM pg_temp.identity_map WHERE legacy=(data->>'postedBy')::uuid),
 'baseTotalMinor',(SELECT sum((l.data->>'baseDebitMinor')::bigint) FROM pg_temp.source_rows l
 WHERE l.kind='journal_line' AND l.data->>'journalId'=s.data->>'id'),
 'lines',(SELECT jsonb_agg(l.data ORDER BY (l.data->>'lineNumber')::int)
 FROM pg_temp.source_rows l WHERE l.kind='journal_line' AND l.data->>'journalId'=s.data->>'id'))
 WHEN 'transaction' THEN data||jsonb_build_object(
 'transferId',(SELECT x.data->>'id' FROM pg_temp.source_rows x WHERE x.kind='transfer' AND s.data->>'id' IN (x.data->>'fromTransactionId',x.data->>'toTransactionId')),
 'lines',(SELECT jsonb_agg(l.data ORDER BY (l.data->>'sortOrder')::int)
 FROM pg_temp.source_rows l WHERE l.kind='transaction_line' AND l.data->>'transactionId'=s.data->>'id'))
 ELSE data END)::text
 FROM pg_temp.source_rows s WHERE kind NOT IN ('entity','entity_member','agent_message','budget_template_line','journal_line','transaction_line','transfer',
 'invoice_line','invoice_payment','invoice_delivery','user_settings','account_valuation','fx_rate','institution','institution_location','agent_usage_record','wallet_holding','wallet_transaction');

INSERT INTO daily_rates(id,code,day,payload)
 SELECT (data->>'id')::uuid,data->>'currencyCode',left(data->>'rateDate',10),data::text FROM source_rows WHERE kind='fx_rate';
INSERT INTO institutions(id,slug,payload)
 SELECT (data->>'id')::uuid,data->>'slug',data::text FROM source_rows WHERE kind='institution';
INSERT INTO institution_locations(id,institution_id,code,payload)
 SELECT (data->>'id')::uuid,(data->>'institutionId')::uuid,data->>'locationCode',data::text
 FROM source_rows WHERE kind='institution_location';

INSERT INTO personal_records(id,account_id,kind,payload)
 SELECT (data->>'id')::uuid,i.kit,CASE WHEN s.kind='user_settings' THEN 'settings' ELSE 'usageHistory' END,(data||jsonb_build_object('userId',i.kit))::text
 FROM source_rows s JOIN identity_map i ON i.legacy=(data->>'userId')::uuid WHERE s.kind IN ('user_settings','agent_usage_record');
INSERT INTO entries(id,book_id,kind,payload)
 SELECT (s.data->>'id')::uuid,a.book_id,'valuation',(s.data||jsonb_build_object('entityId',a.book_id))::text
 FROM source_rows s JOIN entries a ON a.kind='account' AND a.id=(s.data->>'accountId')::uuid
 WHERE s.kind='account_valuation';

INSERT INTO book_files(id,book_id,digest,content)
 SELECT id,book_id,encode(sha256(content),'hex'),content FROM receipt_paths JOIN source_files USING(path);

CREATE TEMP VIEW staged AS SELECT id,book_id,kind,payload::jsonb v FROM entries;
DO $$
BEGIN
 IF EXISTS (SELECT 1 FROM staged WHERE kind='view' AND v->>'userId' IS NULL)
 OR EXISTS (SELECT 1 FROM memberships m JOIN books b ON m.book_id=b.id WHERE b.owner_id=m.account_id)
 THEN RAISE EXCEPTION 'ambiguous identity'; END IF;
 IF EXISTS (SELECT 1 FROM staged e CROSS JOIN LATERAL (VALUES
 ('account',e.v->>'accountId'), ('envelope',e.v->>'envelopeId'), ('category',e.v->>'categoryId'),
 ('payee',e.v->>'payeeId'),('chart',e.v->>'ledgerAccountId'),('chart',e.v->>'defaultLedgerAccountId'),
 ('transaction',e.v->>'sourceTransactionId'),('recurringTransaction',e.v->>'recurringTransactionId'),
 ('journal',e.v->>'reversalOfJournalId')) f(kind,ref)
 WHERE ref IS NOT NULL AND NOT EXISTS(SELECT 1 FROM staged p WHERE p.id=ref::uuid AND p.book_id=e.book_id AND p.kind=f.kind))
 THEN RAISE EXCEPTION 'missing or cross-book parent'; END IF;
 IF EXISTS (SELECT FROM staged e JOIN books b ON b.id=e.book_id
   WHERE e.kind IN ('conversation','view','project','import','proposal') AND b.owner_id<>(e.v->>'userId')::uuid AND NOT EXISTS(
   SELECT FROM memberships m WHERE m.book_id=b.id AND m.account_id=(e.v->>'userId')::uuid))
 THEN RAISE EXCEPTION 'private record outside owner membership'; END IF;
 IF EXISTS (SELECT FROM staged e JOIN books b ON b.id=e.book_id WHERE e.kind='project'
   AND ((e.v->>'revision')::bigint<1 OR length(e.v->>'planJson')>65536
     OR (e.v->>'planJson')::jsonb->>'currency' IS DISTINCT FROM b.details::jsonb->>'baseCurrencyCode'
     OR (e.v->>'planJson')::jsonb->>'title' IS DISTINCT FROM e.v->>'title'
     OR jsonb_typeof((e.v->>'planJson')::jsonb->'flows') IS DISTINCT FROM 'array'
     OR jsonb_array_length((e.v->>'planJson')::jsonb->'flows') NOT BETWEEN 1 AND 60))
 THEN RAISE EXCEPTION 'invalid project snapshot'; END IF;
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
  OR (data->>'debitMinor')::bigint<0 OR (data->>'creditMinor')::bigint<0
  OR ((data->>'debitMinor')::bigint=0)<>((data->>'baseDebitMinor')::bigint=0)
  OR ((data->>'creditMinor')::bigint=0)<>((data->>'baseCreditMinor')::bigint=0)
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
 IF EXISTS (SELECT 1 FROM staged a WHERE kind='account' AND v->>'balanceSource'='transactions' AND
 (v->>'balanceMinor')::bigint IS DISTINCT FROM (SELECT coalesce(sum((t.v->>'amountMinor')::bigint),0)
 FROM staged t WHERE t.kind='transaction' AND t.v->>'accountId'=a.id::text))
 THEN RAISE EXCEPTION 'register does not reconcile'; END IF;
 IF EXISTS (SELECT 1 FROM staged WHERE kind='journal' AND ((v->>'baseTotalMinor')::numeric>9007199254740991 OR jsonb_typeof(v->'lines') IS DISTINCT FROM 'array'
 OR (SELECT sum((l->>'baseDebitMinor')::bigint-(l->>'baseCreditMinor')::bigint) FROM jsonb_array_elements(v->'lines') l) IS DISTINCT FROM 0))
 THEN RAISE EXCEPTION 'journal does not balance'; END IF;
 PERFORM pg_temp.check_target();
 IF EXISTS ((SELECT * FROM pg_temp.reconstructed EXCEPT ALL SELECT * FROM pg_temp.source_rows)
     UNION ALL (SELECT * FROM pg_temp.source_rows EXCEPT ALL SELECT * FROM pg_temp.reconstructed))
 THEN RAISE EXCEPTION 'forward projection lost or changed source records'; END IF;
END $$;
DROP VIEW pg_temp.staged;
COMMIT;
