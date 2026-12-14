"""Offline checks for a narrow history fixture on native PostgreSQL."""
import argparse
import hashlib
import json
import re
import tempfile
from contextlib import contextmanager
import os
from pathlib import Path
import subprocess
import uuid

import psycopg
from psycopg import sql

HERE = Path(__file__).resolve().parent


def native(folder, name, phase):
    # The unoptimized native budget dispatcher needs more than a 2 MiB test stack.
    subprocess.run(
        ["cargo", "test", "--locked", "-p", "openbudget_kit_backend", "--features",
         "history-rehearsal", "--test", "history", "--", "--ignored", "--exact", "typed_history"],
        cwd=HERE.parent, check=True,
        env=dict(os.environ, HISTORY_SOCKET=folder, HISTORY_DB=name, HISTORY_PHASE=phase,
                 RUST_MIN_STACK="16777216", NO_PROXY="127.0.0.1", no_proxy="127.0.0.1"),
    )


@contextmanager
def fixture_db(folder):
    name = "synthetic_history_" + uuid.uuid4().hex
    params = dict(host=folder, user="synthetic", port=5432, sslmode="disable", autocommit=True)
    with psycopg.connect(dbname="postgres", **params) as admin:
        if admin.execute("SELECT inet_server_addr(), current_setting('data_directory')").fetchone() != (
                None, str(Path(folder) / "cluster")):
            raise RuntimeError("private disposable PostgreSQL cluster required")
        admin.execute(sql.SQL("CREATE DATABASE {}").format(sql.Identifier(name)))
        try:
            native(folder, name, "init")
            with psycopg.connect(dbname=name, **params) as db:
                db.execute("SET TIME ZONE 'UTC'")
                inventory(db, folder, name)
                yield db, name
        finally:
            admin.execute(sql.SQL("DROP DATABASE {}").format(sql.Identifier(name)))


SPEC = json.loads((HERE / "legacy_columns.json").read_text())
CHECK = (HERE / "validate.sql").read_text()
BIND = {"ownerId", "userId", "postedBy", "setBy", "actorId"}
ID = sql.Identifier
Q = sql.SQL


def inventory(db, socket_dir, name):
    groups = json.loads((HERE / "inventory.json").read_text())
    legacy = [name for names in groups.values() for name in names]
    if len(set(legacy)) != 64 or len(legacy) != 64 or set(groups["history_fixture"]) != set(SPEC):
        raise ValueError("legacy history inventory mismatch")
    native_names = set(legacy) - {"agent_oauth_client", "agent_oauth_grant", "agent_oauth_request"}
    native_names.update({"object_blob", "spending_cut_target", "purchase_decision", "purchase_reference"})
    snapshot = Path(socket_dir) / f"{name}.json"
    schema = json.loads(snapshot.read_text())
    expected = {(t["name"].get("namespace", "public"), t["name"]["name"]) for t in schema["tables"]}
    # The two default partitions are emitted by the DDL alongside their parents.
    expected.update({("live", "changes_default"), ("live", "commits_default")})
    actual = set(db.execute("""SELECT schemaname,tablename FROM pg_tables
                              WHERE schemaname IN ('public','auth','idp','mcp','live','rpc')
                              AND tablename NOT IN ('_leptoskit_migrations','_leptoskit_push')"""))
    if actual != expected or {t for ns, t in actual if ns == "public"} != native_names:
        raise ValueError(f"check native inventory {expected ^ actual}")
    for table in sorted(native_names - set(SPEC)):
        if db.execute(Q("SELECT 1 FROM public.{} LIMIT 1").format(ID(table))).fetchone():
            raise ValueError("unreconciled native rows in " + table)


def column(table, key):
    if table == "ledger_account" and key == "type":
        return "kind"
    return re.sub("[A-Z]", lambda m: "_" + m[0].lower(), key)


def stage(db, rows):
    if set(rows) != set(SPEC):
        raise ValueError("unexpected history tables")
    if len(rows) != 14 or any(not records for records in rows.values()) or sum(map(len, rows.values())) != 36:
        raise ValueError("expected 36 rows across 14 populated history tables")
    db.execute("CREATE TEMP TABLE owners(old_id uuid PRIMARY KEY, new_id uuid UNIQUE NOT NULL)")
    for index, address in enumerate(("alpha@example.com", "beta@example.com"), start=1):
        db.execute("""INSERT INTO owners SELECT %s,account_id FROM auth.emails
                      WHERE address=%s AND verified_at IS NOT NULL AND is_primary""",
                   [f"00000000-0000-4000-8000-{index:012}", address])
    if db.execute("SELECT count(*) FROM owners").fetchone() != (2,):
        raise ValueError("identity enrollment failed")
    for table, columns in SPEC.items():
        target = dict(db.execute("""SELECT column_name,udt_name FROM information_schema.columns
                                    WHERE table_schema='public' AND table_name=%s""", [table]))
        if set(target) != {column(table, k) for k in columns}:
            raise ValueError("native column drift in " + table)
        defs = []
        for field, kind in columns.items():
            type_name = kind.rstrip("?")
            allowed = {"uuid": {"uuid"}, "text": {"text"}, "boolean": {"bool"}, "json": {"jsonb"},
                       "bigint": {"int8", "int4"}, "timestamp": {"timestamptz"}}
            if target[column(table, field)] not in allowed[type_name]:
                raise ValueError("native type drift in " + field)
            defs.append(Q("{} {} {}").format(ID(field), Q(type_name), Q("" if kind.endswith("?") else "NOT NULL")))
        source = ID("src_" + table)
        db.execute(Q("CREATE TEMP TABLE {} ({}, PRIMARY KEY(id))").format(source, Q(",").join(defs)))
        for record in rows[table]:
            if set(record) - set(columns):
                raise ValueError("unexpected field in " + table)
            db.execute(Q("INSERT INTO {0} SELECT * FROM jsonb_populate_record(NULL::{0},%s::jsonb)").format(source),
                       [json.dumps(record)])


def forward(db):
    db.execute(CHECK)
    for table, columns in SPEC.items():
        fields, values = [], []
        for field, kind in columns.items():
            expr = Q("s.{}").format(ID(field))
            if field in BIND:
                expr = Q("(SELECT new_id FROM owners WHERE old_id={})").format(expr)
            elif field == "rawJson":
                expr = Q("NULL")  # Original response stays with the source receipt.
            elif kind.startswith("timestamp"):
                expr = Q("{} AT TIME ZONE 'UTC'").format(expr)
            elif kind.startswith("json"):
                expr = Q("{}::jsonb").format(expr)
            fields.append(ID(column(table, field)))
            values.append(expr)
        db.execute(Q("INSERT INTO public.{} ({}) SELECT {} FROM {} s").format(
            ID(table), Q(",").join(fields), Q(",").join(values), ID("src_" + table)))


def reverse(db):
    result = {}
    for table, columns in SPEC.items():
        expressions = []
        for field, kind in columns.items():
            expr = Q("t.{}").format(ID(column(table, field)))
            if field in BIND:
                expr = Q("(SELECT old_id FROM owners WHERE new_id={})").format(expr)
            elif field == "rawJson":
                if db.execute("SELECT FROM wallet_transaction WHERE raw_json IS NOT NULL").fetchone() is not None:
                    raise ValueError("unexpected provider payload")
                expr = Q('(SELECT "rawJson" FROM src_wallet_transaction WHERE id=t.id)')
            elif kind.startswith("timestamp"):
                expr = Q("{} AT TIME ZONE 'UTC'").format(expr)
            expressions.append(Q("{} AS {}").format(expr, ID(field)))
        query = Q("SELECT to_jsonb(r) FROM (SELECT {} FROM public.{} t) r ORDER BY r.id").format(
            Q(",").join(expressions), ID(table))
        result[table] = [row[0] for row in db.execute(query)]
        expected = [row[0] for row in db.execute(Q("SELECT to_jsonb(s) FROM {} s ORDER BY s.id").format(
            ID("src_" + table)))]
        if result[table] != expected:
            raise ValueError("record difference in " + table)
    return result


def refuse(db, change, reason):
    try:
        with db.transaction(force_rollback=True):
            db.execute(change)
            forward(db)
    except (psycopg.errors.RaiseException, psycopg.errors.NumericValueOutOfRange) as error:
        if reason not in error.diag.message_primary:
            raise
    else:
        raise AssertionError("accepted " + reason)
    for table in SPEC:
        if db.execute(Q("SELECT count(*) FROM public.{}").format(ID(table))).fetchone() != (0,):
            raise AssertionError("partial import")


def read_archive(data, receipt):
    if hashlib.sha256(data).digest() != receipt:
        raise ValueError("history archive changed")
    return json.loads(data)


def run(socket_dir, probe):
    with tempfile.TemporaryDirectory() as folder:
        archive = Path(folder) / "history.json"
        with fixture_db(socket_dir) as (db, name):
            stage(db, json.loads((HERE / "history.json").read_text()))
            refuse(db, """UPDATE src_journal SET "postedBy"='00000000-0000-4000-8000-000000000002'
                          WHERE reference='Opening'""", "journal provenance")
            refuse(db, """UPDATE src_ledger_period_lock SET "setBy"='00000000-0000-4000-8000-000000000002'""",
                   "lock owner")
            refuse(db, """UPDATE src_audit_event SET "subjectId"='aa000000-0000-4000-8000-000000000022'""",
                   "audit ownership")
            refuse(db, """UPDATE src_journal_line SET "ledgerAccountId"='aa000000-0000-4000-8000-000000000021'
                          WHERE "journalId"='f0000000-0000-4000-8000-000000000008'""", "account ownership")
            refuse(db, """UPDATE src_journal_line SET "fxRate"='0.008' WHERE "currencyCode"='JPY'""",
                   "historical FX")
            refuse(db, """UPDATE src_fx_rate SET rate='0' WHERE "currencyCode"='GBP'""", "unsupported quote")
            refuse(db, """UPDATE src_journal_line SET "creditMinor"=74, "baseCreditMinor"=74
                          WHERE "creditMinor"=75""", "unbalanced")
            refuse(db, """UPDATE src_journal_line SET description='changed'
                          WHERE "journalId"='cc000000-0000-4000-8000-000000000001'""", "invalid reversal")
            refuse(db, """UPDATE src_wallet SET "lastSignature"='cursor'""", "wallet state")
            refuse(db, """UPDATE src_wallet SET "entityId"='20000000-0000-4000-8000-000000000001'""", "wallet state")
            refuse(db, """UPDATE src_wallet_holding SET "quantityRaw"='1234499999999999999999'
                          WHERE "valueMinor"=1235""", "invalid holding")
            refuse(db, """UPDATE src_agent_conversation SET "entityId"='bb000000-0000-4000-8000-000000000001'""",
                   "conversation ownership")
            refuse(db, """UPDATE src_agent_usage_record SET "userId"='00000000-0000-4000-8000-000000000002'
                          WHERE provider='zen'""", "usage ownership")
            refuse(db, """UPDATE src_agent_usage_record SET "createdAt"=now()""", "period mismatch")
            refuse(db, """UPDATE src_account SET "sortOrder"=2147483648""", "integer out of range")
            refuse(db, """INSERT INTO agent_usage_reservation
                       (id,attempt_id,user_id,purpose,period_start,period_end,reserved_micro_usd,
                        state,reserved_at,expires_at,updated_at)
                       SELECT gen_random_uuid(),gen_random_uuid(),new_id,'chat',now()-interval '1 day',
                              now()+interval '1 day',1200,'settled',now(),now()+interval '5 minutes',now()
                       FROM owners LIMIT 1""", "operator reconciliation")
            refuse(db, """INSERT INTO entitlement
                       (id,user_id,source,external_id,status,current_period_start,current_period_end,created_at,updated_at)
                       SELECT gen_random_uuid(),new_id,'fixture','dummy','inactive',now()-interval '5 days',
                              now()-interval '1 day',now(),now() FROM owners LIMIT 1""", "operator reconciliation")
            with db.transaction():
                forward(db)
                reverse(db)
            native(socket_dir, name, "verify")
            inventory(db, socket_dir, name)
            # The purchase tables have no source mapping. Never accept pre-existing
            # decisions or references just because the target schema is recognized.
            for table, fields, values in (
                ("purchase_decision", "title,plan_json,revision,created_at,updated_at",
                 "'fixture','{}',1,now(),now()"),
                ("purchase_reference", "reference,details_json", "'fixture','{}'"),
            ):
                with db.transaction(force_rollback=True):
                    db.execute(f"INSERT INTO {table} (id,user_id,entity_id,{fields}) "
                               f"SELECT gen_random_uuid(),owner_id,id,{values} FROM entity ORDER BY id LIMIT 1")
                    try:
                        inventory(db, socket_dir, name)
                    except ValueError as error:
                        if str(error) != "unreconciled native rows in " + table:
                            raise
                    else:
                        raise AssertionError("accepted existing rows in " + table)
            try:
                with db.transaction(force_rollback=True):
                    db.execute("""INSERT INTO wallet_network_state
                        (id,wallet_id,network,last_read_at,history_cursor,updated_at)
                        SELECT gen_random_uuid(),id,network,now(),'fixture',now() FROM wallet""")
                    db.execute(CHECK)
            except psycopg.errors.RaiseException as error:
                if "operator reconciliation" not in error.diag.message_primary:
                    raise
            else:
                raise AssertionError("accepted sync cursor")
            restored = reverse(db)
            data = json.dumps(restored, sort_keys=True).encode()
            receipt = hashlib.sha256(data).digest()
            archive.write_bytes(data)
            try:
                with db.transaction(force_rollback=True):
                    db.execute("UPDATE wallet_transaction SET memo='altered'")
                    reverse(db)
            except ValueError as e:
                if "record difference" not in str(e):
                    raise
            else:
                raise AssertionError("same-count substitution accepted")
        # First database is now gone. Re-enrol test users, map fresh Kit IDs
        # and re-run both the inverse projection and the native client reads.
        data = archive.read_bytes()
        try:
            read_archive(data + b" ", receipt)
        except ValueError as error:
            if str(error) != "history archive changed":
                raise
        else:
            raise AssertionError("accepted archive corruption")
        with fixture_db(socket_dir) as (db, name):
            stage(db, read_archive(data, receipt))
            with db.transaction():
                forward(db)
                if reverse(db) != restored:
                    raise ValueError("second projection differs")
            native(socket_dir, name, "verify")
            inventory(db, socket_dir, name)
            if reverse(db) != restored:
                raise ValueError("reads changed restored records")
            print(f"Verified {sum(map(len, restored.values()))} synthetic rows across "
                  f"{len(restored)} native tables and two fresh identity mappings", flush=True)
            if probe:
                print(f"Checking additional {probe} contract against the disposable restore", flush=True)
                native(socket_dir, name, probe)
            else:
                print("Fixture only. Repeat startup and full API parity require separate probes.")


def isolated_cluster(probe):
    # Deliberately no DSN, existing cluster, service file or dump input.
    for key in list(os.environ):
        if key.startswith(("PG", "LEPTOSKIT_MIGRATION_WINDOW")) or key == "DATABASE_URL":
            del os.environ[key]
    with tempfile.TemporaryDirectory(prefix="native-history-", dir="/tmp") as folder:
        os.environ["PGPASSFILE"] = str(Path(folder) / "no-password-file")
        data = Path(folder) / "cluster"
        subprocess.run(["initdb", "-D", data, "-U", "synthetic", "--auth-local=trust",
                        "--auth-host=reject", "--no-locale", "-E", "UTF8"],
                       check=True, stdout=subprocess.DEVNULL)
        control = ["pg_ctl", "-D", data, "-w"]
        subprocess.run([*control, "start", "-l", Path(folder) / "postgres.log",
                        "-o", f"-p 5432 -c listen_addresses='' -k {folder}"], check=True)
        try:
            run(folder, probe)
        finally:
            subprocess.run([*control, "stop", "-m", "fast"], check=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--probe", choices=["restart", "parity"],
                        help="require repeat startup or the complete historical API contract as well")
    isolated_cluster(parser.parse_args().probe)
