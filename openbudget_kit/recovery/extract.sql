-- Only a restored, isolated copy. Keep one repeatable snapshot for the counts,
-- row hashes and data. Compare table names before selecting any payload.
BEGIN ISOLATION LEVEL REPEATABLE READ;
SET LOCAL TIME ZONE 'UTC';
SET LOCAL datestyle='ISO, YMD';
DO $$
DECLARE r record; n bigint;
BEGIN
 IF current_database() !~ '^synthetic_cutover_[0-9a-f]{32}$' OR current_user<>'synthetic'
 THEN RAISE EXCEPTION 'use a new synthetic database'; END IF;
 IF EXISTS (SELECT FROM inventory FULL JOIN
    (SELECT relname::text kind FROM pg_class
     WHERE relnamespace='recovery_copy'::regnamespace AND relkind IN ('r','p','f','m','v')) a
    ON inventory.kind=a.kind WHERE a.kind IS NULL OR inventory.kind IS NULL)
 THEN RAISE EXCEPTION 'source table inventory mismatch'; END IF;
 IF EXISTS (SELECT FROM field_spec f FULL JOIN
    (SELECT c.relname AS kind, a.attname AS field, format_type(a.atttypid,a.atttypmod) AS datatype,
            NOT a.attnotnull AS optional
     FROM pg_class c JOIN pg_attribute a ON a.attrelid=c.oid
     JOIN inventory i ON i.kind=c.relname AND i.target IS NOT NULL
     WHERE c.relnamespace='recovery_copy'::regnamespace AND a.attnum>0 AND NOT a.attisdropped) actual
    USING(kind,field)
    WHERE (actual.datatype,actual.optional) IS DISTINCT FROM (f.datatype,f.optional))
 THEN RAISE EXCEPTION 'source column inventory mismatch'; END IF;
 FOR r IN SELECT * FROM pg_temp.retention_counts() WHERE quantity>0 LOOP
   RAISE EXCEPTION 'blocked table % needs %',r.kind,r.decision;
 END LOOP;
 -- Reject custody material, active cursors and unfinished scans before
 -- copying any source records, even into the temporary archive.
 IF EXISTS (SELECT FROM recovery_copy.wallet WHERE "descriptorCiphertext" IS NOT NULL
   OR "descriptorNonce" IS NOT NULL OR address LIKE 'hd:%' OR "lastSignature" IS NOT NULL
   OR "scanNetworks" IS NOT NULL OR "syncStatus"<>'synced' OR "lastSyncedAt" IS NULL
   OR "lastSyncError" IS NOT NULL)
 THEN RAISE EXCEPTION 'wallet custody or scanner state needs reconciliation'; END IF;
 FOR r IN SELECT * FROM inventory ORDER BY kind LOOP
   EXECUTE format('SELECT count(*) FROM recovery_copy.%I',r.kind) INTO n;
   IF r.target IS NULL AND n>0 THEN
     RAISE EXCEPTION 'blocked table % needs %',r.kind,r.disposition;
   END IF;
   IF n=0 THEN
     INSERT INTO source_manifest VALUES(r.kind,0,encode(sha256(''::bytea),'hex'));
   ELSE
     EXECUTE format($q$
       INSERT INTO pg_temp.source_manifest
       SELECT $1,$2,encode(sha256(convert_to(string_agg(
         encode(sha256(convert_to(pg_temp.canonical($1,to_jsonb(v))::text,'UTF8')),'hex'),
         '' ORDER BY v.id),'UTF8')),'hex') FROM recovery_copy.%I v
     $q$,r.kind) USING r.kind,n;
     EXECUTE format('INSERT INTO pg_temp.source_rows SELECT $1,pg_temp.canonical($1,to_jsonb(v))
                     FROM recovery_copy.%I v',r.kind) USING r.kind;
   END IF;
 END LOOP;
 INSERT INTO source_files TABLE retained_objects;
 INSERT INTO source_json SELECT * FROM pg_temp.spellings();
 INSERT INTO source_manifest SELECT * FROM received_manifest WHERE kind IN ('@identity','@files','@json');
 PERFORM pg_temp.verify_manifest();
END $$;
COMMIT;
