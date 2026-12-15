-- leptoskit: irreversible
-- Never drop the native database to roll back a release.
DO $$ BEGIN RAISE EXCEPTION 'preserve the source and restore to a separate database'; END $$;
