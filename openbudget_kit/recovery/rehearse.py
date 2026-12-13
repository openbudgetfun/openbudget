"""Exercise the SQL against a new, disposable, loopback-only test database."""
from pathlib import Path
import argparse
import uuid
import psycopg


def run(port):
    name = "synthetic_cutover_" + uuid.uuid4().hex
    url = f"postgres://synthetic@127.0.0.1:{port}/"
    with psycopg.connect(url + "postgres", autocommit=True) as admin:
        admin.execute("CREATE DATABASE " + name)
        try:
            with psycopg.connect(url + name, autocommit=True) as db:
                for line in Path("migrations/registry.txt").read_text().splitlines():
                    if line and not line.startswith("#"):
                        db.execute((Path("migrations") / line / "migration.sql").read_text())
                db.execute(Path("recovery/synthetic.sql").read_text())
                forward = Path("recovery/forward.sql").read_text()
                check = Path("recovery/check.sql").read_text()

                def reject(message):
                    try:
                        db.execute(forward)
                    except psycopg.errors.RaiseException as exc:
                        db.execute("ROLLBACK")
                        if exc.diag.message_primary != message:
                            raise
                    else:
                        raise AssertionError("accepted invalid extract")

                db.execute("""UPDATE source_rows SET data=data||'{"balanceMinor":21}' WHERE kind='account'""")
                reject("register does not reconcile")
                assert db.execute("SELECT count(*) FROM books").fetchone() == (0,)
                db.execute("""UPDATE source_rows SET data=data||'{"balanceMinor":12345}' WHERE kind='account'""")
                db.execute("INSERT INTO source_rows VALUES ('unmapped', '{}')")
                reject("empty extract or unsupported table")
                db.execute("DELETE FROM source_rows WHERE kind='unmapped'")
                db.execute(forward)
                db.execute(check)
                reject("target is not empty")
                db.execute(check)
        finally:
            admin.execute("DROP DATABASE " + name)
    print("Verified rollback on mismatch, unknown rows, forward import and rerun refusal")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--port", required=True, type=int)
    run(parser.parse_args().port)
