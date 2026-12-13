-- Test fixture only. pg_temp.validated must come back from an independent
-- forward conversion of the entire candidate in a second empty database.
BEGIN;
SET LOCAL TIME ZONE 'UTC';
SET LOCAL datestyle='ISO, YMD';
LOCK TABLE books,memberships,entries,personal_records,book_files,daily_rates,institutions,institution_locations IN SHARE MODE;
DO $$
DECLARE r record; assignments text; changed boolean;
BEGIN
 IF current_database() !~ '^synthetic_cutover_[0-9a-f]{32}$' OR current_user<>'synthetic'
 THEN RAISE EXCEPTION 'use a new synthetic database'; END IF;
 PERFORM pg_temp.verify_manifest();
 PERFORM pg_temp.check_target();
 PERFORM pg_temp.check_originals();
 IF EXISTS ((TABLE pg_temp.frozen_kit EXCEPT ALL TABLE pg_temp.current_kit)
    UNION ALL (TABLE pg_temp.current_kit EXCEPT ALL TABLE pg_temp.frozen_kit))
 THEN RAISE EXCEPTION 'Kit changed since freeze'; END IF;
 IF EXISTS ((TABLE pg_temp.candidate EXCEPT ALL TABLE pg_temp.validated)
    UNION ALL (TABLE pg_temp.validated EXCEPT ALL TABLE pg_temp.candidate))
 THEN RAISE EXCEPTION 'candidate differs from verified re-import'; END IF;
 IF EXISTS (SELECT FROM pg_temp.inventory FULL JOIN
    (SELECT relname::text kind FROM pg_class
     WHERE relnamespace='recovery_copy'::regnamespace AND relkind IN ('r','p','f','m','v')) a
    ON inventory.kind=a.kind WHERE a.kind IS NULL OR inventory.kind IS NULL)
 THEN RAISE EXCEPTION 'restored table inventory mismatch'; END IF;

 -- No change to an independently edited copy, even on a different row.
 FOR r IN SELECT * FROM pg_temp.inventory ORDER BY kind LOOP
   EXECUTE format('LOCK TABLE recovery_copy.%I IN ACCESS EXCLUSIVE MODE',r.kind);
   IF r.target IS NULL THEN
     EXECUTE format('SELECT EXISTS (SELECT FROM recovery_copy.%I)',r.kind) INTO changed;
   ELSE
     EXECUTE format($q$
      SELECT EXISTS (
       (SELECT pg_temp.canonical($1,to_jsonb(t)) FROM recovery_copy.%I t
        EXCEPT ALL SELECT data FROM pg_temp.source_rows WHERE kind=$1)
       UNION ALL
       (SELECT data FROM pg_temp.source_rows WHERE kind=$1
        EXCEPT ALL SELECT pg_temp.canonical($1,to_jsonb(t)) FROM recovery_copy.%I t))
     $q$,r.kind,r.kind) INTO changed USING r.kind;
   END IF;
   IF changed THEN RAISE EXCEPTION 'restored copy diverged in %',r.kind; END IF;
 END LOOP;

 -- Children first for deletes. Parents first for inserts and updates.
 FOR r IN SELECT kind FROM pg_temp.inventory WHERE target IS NOT NULL
    ORDER BY array_position(ARRAY['document_link','transaction_line','transaction','monthly_allocation','envelope','category','account'],kind)
 LOOP
   EXECUTE format('DELETE FROM recovery_copy.%I t USING pg_temp.changes c
     WHERE c.kind=$1 AND c.after_row IS NULL AND t.id=c.id::uuid',r.kind) USING r.kind;
 END LOOP;
 FOR r IN SELECT kind FROM pg_temp.inventory WHERE kind IN (SELECT kind FROM pg_temp.changes WHERE after_row IS NOT NULL)
    ORDER BY array_position(ARRAY['account','category','envelope','monthly_allocation','transaction','transaction_line','document_link'],kind)
 LOOP
   SELECT string_agg(format('%I=excluded.%I',field,field),', ') INTO assignments
     FROM pg_temp.field_spec WHERE kind=r.kind AND field<>'id';
   EXECUTE format($q$
    INSERT INTO recovery_copy.%I
    SELECT d.* FROM pg_temp.changes c CROSS JOIN LATERAL
       jsonb_populate_record(NULL::recovery_copy.%I,c.after_row) d
    WHERE c.kind=$1 AND c.after_row IS NOT NULL ON CONFLICT(id) DO UPDATE SET %s
   $q$,r.kind,r.kind,assignments) USING r.kind;
 END LOOP;

 PERFORM pg_temp.restore_spelling();
 -- Read the resulting physical tables back before allowing commit.
 CREATE TEMP TABLE replayed(kind text,data jsonb) ON COMMIT DROP;
 FOR r IN SELECT * FROM pg_temp.inventory WHERE target IS NOT NULL LOOP
   EXECUTE format('INSERT INTO pg_temp.replayed SELECT $1,pg_temp.canonical($1,to_jsonb(t))
                   FROM recovery_copy.%I t',r.kind) USING r.kind;
 END LOOP;
 IF EXISTS ((TABLE pg_temp.candidate EXCEPT ALL TABLE pg_temp.replayed)
    UNION ALL (TABLE pg_temp.replayed EXCEPT ALL TABLE pg_temp.candidate))
 THEN RAISE EXCEPTION 'replay did not reconcile'; END IF;
END $$;
COMMIT;
