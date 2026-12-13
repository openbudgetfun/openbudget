DO $$
BEGIN
 IF (SELECT count(*) FROM books)<>1 OR (SELECT count(*) FROM entries)<>8
 OR (SELECT (payload::jsonb->>'targetMinor')::integer FROM entries WHERE kind='lifeGoal') IS DISTINCT FROM 15000
 OR (SELECT (payload::jsonb->'lines'->0->>'allocatedMinor')::integer FROM entries WHERE kind='template') IS DISTINCT FROM 5000
 OR (SELECT owner_id FROM books)<>'10000000-0000-4000-8000-000000000001'
 OR NOT EXISTS(SELECT 1 FROM memberships WHERE role='viewer' AND account_id='10000000-0000-4000-8000-000000000002')
 OR (SELECT (payload::jsonb->'lines'->0->>'amountMinor')::integer FROM entries WHERE kind='transaction') IS DISTINCT FROM 12345
 OR (SELECT (payload::jsonb->>'allocatedMinor')::integer FROM entries WHERE kind='allocation') IS DISTINCT FROM 5000
 THEN RAISE EXCEPTION 'fixture did not survive'; END IF;
END $$;
