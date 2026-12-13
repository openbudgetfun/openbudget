-- Independently expected fixture results after the first import.
DO $$
BEGIN
 IF (SELECT count(*) FROM books)<>4 OR (SELECT count(*) FROM entries)<>51
 OR (SELECT count(*) FROM inventory)<>64 OR (SELECT count(*) FROM source_rows)<>95
 OR (SELECT count(*) FROM personal_records WHERE kind='settings')<>2
 OR (SELECT count(*) FROM daily_rates)<>4 OR (SELECT count(*) FROM institutions)<>2
 OR (SELECT count(*) FROM institution_locations)<>2
 OR (SELECT count(*) FROM book_files)<>2 OR (SELECT count(*) FROM source_json)<>7
 OR (SELECT count(*) FROM personal_records WHERE kind='usageHistory')<>3
 OR (SELECT count(*) FROM entries WHERE kind='wallet')<>1
 OR EXISTS(SELECT FROM entries WHERE kind='wallet' AND (payload LIKE '%fixture-address%' OR payload LIKE '%source-only%'))
 OR (SELECT payload::jsonb->>'actorId' FROM entries WHERE kind='audit') IS DISTINCT FROM '10000000-0000-4000-8000-000000000001'
 OR (SELECT payload::jsonb->'payments'->0->>'amountMinor' FROM entries WHERE kind='invoice') IS DISTINCT FROM '3000'
 OR EXISTS (SELECT FROM inventory i JOIN source_manifest m USING(kind)
            WHERE (i.target IS NULL)<>(m.quantity=0))
 OR (SELECT (payload::jsonb->>'targetMinor')::integer FROM entries WHERE kind='lifeGoal') IS DISTINCT FROM 15000
 OR (SELECT (payload::jsonb->'lines'->0->>'allocatedMinor')::integer FROM entries WHERE kind='template') IS DISTINCT FROM 5000
 OR (SELECT owner_id FROM books WHERE details::jsonb->>'name'='Synthetic')
       IS DISTINCT FROM '10000000-0000-4000-8000-000000000001'
 OR NOT EXISTS(SELECT 1 FROM memberships WHERE role='viewer' AND account_id='10000000-0000-4000-8000-000000000002')
 OR (SELECT (payload::jsonb->'lines'->0->>'amountMinor')::integer FROM entries
     WHERE kind='transaction' AND payload::jsonb->>'kind'='openingBalance') IS DISTINCT FROM 12345
 OR (SELECT sum((payload::jsonb->>'balanceMinor')::bigint) FROM entries WHERE kind='account' AND book_id::text LIKE '2%') IS DISTINCT FROM 92345
 OR (SELECT (payload::jsonb->>'allocatedMinor')::integer FROM entries WHERE kind='allocation') IS DISTINCT FROM 5000
 OR (SELECT payload::jsonb->>'postedBy' FROM entries WHERE kind='journal' AND book_id::text NOT LIKE 'aa%') IS DISTINCT FROM '10000000-0000-4000-8000-000000000001'
 OR (SELECT payload::jsonb->>'setBy' FROM entries WHERE kind='lock') IS DISTINCT FROM '10000000-0000-4000-8000-000000000001'
 OR (SELECT (payload::jsonb->>'baseTotalMinor')::integer FROM entries WHERE kind='journal' AND book_id::text NOT LIKE 'aa%') IS DISTINCT FROM 12345
 OR (SELECT payload::jsonb->'messages'->1->>'content' FROM entries WHERE kind='conversation') IS DISTINCT FROM 'Check the plan.'
 OR (SELECT payload::jsonb->>'userId' FROM entries WHERE kind='project') IS DISTINCT FROM '10000000-0000-4000-8000-000000000001'
 OR (SELECT payload::jsonb->>'yes' FROM entries WHERE kind='preference') IS DISTINCT FROM 'true'
 THEN RAISE EXCEPTION 'fixture did not survive'; END IF;
END $$;
