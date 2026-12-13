-- Isolated, typed test doubles. No production schema, migrations or data.
-- Unsupported tables have just an id so the refusal path can be exercised.
DO $$
DECLARE r record; defs text;
BEGIN
 IF current_database() !~ '^synthetic_cutover_[0-9a-f]{32}$' OR current_user<>'synthetic'
 THEN RAISE EXCEPTION 'use a new synthetic database'; END IF;
 CREATE SCHEMA recovery_copy;
 FOR r IN SELECT * FROM inventory LOOP
   SELECT string_agg(format('%I %s%s',field,datatype,CASE WHEN optional THEN '' ELSE ' NOT NULL' END),
                     ', ' ORDER BY field) INTO defs FROM field_spec WHERE kind=r.kind;
   EXECUTE format('CREATE TABLE recovery_copy.%I (%s, PRIMARY KEY(id))',r.kind,coalesce(defs,'id uuid'));
 END LOOP;
END $$;
