-- Freeze the domain after writes stop. Keep the original sidecar and the
-- exact Kit rows, including precision not representable by legacy timestamps.
BEGIN ISOLATION LEVEL REPEATABLE READ;
SET LOCAL TIME ZONE 'UTC';
SET LOCAL datestyle='ISO, YMD';
LOCK TABLE books,memberships,entries,personal_records,book_files,daily_rates,institutions,institution_locations IN SHARE MODE;
SELECT pg_temp.verify_manifest();
SELECT pg_temp.check_target();

CREATE TEMP VIEW current_kit AS
 SELECT 'books' AS relation,id,to_jsonb(b) AS record FROM books b
 UNION ALL SELECT 'memberships',id,to_jsonb(m) FROM memberships m
 UNION ALL SELECT 'entries',id,to_jsonb(e) FROM entries e
 UNION ALL SELECT 'personal_records',id,to_jsonb(p) FROM personal_records p
 UNION ALL SELECT 'daily_rates',id,to_jsonb(r) FROM daily_rates r
 UNION ALL SELECT 'institutions',id,to_jsonb(b) FROM institutions b
 UNION ALL SELECT 'institution_locations',id,to_jsonb(l) FROM institution_locations l
 UNION ALL SELECT 'book_files',id,to_jsonb(f) FROM book_files f;
CREATE TEMP TABLE frozen_kit AS TABLE pg_temp.current_kit;
CREATE TEMP TABLE candidate AS
 SELECT kind,pg_temp.canonical(kind,data) AS data FROM pg_temp.reconstructed;
CREATE UNIQUE INDEX ON candidate(kind,(data->>'id'));
CREATE TEMP VIEW changes AS
 SELECT coalesce(a.kind,b.kind) AS kind,coalesce(a.data,b.data)->>'id' AS id,
        a.data AS before_row,b.data AS after_row
 FROM pg_temp.source_rows a FULL JOIN pg_temp.candidate b
 ON a.kind=b.kind AND a.data->>'id'=b.data->>'id'
 WHERE a.data IS DISTINCT FROM b.data;

DO $$
BEGIN
 IF EXISTS (SELECT FROM pg_temp.changes WHERE kind NOT IN
     ('account','category','envelope','monthly_allocation','transaction','transaction_line','project_draft',
      'receipt_attachment','document_link','ledger_period_lock','audit_event','account_valuation','user_settings')
   OR (kind='account_valuation' AND (before_row IS NOT NULL OR after_row->>'source'<>'manual'))
   OR (kind='user_settings' AND (before_row-ARRAY['reportingCurrencyCode','updatedAt'])
                   IS DISTINCT FROM (after_row-ARRAY['reportingCurrencyCode','updatedAt']))
   OR (kind='receipt_attachment' AND (before_row-'title') IS DISTINCT FROM (after_row-'title'))
   OR (kind='document_link' AND before_row IS NOT NULL AND after_row IS NOT NULL)
   OR (kind='audit_event' AND (before_row IS NOT NULL OR after_row->>'action'<>'lockSet'
       OR NOT EXISTS (SELECT FROM changes l WHERE l.kind='ledger_period_lock'
           AND l.id=changes.after_row->>'subjectId' AND l.after_row->>'setBy'=changes.after_row->>'actorId'
           AND (l.after_row->>'lockDate')::date=((changes.after_row->>'payloadJson')::jsonb->>'lockDate')::date)))
   OR (kind='ledger_period_lock' AND (after_row IS NULL OR before_row IS NULL
       OR (after_row->>'lockDate')::date <= (before_row->>'lockDate')::date
       OR (SELECT count(*) FROM changes a WHERE a.kind='audit_event' AND a.after_row->>'subjectId'=changes.id)<>1))
   OR (kind='project_draft' AND (after_row IS NULL OR (before_row IS NOT NULL AND (
       before_row->>'userId' IS DISTINCT FROM after_row->>'userId'
       OR (before_row->>'revision')::bigint >= (after_row->>'revision')::bigint))))
   OR (kind='account' AND (before_row-ARRAY['balanceMinor','updatedAt'])
                  IS DISTINCT FROM (after_row-ARRAY['balanceMinor','updatedAt']))
   OR (before_row IS NOT NULL AND after_row IS NOT NULL AND
       before_row->>'entityId' IS DISTINCT FROM after_row->>'entityId')
   OR (kind='transaction' AND (
       coalesce(before_row->>'kind','standard')<>'standard' OR coalesce(after_row->>'kind','standard')<>'standard'
       OR before_row->>'status'='reconciled' OR after_row->>'status'='reconciled'
       OR before_row->>'externalId' IS NOT NULL OR after_row->>'externalId' IS NOT NULL
       OR (before_row IS NOT NULL AND after_row IS NOT NULL
           AND (before_row->>'revision')::bigint >= (after_row->>'revision')::bigint))))
 THEN RAISE EXCEPTION 'replay contains unsupported changes'; END IF;
 IF EXISTS (
   SELECT FROM pg_temp.changes c JOIN
     (SELECT * FROM pg_temp.candidate UNION ALL SELECT * FROM pg_temp.source_rows) t
   ON t.kind='transaction' AND t.data->>'id' IN (c.id,c.before_row->>'transactionId',c.after_row->>'transactionId')
   WHERE c.kind IN ('transaction','transaction_line') AND (
     (c.kind='transaction_line' AND NOT EXISTS (SELECT FROM pg_temp.changes d
         WHERE d.kind='transaction' AND d.id=t.data->>'id'))
     OR EXISTS(SELECT FROM (TABLE pg_temp.source_rows UNION ALL TABLE pg_temp.candidate) r WHERE
       (r.kind='transfer' AND t.data->>'id' IN (r.data->>'fromTransactionId',r.data->>'toTransactionId'))
       OR (r.kind='journal' AND r.data->>'sourceTransactionId'=t.data->>'id')
       OR (r.kind='ledger_period_lock' AND r.data->>'entityId'=t.data->>'entityId'
           AND (t.data->>'date')::date <= (r.data->>'lockDate')::date))))
 THEN RAISE EXCEPTION 'locked, posted, transferred or unversioned replay'; END IF;
END $$;
COMMIT;
