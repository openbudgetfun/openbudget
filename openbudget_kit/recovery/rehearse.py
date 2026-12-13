"""Disposable loopback integration tests for the SQL conversion and failback contract."""
import argparse
from contextlib import contextmanager
import hashlib
import json
from pathlib import Path
import tempfile
import uuid

import psycopg
from psycopg import sql

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
BOOK = "20000000-0000-4000-8000-000000000001"
CASH = "40000000-0000-4000-8000-000000000001"
FOOD = "80000000-0000-4000-8000-000000000001"
UNUSED = "70000000-0000-4000-8000-000000000002"


def script(name):
    return (HERE / (name + ".sql")).read_text()


@contextmanager
def database(port):
    name = "synthetic_cutover_" + uuid.uuid4().hex
    url = f"postgres://synthetic@127.0.0.1:{int(port)}/"
    with psycopg.connect(url + "postgres", autocommit=True) as admin:
        admin.execute("CREATE DATABASE " + name)
        try:
            with psycopg.connect(url + name, autocommit=True) as db:
                yield db, url + name + "?sslmode=disable"
        finally:
            admin.execute("DROP DATABASE " + name)


def setup(db, migrated=False):
    if not migrated:
        for line in (ROOT / "migrations/registry.txt").read_text().splitlines():
            if line and not line.startswith("#"):
                db.execute((ROOT / "migrations" / line / "migration.sql").read_text())
    for name in ("inventory", "projection", "fixture_tables"):
        db.execute(script(name))


def expect_failure(db, query, reason):
    try:
        db.execute(query)
    except psycopg.errors.RaiseException as exc:
        db.execute("ROLLBACK")
        if reason not in exc.diag.message_primary:
            raise
    else:
        raise AssertionError("expected refusal for " + reason)


def copy_out(db, query):
    with db.cursor().copy("COPY (" + query + ") TO STDOUT (FORMAT binary)") as stream:
        return b"".join(bytes(part) for part in stream)


def copy_in(db, table, data):
    with db.cursor().copy(sql.SQL("COPY {} FROM STDIN (FORMAT binary)").format(sql.Identifier(table))) as stream:
        stream.write(data)


def save(db, directory, queries):
    # Digests stay outside the files under test. In a managed rehearsal they
    # need independent authentication and the files need protected storage.
    receipt = {}
    for name, query in queries.items():
        data = copy_out(db, query)
        (directory / name).write_bytes(data)
        receipt[name] = hashlib.sha256(data).digest()
    return receipt


def load(db, directory, receipt):
    verified = {}
    for name, digest in receipt.items():
        data = (directory / name).read_bytes()
        if hashlib.sha256(data).digest() != digest:
            raise ValueError("backup checksum mismatch")
        verified[name] = data
    with db.transaction():
        for name, data in verified.items():
            copy_in(db, name, data)


def provision(db):
    # Test-only identities are enrolled on each side. No credential copying.
    db.execute("INSERT INTO auth.accounts(id,created_at) SELECT kit,now() FROM identity_map")
    db.execute("""INSERT INTO auth.emails(id,account_id,address,verified_at,is_primary,created_at)
                  SELECT gen_random_uuid(),kit,kit::text||'@example.com',now(),true,now() FROM identity_map""")


def restore_copy(db):
    for (kind,) in db.execute("SELECT DISTINCT kind FROM source_rows JOIN inventory USING(kind) WHERE target IS NOT NULL"):
        db.execute(sql.SQL("""INSERT INTO recovery_copy.{0} SELECT r.* FROM source_rows s
                    CROSS JOIN LATERAL jsonb_populate_record(NULL::recovery_copy.{0},s.data) r
                    WHERE s.kind=%s""").format(sql.Identifier(kind)), [kind])
    db.execute(script("fixture_constraints"))


def audit_source(port, directory):
    with database(port) as (db, _):
        setup(db)
        # Independent fingerprints from 707c4b5, migration 20261213102931669-project-drafts,
        # definition_project.json. Sort the entire table list and converted
        # (table, column, isNullable, PostgreSQL type) tuples, using UTF-8.
        names = sorted(row[0] for row in db.execute("SELECT kind FROM inventory"))
        assert hashlib.sha256("\n".join(names).encode()).hexdigest() == (
            "7cb07ce02367edd2259ce4c31b2bf86c794c99419a8ca27baf09f06e607d4d7b")
        fields = sorted(db.execute("SELECT kind,field,optional,datatype FROM field_spec"))
        assert hashlib.sha256(json.dumps(fields, separators=(",", ":")).encode()).hexdigest() == (
            "846af600e8879705d2214eea429410f3b166532287c21dbadf3b1f74d794b6de")
        db.execute(script("synthetic"))
        db.execute(script("fixture_constraints"))
        # Compare the actual enforced keys, including delete actions and
        # ordered columns, against the same historical metadata.
        refs = sorted(db.execute("""
            SELECT c.relname,a.attname,r.relname,k.confdeltype::text
            FROM pg_constraint k JOIN pg_class c ON k.conrelid=c.oid
            JOIN pg_class r ON r.oid=k.confrelid
            JOIN pg_attribute a ON a.attrelid=k.conrelid AND a.attnum=k.conkey[1]
            WHERE c.relnamespace='recovery_copy'::regnamespace AND k.contype='f'"""))
        unique = sorted(db.execute("""
            SELECT c.relname,ARRAY(SELECT a.attname::text FROM unnest(k.conkey) WITH ORDINALITY key(num,ord)
                JOIN pg_attribute a ON a.attrelid=c.oid AND a.attnum=key.num ORDER BY key.ord)
            FROM pg_constraint k JOIN pg_class c ON k.conrelid=c.oid
            WHERE c.relnamespace='recovery_copy'::regnamespace AND k.contype='u'"""))
        assert hashlib.sha256(json.dumps([refs, unique], separators=(",", ":")).encode()).hexdigest() == (
            "ec1aa6decfe3dd4665ff090d676b2cc25e4abc9b8c1bacf9b179642f9a588e4a")
        for change, undo, reason in [
            ("ALTER TABLE recovery_copy.payee RENAME TO lost", "ALTER TABLE recovery_copy.lost RENAME TO payee",
             "source table inventory"),
            ("ALTER TABLE recovery_copy.account ADD COLUMN unknown text",
             "ALTER TABLE recovery_copy.account DROP COLUMN unknown", "source column inventory"),
            ("INSERT INTO recovery_copy.receipt_attachment VALUES (gen_random_uuid())",
             "DELETE FROM recovery_copy.receipt_attachment", "blocked table receipt_attachment"),
        ]:
            db.execute(change)
            expect_failure(db, script("extract"), reason)
            db.execute(undo)
        db.execute(script("extract"))
        return save(db, directory, {
            "source_rows": "SELECT * FROM source_rows ORDER BY kind,data->>'id'",
            "source_manifest": "SELECT * FROM source_manifest ORDER BY kind",
            "identity_map": "SELECT * FROM identity_map ORDER BY legacy",
        })


def check_failures(db):
    db.execute("UPDATE identity_map SET kit=gen_random_uuid() WHERE legacy::text LIKE '%1'")
    expect_failure(db, script("forward"), "digest mismatch")
    db.execute("UPDATE identity_map SET kit='10000000-0000-4000-8000-000000000001' WHERE legacy::text LIKE '%1'")
    db.execute("UPDATE auth.accounts SET locked_until=now()+interval '1 hour'")
    expect_failure(db, script("forward"), "verified active account")
    db.execute("UPDATE auth.accounts SET locked_until=NULL")
    original = copy_out(db, "TABLE source_rows")
    sealed = copy_out(db, "TABLE source_manifest")
    # Some fixtures are bad *before* extraction. Supply a matching manifest
    # for those, so they must fail semantic checks independently of hashing.
    for change, reason, reseal in [
        ("DELETE FROM source_manifest WHERE kind='invoice'", "digest mismatch", False),
        ("DELETE FROM source_rows WHERE kind='payee'", "digest mismatch", False),
        ("""UPDATE source_rows SET data=data||'{"name":"Different"}' WHERE kind='payee'""", "digest mismatch", False),
        ("INSERT INTO source_rows VALUES ('unmapped', '{}')", "unsupported table", False),
        ("""UPDATE source_rows SET data=data||'{"balanceMinor":21}' WHERE kind='account'""", "register does not reconcile", True),
        ("""UPDATE source_rows SET data=data||'{"allocatedMinor":9007199254740992}' WHERE kind='budget_template_line'""", "unsafe minor units", True),
        ("""UPDATE source_rows SET data=data||'{"entityId":"20000000-0000-4000-8000-000000000002"}' WHERE kind='budget_template'""", "cross-book template", True),
        ("""UPDATE source_rows SET data=data||'{"targetMinor":14999}' WHERE kind='life_goal'""", "invalid goal", True),
        ("""UPDATE source_rows SET data=data||jsonb_build_object('postedBy',gen_random_uuid()) WHERE kind='journal'""", "unmapped identity", True),
        ("""UPDATE source_rows SET data=data||'{"entityId":"20000000-0000-4000-8000-000000000002"}' WHERE kind='agent_conversation'""", "outside owner membership", True),
        ("""UPDATE source_rows SET data=data||'{"entityId":"20000000-0000-4000-8000-000000000002"}' WHERE kind='recurring_transaction'""", "cross-book parent", True),
        ("""UPDATE source_rows SET data=data||'{"creditMinor":9,"baseCreditMinor":9}' WHERE kind='journal_line' AND data->>'lineNumber'='2'""", "journal does not balance", True),
        ("""UPDATE source_rows SET data=data||'{"toTransactionId":"50000000-0000-4000-8000-000000000002"}' WHERE kind='transfer'""", "transfer leg", True),
        ("""UPDATE source_rows SET data=data||'{"currencyCode":"EUR"}' WHERE kind='account'""", "FX reconciliation", True),
        ("""UPDATE source_rows SET data=data||'{"revision":0}' WHERE kind='project_draft'""", "invalid project snapshot", True),
        ("DELETE FROM source_rows WHERE kind='agent_conversation'", "orphan message", True),
        ("""UPDATE source_rows SET data=data||'{"baseAmountMinor":100}' WHERE kind='transaction_line'""", "split totals", True),
    ]:
        db.execute(change)
        if reseal:
            db.execute("TRUNCATE source_manifest; INSERT INTO source_manifest TABLE received_manifest")
        expect_failure(db, script("forward"), reason)
        assert db.execute("SELECT (SELECT count(*) FROM books)+(SELECT count(*) FROM entries)+(SELECT count(*) FROM memberships)").fetchone() == (0,)
        db.execute("TRUNCATE source_rows,source_manifest")
        copy_in(db, "source_rows", original)
        copy_in(db, "source_manifest", sealed)


def restore(db, directory, receipt):
    # A corrupted sidecar cannot cause a partial restore.
    p = directory / "source_rows"
    data = p.read_bytes()
    p.write_bytes(data[:-1])
    try:
        load(db, directory, receipt)
    except ValueError as exc:
        assert str(exc) == "backup checksum mismatch"
    else:
        raise AssertionError("truncated archive accepted")
    p.write_bytes(data)
    load(db, directory, receipt)
    provision(db)
    restore_copy(db)
    check_failures(db)
    db.execute(script("forward"))
    db.execute(script("check"))
    expect_failure(db, script("forward"), "target is not empty")
    db.execute(script("check"))
    print("Verified complete inventory, archive restore, row equality and refusal cases")


def synthetic_writes(db):
    """Fast SQL-only path. The release job uses real HTTP writes instead."""
    db.execute("""UPDATE entries SET payload=(payload::jsonb||'{"allocatedMinor":6000}')::text
                  WHERE kind='allocation'""")
    db.execute("DELETE FROM entries WHERE id=%s", [UNUSED])
    db.execute("""UPDATE entries SET payload=(payload::jsonb||'{"balanceMinor":9445}')::text
                  WHERE id=%s""", [CASH])
    db.execute("""WITH ids AS (SELECT gen_random_uuid() id)
        INSERT INTO entries SELECT ids.id, e.book_id, 'transaction',
         (e.payload::jsonb||jsonb_build_object('id',ids.id,'kind','standard','description','Fixture food',
          'amountMinor',-900,'baseAmountMinor',-900,
          'lines',jsonb_build_array(jsonb_build_object('id',gen_random_uuid(),'transactionId',ids.id,
           'amountMinor',-900,'baseAmountMinor',-900,'sortOrder',0,'envelopeId',%s::uuid))))::text
         FROM entries e CROSS JOIN ids WHERE e.kind='transaction' AND e.payload::jsonb->>'kind'='openingBalance'""", [FOOD])


def verified_candidate(db, port):
    """A second independent import must reconstruct the proposed end state."""
    with database(port) as (check, _):
        setup(check)
        copy_in(check, "identity_map", copy_out(db, "TABLE identity_map"))
        copy_in(check, "source_rows", copy_out(db, "TABLE candidate"))
        provision(check)
        restore_copy(check)
        check.execute("TRUNCATE source_rows")
        check.execute(script("extract"))
        check.execute(script("forward"))
        return copy_out(check, "TABLE reconstructed")


def freeze(db, directory):
    db.execute("""UPDATE entries SET payload=(payload::jsonb||'{"yes":false}')::text WHERE kind='preference'""")
    expect_failure(db, script("plan_replay"), "inconsistent derived fields")
    db.execute("""UPDATE entries SET payload=(payload::jsonb||'{"yes":true}')::text WHERE kind='preference'""")
    db.execute("UPDATE memberships SET role='admin'")
    expect_failure(db, script("plan_replay"), "unsupported changes")
    db.execute("UPDATE memberships SET role='viewer'")
    tx, original = db.execute("""SELECT id,payload FROM entries WHERE kind='transaction'
                                  AND payload::jsonb->>'description'='Fixture food'""").fetchone()
    db.execute("""UPDATE entries SET payload=(payload::jsonb||'{"date":"2025-12-01"}')::text WHERE id=%s""", [tx])
    expect_failure(db, script("plan_replay"), "locked, posted")
    db.execute("UPDATE entries SET payload=%s WHERE id=%s", [original, tx])
    db.execute(script("plan_replay"))
    changes = dict(db.execute("""SELECT kind,count(*) FROM changes GROUP BY kind""").fetchall())
    assert changes["transaction"] == changes["account"] == changes["category"] == changes["monthly_allocation"] == 1
    assert changes["transaction_line"] in (1, 2)
    if changes["transaction_line"] == 2:
        assert changes["project_draft"] == 1
    print("Net record changes", changes)
    return save(db, directory, {"archive": "SELECT * FROM frozen_kit ORDER BY relation,id"})


def replay(port, directory, receipt, frozen, release):
    # Destroy the first target connection before this call. Recover both
    # snapshots from disk, without relying on transaction-local state.
    with database(port) as (db, _):
        setup(db)
        load(db, directory, receipt)
        provision(db)
        restore_copy(db)
        db.execute("CREATE TEMP TABLE archive(relation text,id uuid,record jsonb,PRIMARY KEY(relation,id))")
        load(db, directory, frozen)
        for table in ("books", "entries", "memberships"):
            db.execute(sql.SQL("""INSERT INTO {0} SELECT r.* FROM archive a CROSS JOIN LATERAL
                       jsonb_populate_record(NULL::{0},a.record) r WHERE a.relation=%s""").format(sql.Identifier(table)), [table])
        db.execute(script("plan_replay"))
        assert copy_out(db, "SELECT * FROM frozen_kit ORDER BY relation,id") == (directory / "archive").read_bytes()
        db.execute("CREATE TEMP TABLE validated(kind text,data jsonb)")
        expect_failure(db, script("apply_replay"), "differs from verified re-import")
        copy_in(db, "validated", verified_candidate(db, port))

        # Both writers must stay frozen until the comparison and commit.
        db.execute("UPDATE entries SET payload=payload||' ' WHERE id=%s", [CASH])
        expect_failure(db, script("apply_replay"), "Kit changed since freeze")
        db.execute("UPDATE entries SET payload=rtrim(payload) WHERE id=%s", [CASH])
        db.execute("UPDATE recovery_copy.account SET name='Changed' WHERE id=%s", [CASH])
        expect_failure(db, script("apply_replay"), "restored copy diverged")
        db.execute("UPDATE recovery_copy.account SET name='Cash' WHERE id=%s", [CASH])

        # A late write failure rolls back *all* changes, including deletes.
        db.execute("""ALTER TABLE recovery_copy.monthly_allocation ADD CONSTRAINT refuse
                      CHECK ("allocatedMinor" <> 6000)""")
        try:
            db.execute(script("apply_replay"))
        except psycopg.errors.CheckViolation:
            db.execute("ROLLBACK")
        else:
            raise AssertionError("late write failure was not exercised")
        assert db.execute("SELECT count(*) FROM recovery_copy.category WHERE id=%s", [UNUSED]).fetchone() == (1,)
        db.execute("ALTER TABLE recovery_copy.monthly_allocation DROP CONSTRAINT refuse")
        db.execute(script("apply_replay"))
        assert db.execute('SELECT sum("balanceMinor") FROM recovery_copy.account').fetchone() == (11445,)
        assert db.execute('SELECT "allocatedMinor" FROM recovery_copy.monthly_allocation').fetchone() == (6000,)
        assert db.execute("SELECT count(*) FROM recovery_copy.category WHERE id=%s", [UNUSED]).fetchone() == (0,)
        assert db.execute('SELECT count(*) FROM recovery_copy."transaction"').fetchone() == (4,)
        expect_failure(db, script("apply_replay"), "restored copy diverged")
        print("Verified cold logical restore, independent second conversion and guarded reverse replay")
        if release:
            from release_check import application, verify_replayed
            db.execute("TRUNCATE source_rows,source_manifest")
            db.execute(script("extract"))
            with database(port) as (check, url), application(url) as client:
                setup(check, migrated=True)
                for table in ("identity_map", "source_rows", "source_manifest"):
                    copy_in(check, table, copy_out(db, "TABLE " + table))
                provision(check)
                check.execute(script("forward"))
                verify_replayed(client)


def run(port, release=False):
    with tempfile.TemporaryDirectory() as folder:
        directory = Path(folder)
        receipt = audit_source(port, directory)
        with database(port) as (db, url):
            if release:
                from release_check import application, exercise
                with application(url) as client:
                    setup(db, migrated=True)
                    restore(db, directory, receipt)
                    exercise(client)
            else:
                setup(db)
                restore(db, directory, receipt)
                synthetic_writes(db)
            db.execute("""INSERT INTO entries SELECT gen_random_uuid(),id,'unsupported','{}' FROM books LIMIT 1""")
            expect_failure(db, script("plan_replay"), "unmapped Kit records")
            db.execute("DELETE FROM entries WHERE kind='unsupported'")
            frozen = freeze(db, directory)
        replay(port, directory, receipt, frozen, release)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--port", required=True, type=int)
    parser.add_argument("--release", action="store_true")
    args = parser.parse_args()
    run(args.port, args.release)
