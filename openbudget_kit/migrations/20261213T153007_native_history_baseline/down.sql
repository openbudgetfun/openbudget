-- leptoskit: irreversible
-- Removing this baseline would destroy users and financial history.
-- Restore into a separate empty target and reconcile before switching.
DO $$ BEGIN RAISE EXCEPTION 'preserve the native database and restore separately'; END $$;
