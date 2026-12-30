"""Offline checks for a narrow history fixture on native PostgreSQL."""
import argparse
import hashlib
import json
import re
import shutil
import tempfile
from contextlib import contextmanager
import os
from pathlib import Path
import subprocess
import uuid

import psycopg
from psycopg import sql

HERE = Path(__file__).resolve().parent
# Test-name filters of the backend's PostgreSQL race modules. Each runs in its own database.
RACE_TESTS = (
    "api::books::tests::postgres::",
    "api::books::receipts::tests::postgres::",
    "wallets::tests::postgres::",
    "api::budget::register::tests::postgres::",
    "api::books::data_import::tests::postgres::",
    "api::tax::tests::postgres::",
    "billing::tests::postgres::",
    "background::tests::postgres::",
    "api::budget::household::tests::postgres::",
    "api::guide::tests::postgres::",
    "plaid::tests::postgres::",
    "api::bank_feed::tests::postgres::",
    "monzo::tests::postgres::",
    "simplefin::connection::tests::postgres::",
    "notifications::tests::postgres::",
    "api::budget::reports::tests::postgres::",
    "api::budget::household::tests::changes::postgres::",
    "private_ai::tests::postgres::",
    "api::lifecycle::tests::postgres::",
    "api::access_races::",
    "mcp::tests::tenancy::confirmation::postgres::",
)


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
def fixture_db(folder, *, conflict=False, keep_for_cold_copy=False):
    name = "synthetic_history_" + uuid.uuid4().hex
    params = dict(host=folder, user="synthetic", port=5432, sslmode="disable", autocommit=True)
    with psycopg.connect(dbname="postgres", **params) as admin:
        if admin.execute("SELECT inet_server_addr(), current_setting('data_directory')").fetchone() != (
                None, str(Path(folder) / "cluster")):
            raise RuntimeError("private disposable PostgreSQL cluster required")
        admin.execute(sql.SQL("CREATE DATABASE {}").format(sql.Identifier(name)))
        try:
            if conflict:
                with psycopg.connect(dbname=name, **params) as db:
                    db.execute("CREATE TABLE wallet AS SELECT 7 AS sentinel")
                    native(folder, name, "untracked")
                    if db.execute("SELECT * FROM wallet").fetchall() != [(7,)] or db.execute(
                            "SELECT to_regclass('public.entity')").fetchone() != (None,):
                        raise AssertionError("changed an untracked database")
                    db.execute("DROP TABLE wallet")
            native(folder, name, "init")
            with psycopg.connect(dbname=name, **params) as db:
                db.execute("SET TIME ZONE 'UTC'")
                inventory(db, folder, name)
                yield db, name
        finally:
            if not keep_for_cold_copy:
                admin.execute(sql.SQL("DROP DATABASE {}").format(sql.Identifier(name)))


SPEC = json.loads((HERE / "legacy_columns.json").read_text())
CHECK = (HERE / "validate.sql").read_text()
# Native columns with no source field: what tax_countries() works out from a
# restored tax profile, and the AI app that made a suggestion, which nobody
# recorded back then and so stays empty. An empty `filing` says the person
# chose the envelope, and every restored line is theirs.
ADDED = {
    ("entity", "tax_country_known"): "bool",
    ("tax_profile", "country_code"): "text",
    ("agent_proposal", "connection_id"): "text",
    ("agent_proposal", "app_name"): "text",
    ("transaction_line", "filing"): "text",
}
BIND = {"ownerId", "userId", "postedBy", "setBy", "actorId", "invitedById"}
ID = sql.Identifier
Q = sql.SQL


def budget_counts(db):
    # Bit order matches AREAS in openbudget-db/src/changes.rs. Read both
    # representations in one snapshot so a concurrent fold cannot double count.
    rows = db.execute("""
        SELECT e.id, array_agg(c.areas) FILTER (WHERE c.areas IS NOT NULL),
               ARRAY[r.budget, r.accounts, r.register, r.plan, r.books,
                     r.members, r.recurring, r.tax, r.planning, r.proposals], r.id
        FROM entity e FULL JOIN budget_revision r ON r.id = e.id
        LEFT JOIN budget_change c ON c.budget_id = e.id
        GROUP BY e.id, r.id
    """)
    totals = {}
    for budget, notes, counters, revision in rows:
        if revision is not None and (budget is None or min(counters) < 0 or not any(counters)):
            raise ValueError("invalid restored budget revision")
        totals[budget] = tuple((count or 0) + sum((mask >> bit) & 1 for mask in notes or ())
                               for bit, count in enumerate(counters))
    return totals


def inventory(db, socket_dir, name, *, loaded=False, before_start=None):
    migrations = HERE.parent / "migrations"
    expected_history = {
        path.parent.name: hashlib.sha256(path.read_bytes()).hexdigest()
        for path in migrations.glob("*/migration.sql")
    }
    if not expected_history or dict(db.execute("SELECT name,checksum FROM _leptoskit_migrations")) != expected_history:
        raise ValueError("unexpected migration history")
    groups = json.loads((HERE / "inventory.json").read_text())
    legacy = [name for names in groups.values() for name in names]
    if len(set(legacy)) != 64 or len(legacy) != 64 or set(groups["history_fixture"]) != set(SPEC):
        raise ValueError("legacy history inventory mismatch")
    native_names = set(legacy) - {"agent_oauth_client", "agent_oauth_grant", "agent_oauth_request"}
    native_names.update({"object_blob", "spending_cut_target", "purchase_decision", "purchase_reference",
                         "budget_change", "budget_month_change", "budget_revision", "billing_event", "stripe_checkout", "solana_billing_payment",
                         "agent_connection_budget", "agent_connect_handoff",
                         "widget", "widget_revision", "widget_edit", "dashboard",
                         "gallery_listing", "gallery_report", "gallery_block",
                         "email_code", "email_code_guess", "apple_notice",
                         "tax_country", "bank_feed", "bank_entry",
                         "monzo_connection", "simplefin_connection",
                         "notification", "notification_choice", "over_budget_look"})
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
    if loaded:
        verify_objects(db)
        native_names -= {"object_blob", "tax_country"}
        # Restored rows are written here, so each restored budget has fresh
        # change notes (never source history); counters start from them.
        if before_start is not None:
            if budget_counts(db) != before_start:
                raise ValueError("cold restart changed restored budget counters")
            native_names.remove("budget_revision")
            # Empty until the application starts, which every other call checks.
            check_looks(db)
            native_names.remove("over_budget_look")
        elif db.execute("""SELECT count(*) FROM entity e WHERE NOT EXISTS
                         (SELECT 1 FROM budget_change c WHERE c.budget_id=e.id)""").fetchone() != (0,):
            raise ValueError("restored budget without a change note")
        native_names -= {"budget_change", "budget_month_change"}
    for table in sorted(native_names - set(SPEC)):
        if db.execute(Q("SELECT 1 FROM public.{} LIMIT 1").format(ID(table))).fetchone():
            raise ValueError("unreconciled native rows in " + table)


def check_looks(db):
    # A started application looks hourly for categories that went over budget,
    # from a random moment in its first five minutes. Its first look at each
    # budget that is not archived notes this month, and tells nobody. Here it
    # may not have run, or have been stopped part way, so any number may be
    # there. The month may also have ended since.
    if db.execute("""SELECT FROM over_budget_look l
                     LEFT JOIN entity e ON e.id=l.entity_id AND e.archived_at IS NULL
                     WHERE e.id IS NULL OR l.month NOT IN (
                         to_char(now() AT TIME ZONE e.time_zone,'YYYYMM')::int,
                         to_char((now()-interval '1 hour') AT TIME ZONE e.time_zone,'YYYYMM')::int)
                     LIMIT 1""").fetchone() is not None:
        raise ValueError("unreconciled native rows in over_budget_look")


def prove_looks(db, accept):
    # Whether the application got as far as looking is down to chance, so show
    # every time which rows are accepted once it has started, and which never.
    this_month = "to_char(now() AT TIME ZONE time_zone,'YYYYMM')::int"
    for month, archived, table in (
        (this_month, "NULL", None),
        ("200001", "NULL", "over_budget_look"),
        (this_month, "now()", "over_budget_look"),
        (this_month, "NULL", "notification"),
    ):
        with db.transaction(force_rollback=True):
            # Without the triggers that count each budget's changes.
            db.execute("SET LOCAL session_replication_role=replica")
            db.execute("DELETE FROM over_budget_look")
            db.execute("INSERT INTO over_budget_look (id,entity_id,month,changes,over) "
                       f"SELECT gen_random_uuid(),id,{month},0,'[]' FROM entity")
            db.execute(f"UPDATE entity SET archived_at={archived}")
            if table == "notification":
                db.execute("""INSERT INTO notification (id,user_id,entity_id,topic,event_key,created_at)
                              SELECT gen_random_uuid(),owner_id,id,'billDue','fixture',now()
                              FROM entity ORDER BY id LIMIT 1""")
            try:
                accept()
            except ValueError as error:
                if str(error) != f"unreconciled native rows in {table}":
                    raise
            else:
                if table:
                    raise AssertionError("accepted existing rows in " + table)


def column(table, key):
    if table == "ledger_account" and key == "type":
        return "kind"
    return re.sub("[A-Z]", lambda m: "_" + m[0].lower(), key)


def verify_objects(db):
    received = dict(db.execute("SELECT storage_path, bytes FROM object_blob"))
    expected = dict(db.execute("SELECT path, content FROM source_objects"))
    count, = db.execute("SELECT count(*) FROM object_blob").fetchone()
    if received != expected or count != len(expected) or db.execute("""
          SELECT FROM receipt_attachment r LEFT JOIN object_blob b ON b.storage_path=r.storage_path
          WHERE b.sha256 IS DISTINCT FROM r.digest OR b.content_type IS DISTINCT FROM r.mime_type
             OR b.expires_at IS NOT NULL OR b.id IS DISTINCT FROM r.id OR b.created_at IS DISTINCT FROM r.created_at
             OR b.sha256 IS DISTINCT FROM encode(sha256(b.bytes),'hex')
          """).fetchone() is not None:
        raise ValueError("receipt bytes or provenance differ")
    return {path: data.decode("utf-8") for path, data in received.items()}


def reconcile_counts(counts, rows):
    groups = json.loads((HERE / "inventory.json").read_text())
    expected = {table for tables in groups.values() for table in tables}
    if set(counts) != expected or set(rows) != set(SPEC):
        raise ValueError("incomplete or unknown source inventory")
    for table, count in counts.items():
        if type(count) is not int or count < 0:
            raise ValueError("invalid count for " + table)
        if table not in SPEC and count:
            raise ValueError("operator reconciliation required for " + table)
        if count != len(rows.get(table, [])):
            raise ValueError("source count mismatch in " + table)


def stage(db, rows, objects):
    # Reject unresolved live state from count-only evidence before reading fields.
    counts = json.loads((HERE / "source_counts.json").read_text())
    reconcile_counts(counts, rows)
    for table in counts.keys() - SPEC.keys():
        try:
            reconcile_counts({**counts, table: 1}, rows)
        except ValueError as error:
            if str(error) != "operator reconciliation required for " + table:
                raise
        else:
            raise AssertionError("accepted populated " + table)
    if len(rows) != 50 or any(not records for records in rows.values()) or sum(map(len, rows.values())) != 99:
        raise ValueError("expected 99 rows across 50 populated history tables")
    db.execute("CREATE TEMP TABLE source_objects(path text PRIMARY KEY, content bytea NOT NULL)")
    for path, content in objects.items():
        db.execute("INSERT INTO source_objects VALUES (%s,%s)", [path, content.encode("utf-8")])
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
        if table == "project_draft" and target.pop("created_at", None) != "timestamptz":
            raise ValueError("project creation column drift")
        for (added_to, name), udt in ADDED.items():
            if added_to == table and target.pop(name, None) != udt:
                raise ValueError("added column drift in " + table)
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
        if table == "project_draft":
            # Only last edit time exists in the former schema.
            fields.append(ID("created_at"))
            values.append(Q("""s."updatedAt" AT TIME ZONE 'UTC'"""))
        db.execute(Q("INSERT INTO public.{} ({}) SELECT {} FROM {} s").format(
            ID(table), Q(",").join(fields), Q(",").join(values), ID("src_" + table)))

    tax_countries(db)
    db.execute("""INSERT INTO object_blob(id,storage_path,content_type,sha256,bytes,created_at)
                  SELECT r.id,r.storage_path,r.mime_type,r.digest,s.content,r.created_at
                  FROM receipt_attachment r JOIN source_objects s ON r.storage_path=s.path""")


def tax_countries(db):
    """A restored tax profile says where its budget pays tax, as the
    tax_countries migration reads one that was already here."""
    db.execute("""UPDATE tax_profile p SET country_code=upper(e.country_code)
                  FROM entity e WHERE e.id=p.entity_id""")
    db.execute("""INSERT INTO tax_country(id,entity_id,country_code,created_at,updated_at)
                  SELECT gen_random_uuid(),e.id,e.country_code,p.created_at,p.created_at
                  FROM tax_profile p JOIN entity e ON e.id=p.entity_id""")
    db.execute("UPDATE entity SET tax_country_known=true WHERE id IN (SELECT entity_id FROM tax_profile)")
    if db.execute("""SELECT count(*) FILTER (WHERE e.tax_country_known IS DISTINCT FROM (p.id IS NOT NULL)),
                            count(p.id)>0 FROM entity e LEFT JOIN tax_profile p ON p.entity_id=e.id""").fetchone() != (0, True):
        raise ValueError("restored tax countries differ from their profiles")


def reverse(db):
    verify_objects(db)
    if db.execute("SELECT FROM project_draft WHERE created_at IS DISTINCT FROM updated_at").fetchone():
        raise ValueError("project creation fallback changed")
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
        with fixture_db(socket_dir, conflict=True) as (db, name):
            stage(db, json.loads((HERE / "history.json").read_text()),
                  json.loads((HERE / "objects.json").read_text()))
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
            refuse(db, """UPDATE src_asset_price SET "expiresAt"=now()+interval '1 day'""", "asset price")
            refuse(db, """UPDATE src_entity_member SET role='owner'""", "membership")
            refuse(db, """UPDATE src_transfer SET "toTransactionId"='aa000000-0000-4000-8000-000000000014'
                          WHERE id='e0000000-0000-4000-8000-000000000001'""", "transfer")
            refuse(db, """UPDATE src_transaction_line SET "baseAmountMinor"=149 WHERE "amountMinor"=301""", "split")
            refuse(db, """UPDATE src_transaction SET "fxRate"='0.006' WHERE "fxRateSource"='market'""", "register FX")
            refuse(db, """UPDATE src_envelope SET "entityId"='20000000-0000-4000-8000-000000000002'""", "envelope")
            refuse(db, """UPDATE src_invoice_payment SET "amountMinor"=3001""", "invoice")
            refuse(db, """UPDATE src_data_import_link SET "targetId"='bb000000-0000-4000-8000-000000000002'""", "import")
            refuse(db, """UPDATE src_project_draft SET "userId"='00000000-0000-4000-8000-000000000002'""", "private history")
            refuse(db, """UPDATE source_objects SET content=content||'x'::bytea""", "receipt")
            refuse(db, """UPDATE src_document_link SET "entityId"='20000000-0000-4000-8000-000000000002'""", "document")
            with db.transaction():
                forward(db)
                reverse(db)
            native(socket_dir, name, "verify")
            inventory(db, socket_dir, name, loaded=True)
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
                        inventory(db, socket_dir, name, loaded=True)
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
            data = json.dumps({"rows": restored, "objects": verify_objects(db)}, sort_keys=True).encode()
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
            try:
                with db.transaction(force_rollback=True):
                    db.execute("UPDATE object_blob SET bytes=set_byte(bytes,0,0)")
                    reverse(db)
            except ValueError as error:
                if "receipt bytes" not in str(error):
                    raise
            else:
                raise AssertionError("accepted object substitution")
            # Corrupt only the disposable first database after its logical export.
            db.execute("UPDATE _leptoskit_migrations SET checksum=repeat('0',64)")
            native(socket_dir, name, "checksum")
            if reverse(db) != restored:
                raise AssertionError("checksum refusal changed history")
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
        with fixture_db(socket_dir, keep_for_cold_copy=True) as (db, name):
            recovered = read_archive(data, receipt)
            stage(db, recovered["rows"], recovered["objects"])
            with db.transaction():
                forward(db)
                if reverse(db) != restored:
                    raise ValueError("second projection differs")
            native(socket_dir, name, "verify")
            inventory(db, socket_dir, name, loaded=True)
            if reverse(db) != restored:
                raise ValueError("reads changed restored records")
            print(f"Verified {sum(map(len, restored.values()))} synthetic rows across "
                  f"{len(restored)} native tables and two fresh identity mappings", flush=True)
            if probe == "restart":
                native(socket_dir, name, "restart")
            native(socket_dir, name, "parity")
            inventory(db, socket_dir, name, loaded=True)
            if reverse(db) != restored:
                raise ValueError("client probe changed restored records")
            return name, recovered


@contextmanager
def postgres(folder, data):
    control = ["pg_ctl", "-D", data, "-w"]
    subprocess.run([*control, "start", "-l", Path(folder) / "postgres.log",
                    "-o", f"-p 5432 -c listen_addresses='' -k {folder}"], check=True)
    try:
        yield
    finally:
        subprocess.run([*control, "stop", "-m", "fast"], check=True)


def fingerprints(root):
    result = {}
    for path in root.rglob("*"):
        if path.is_symlink():
            raise ValueError("external storage is outside the synthetic cluster")
        if path.is_file():
            with path.open("rb") as stream:
                result[path.relative_to(root)] = hashlib.file_digest(stream, "sha256").digest()
    return result


def isolated_cluster(probe, server_bin):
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
        with postgres(folder, data):
            # Keep concurrent financial writes out of the history inventory.
            # Each module's cases use their own rows and observe blocked PostgreSQL writers.
            for races in RACE_TESTS:
                with fixture_db(folder) as (_, race_db):
                    subprocess.run(
                        ["cargo", "test", "--locked", "-p", "openbudget_kit_backend", "--features",
                         "history-rehearsal", "--lib", races, "--", "--ignored",
                         "--test-threads=1"],
                        cwd=HERE.parent, check=True,
                        env=dict(os.environ, HISTORY_SOCKET=folder, HISTORY_DB=race_db,
                                 RUST_MIN_STACK="16777216"),
                    )
            name, projection = run(folder, probe)

        # The first cluster has shut down. Never copy a running data directory.
        # Use the same local PostgreSQL build and a separate, empty destination.
        restored = Path(folder) / "cold-copy"
        expected = fingerprints(data)
        shutil.copytree(data, restored)
        if fingerprints(restored) != expected:
            raise ValueError("cold copy differs")
        with postgres(folder, restored):
            with psycopg.connect(dbname=name, host=folder, user="synthetic", port=5432,
                                 sslmode="disable", autocommit=True) as db:
                if db.execute("SELECT inet_server_addr(), current_setting('data_directory')").fetchone() != (
                        None, str(restored)):
                    raise RuntimeError("expected the isolated cold copy")
                db.execute("SET TIME ZONE 'UTC'")
                stage(db, projection["rows"], projection["objects"])
                inventory(db, folder, name, loaded=True)
                if reverse(db) != projection["rows"]:
                    raise ValueError("cold copy records differ")
                before_start = None
                if server_bin:
                    from application import verify_server
                    before_start = budget_counts(db)
                    verify_server(server_bin, folder, name)
                else:
                    native(folder, name, "restart")
                inventory(db, folder, name, loaded=True, before_start=before_start)
                if before_start is not None:
                    prove_looks(db, lambda: inventory(db, folder, name, loaded=True, before_start=before_start))
                if reverse(db) != projection["rows"]:
                    raise ValueError("cold restart changed restored history")
                print("Verified offline cluster copy, migration history, identity bindings and private objects")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--probe", choices=["restart", "parity"],
                        help="repeat startup once more or run the standard API checks")
    parser.add_argument("--server-bin", type=Path, help="also start the locally built app twice")
    args = parser.parse_args()
    isolated_cluster(args.probe, args.server_bin)
