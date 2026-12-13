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
EVIDENCE = ROOT / "migrations/20261213T133420_kept_files"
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


def setup(db, migrated=False, exercise_down=False):
    if not migrated:
        for line in (ROOT / "migrations/registry.txt").read_text().splitlines():
            if line and not line.startswith("#"):
                db.execute((ROOT / "migrations" / line / "migration.sql").read_text())
    if exercise_down:
        reference = ROOT / "migrations/20261213T141704_financial_reference"
        db.execute((reference / "down.sql").read_text())
        db.execute((EVIDENCE / "down.sql").read_text())
        db.execute((EVIDENCE / "migration.sql").read_text())
        db.execute((reference / "migration.sql").read_text())
    for name in ("inventory", "projection", "history", "financial", "archives", "fixture_tables"):
        db.execute(script(name))
    currencies = json.loads((ROOT / "crates/money/iso4217.json").read_text())["currencies"]
    with db.cursor().copy("COPY minor_units(code,exponent) FROM STDIN") as copy:
        for currency in currencies:
            copy.write_row((currency["code"], currency["exponent"]))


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
    db.execute("INSERT INTO retained_objects TABLE source_files; SELECT pg_temp.restore_spelling()")


def history_id(number):
    return f"ee000000-0000-4000-8000-{number:012}"


def original(number):
    """Produce two distinct, single-page synthetic PDFs without storing binaries in Git."""
    data = bytearray(f"%PDF-1.4\n% synthetic {number}\n".encode())
    offsets = []
    for n, body in enumerate(["/Type /Catalog /Pages 2 0 R", "/Type /Pages /Kids [3 0 R] /Count 1",
                              "/Type /Page /Parent 2 0 R /Resources << >> /MediaBox [0 0 300 400]"], 1):
        offsets.append(len(data))
        data.extend(f"{n} 0 obj\n<< {body} >>\nendobj\n".encode())
    start = len(data)
    data.extend(b"xref\n0 4\n0000000000 65535 f \n")
    for offset in offsets:
        data.extend(f"{offset:010} 00000 n \n".encode())
    data.extend(f"trailer\n<< /Size 4 /Root 1 0 R >>\nstartxref\n{start}\n%%EOF\n".encode())
    return bytes(data)


def audit_source(port, directory):
    with database(port) as (db, _):
        setup(db, exercise_down=True)
        # Independent fingerprints from 707c4b5, migration 20261213102931669-project-drafts,
        # definition_project.json. Sort the entire table list and converted
        # (table, column, isNullable, PostgreSQL type) tuples, using UTF-8.
        names = sorted(row[0] for row in db.execute("SELECT kind FROM inventory"))
        assert hashlib.sha256("\n".join(names).encode()).hexdigest() == (
            "7cb07ce02367edd2259ce4c31b2bf86c794c99419a8ca27baf09f06e607d4d7b")
        fields = sorted(db.execute("SELECT kind,field,optional,datatype FROM field_spec"))
        assert hashlib.sha256(json.dumps(fields, separators=(",", ":")).encode()).hexdigest() == (
            "497eae96b68c21b95f95673eb95cd9e9ed9df6f0a52c17b8cd1feea33b53bd4f")
        for number in (10, 11):
            db.execute("INSERT INTO retained_objects VALUES (%s,%s)",
                       [f"receipts/{BOOK}/{history_id(number)}", original(number)])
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
            "eb585833ebbf9898c675401ecbf20109d56f15d76eb45f6437472ab2238effa8")
        for field in ("descriptorNonce", "descriptorCiphertext", "lastSignature", "lastSyncError", "scanNetworks"):
            column = sql.Identifier(field)
            db.execute(sql.SQL("""UPDATE recovery_copy.wallet SET {}='[]'""").format(column))
            expect_failure(db, script("extract"), "wallet custody")
            assert db.execute("SELECT count(*) FROM source_rows").fetchone() == (0,)
            db.execute(sql.SQL("UPDATE recovery_copy.wallet SET {}=NULL").format(column))
        for change, undo, reason in [
            ("ALTER TABLE recovery_copy.payee RENAME TO lost", "ALTER TABLE recovery_copy.lost RENAME TO payee",
             "source table inventory"),
            ("ALTER TABLE recovery_copy.account ADD COLUMN unknown text",
             "ALTER TABLE recovery_copy.account DROP COLUMN unknown", "source column inventory"),
        ]:
            db.execute(change)
            expect_failure(db, script("extract"), reason)
            db.execute(undo)
        denied = db.execute("SELECT kind FROM inventory WHERE target IS NULL").fetchall()
        assert len(denied) == 15
        decisions = (ROOT.parent / "docs/recovery-decisions.md").read_text()
        # Simulate simultaneous blockers. Counts and dispositions are the
        # entire operator report. Unsupported values never enter the archive.
        with db.transaction(force_rollback=True):
            for index, (kind,) in enumerate(denied):
                assert f"| `{kind}` |" in decisions
                db.execute(sql.SQL("INSERT INTO {} SELECT gen_random_uuid() FROM generate_series(1,%s)").format(
                    sql.Identifier("recovery_copy", kind)), [index+1])
            report = db.execute("SELECT * FROM pg_temp.retention_counts()").fetchall()
            assert {k: n for k, n, _ in report} == {k: i+1 for i, (k,) in enumerate(denied)}
            assert len(set(reason for _, _, reason in report)) == len(denied)
            assert db.execute("SELECT count(*) FROM source_rows").fetchone() == (0,)
        print("Verified 15 distinct retention decisions without reading denied payloads")
        for (kind,) in denied:
            table = sql.Identifier("recovery_copy", kind)
            db.execute(sql.SQL("INSERT INTO {} VALUES (gen_random_uuid())").format(table))
            expect_failure(db, script("extract"), "blocked table " + kind)
            db.execute(sql.SQL("DELETE FROM {}").format(table))
        db.execute(script("extract"))
        return save(db, directory, {
            "source_rows": "SELECT * FROM source_rows ORDER BY kind,data->>'id'",
            "source_files": "SELECT * FROM source_files ORDER BY path",
            "source_json": "SELECT * FROM source_json ORDER BY kind,id,field",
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
    originals = {name: copy_out(db, "TABLE " + name) for name in ("source_files", "source_json")}
    for change, reason, reseal in [
        ("""UPDATE source_rows SET data=data||'{"lastSignature":"cursor"}' WHERE kind='wallet'""", "wallet custody", True),
        ("""UPDATE source_rows SET data=data||'{"syncStatus":"pending"}' WHERE kind='wallet'""", "wallet custody", True),
        ("""UPDATE source_rows SET data=data||'{"entityId":"20000000-0000-4000-8000-000000000001"}'
            WHERE kind='wallet'""", "cross-book parent", True),
        ("""UPDATE source_rows SET data=data||'{"quantityRaw":"1234499999999999999999"}'
            WHERE kind='wallet_holding' AND data->>'valueMinor'='1235'""", "holding quantity", True),
        ("""UPDATE source_rows SET data=data||'{"network":"bitcoinMainnet"}'
            WHERE kind='wallet_holding'""", "holding quantity", True),
        ("""UPDATE source_rows SET data=data||'{"spamVerdict":"clean"}' WHERE kind='wallet_holding'""", "wallet balance", True),
        ("""UPDATE source_rows SET data=data||'{"realizedPnlMinor":27}'
            WHERE kind='wallet_transaction'""", "wallet transaction", True),
        ("""UPDATE source_rows SET data=data||'{"userId":"00000000-0000-4000-8000-000000000002"}'
            WHERE kind='agent_usage_record' AND data->>'provider'='zen'""", "usage ownership", True),
        ("""UPDATE source_rows SET data=data||'{"costMicroUsd":1}' WHERE kind='agent_usage_record'""", "usage ownership", True),
        ("""UPDATE source_rows SET data=data||'{"cachedTokens":92}' WHERE kind='agent_usage_record'""", "usage ownership", True),
        ("""UPDATE source_rows SET data=data||'{"allowancePeriodEnd":"9999-01-01T00:00:00Z"}'
            WHERE kind='agent_usage_record' AND data->>'provider'='zen'""", "usage ownership", True),
        ("""UPDATE source_rows SET data=data||'{"valueMinor":1}' WHERE kind='account_valuation'""", "latest balance mismatch", True),
        ("""UPDATE source_rows SET data=data||'{"source":"wallet"}' WHERE kind='account_valuation'""", "valuation source", True),
        ("""UPDATE source_rows SET data=data||'{"reportingCurrencyCode":"XXX"}' WHERE kind='user_settings'""", "unmapped Kit records", True),
        ("""UPDATE source_rows SET data=data||'{"actorId":"00000000-0000-4000-8000-000000000002"}'
            WHERE kind='audit_event'""", "cross-book audit", True),
        ("DELETE FROM source_rows WHERE kind='fx_rate' AND data->>'currencyCode'='JPY'", "matching daily quotes", True),
        ("""UPDATE source_rows SET data=data||'{"rate":"2"}' WHERE kind='fx_rate' AND data->>'currencyCode'='USD'""",
         "invalid daily rate", True),
        ("""UPDATE source_rows SET data=data||'{"fxRate":"0.006"}' WHERE kind='transaction' AND data->>'fxRateSource'='market'""",
         "matching daily quotes", True),
        ("""UPDATE source_rows SET data=data||'{"fxRate":"0.006"}' WHERE kind='transaction' AND data->>'fxRateSource'='implied'""",
         "implied rate mismatch", True),
        ("""UPDATE source_rows SET data=data||'{"fxRate":"0.008"}' WHERE kind='journal_line' AND data->>'currencyCode'='JPY'""",
         "journal amount mismatch", True),
        ("""UPDATE source_rows SET data=data||jsonb_build_object('baseAmountMinor',
            CASE WHEN data->>'sortOrder'='0' THEN 151 ELSE 0 END)
            WHERE kind='transaction_line' AND data->>'transactionId'='aa000000-0000-4000-8000-000000000012'""",
         "split residue mismatch", True),
        ("""UPDATE source_rows SET data=data||jsonb_build_object('institutionId',gen_random_uuid()) WHERE kind='account'""",
         "invalid institution reference", True),
        ("""UPDATE source_rows SET data=data||'{"plaidAccountId":"synthetic"}' WHERE kind='account'""",
         "linked bank", True),
        ("DELETE FROM source_files", "digest mismatch", False),
        ("DELETE FROM source_files", "invalid original", True),
        ("INSERT INTO source_files VALUES ('unclaimed','bytes')", "invalid original", True),
        ("UPDATE source_files SET content=content||'x'::bytea", "invalid original", True),
        ("UPDATE source_json SET raw=raw||' '", "digest mismatch", False),
        ("DELETE FROM source_json", "missing JSON original", True),
        ("""UPDATE source_rows SET data=data||'{"paidMinor":0}' WHERE kind='invoice'""", "invoice totals", True),
        ("""UPDATE source_rows SET data=data||'{"grossMinor":3}' WHERE kind='invoice_line'""", "invoice totals", True),
        ("""UPDATE source_rows SET data=data||'{"transactionId":"50000000-0000-4000-8000-000000000003"}'
            WHERE kind='invoice_payment'""", "payment mismatch", True),
        ("""UPDATE source_rows SET data=data||'{"publicToken":"fixture"}' WHERE kind='invoice'""", "issuance", True),
        ("""UPDATE source_rows SET data=data||'{"remindersEnabled":true}' WHERE kind='invoice_profile'""", "delivery policy", True),
        ("""UPDATE source_rows SET data=data||'{"remindByEmail":true}' WHERE kind='notice'""", "unsupported profile", True),
        ("""UPDATE source_rows SET data=data||'{"expiresAt":"2025-01-01T00:00:00Z"}'
            WHERE kind='receipt_attachment'""", "invalid original", True),
        ("""UPDATE source_rows SET data=data||'{"mimeType":"image/jpeg"}'
            WHERE kind='receipt_attachment'""", "invalid original", True),
        ("""UPDATE source_rows SET data=data||'{"entityId":"20000000-0000-4000-8000-000000000002"}'
            WHERE kind='audit_event'""", "cross-book audit", True),
        ("""UPDATE source_rows SET data=data||'{"entityId":"20000000-0000-4000-8000-000000000002"}'
            WHERE kind='document_link'""", "cross-book history", True),
        ("""UPDATE source_rows SET data=data||'{"entityId":"20000000-0000-4000-8000-000000000002"}'
            WHERE kind='contact'""", "cross-book history", True),
        ("""UPDATE source_rows SET data=data||'{"status":"applying"}' WHERE kind='data_import'""", "unresolved import", True),
        ("""UPDATE source_rows SET data=data||'{"targetId":"20000000-0000-4000-8000-000000000002"}'
            WHERE kind='data_import_link'""", "invalid provenance", True),
        ("""UPDATE source_rows SET data=data||'{"status":"pending"}' WHERE kind='agent_proposal'""", "invalid private proposal", True),
        ("""UPDATE source_rows SET data=data||'{"userId":"00000000-0000-4000-8000-000000000002"}'
            WHERE kind='agent_proposal'""", "invalid private proposal", True),
        ("DELETE FROM source_manifest WHERE kind='invoice'", "digest mismatch", False),
        ("DELETE FROM source_rows WHERE kind='payee'", "digest mismatch", False),
        ("""UPDATE source_rows SET data=data||'{"name":"Different"}' WHERE kind='payee'""", "digest mismatch", False),
        ("INSERT INTO source_rows VALUES ('unmapped', '{}')", "unsupported table", False),
        ("""UPDATE source_rows SET data=data||'{"balanceMinor":21}' WHERE kind='account' AND data->>'balanceSource'='transactions'""", "register does not reconcile", True),
        ("""UPDATE source_rows SET data=data||'{"allocatedMinor":9007199254740992}' WHERE kind='budget_template_line'""", "unsafe minor units", True),
        ("""UPDATE source_rows SET data=data||'{"entityId":"20000000-0000-4000-8000-000000000002"}' WHERE kind='budget_template'""", "cross-book template", True),
        ("""UPDATE source_rows SET data=data||'{"targetMinor":14999}' WHERE kind='life_goal'""", "invalid goal", True),
        ("""UPDATE source_rows SET data=data||jsonb_build_object('postedBy',gen_random_uuid()) WHERE kind='journal'""", "unmapped identity", True),
        ("""UPDATE source_rows SET data=data||'{"entityId":"20000000-0000-4000-8000-000000000002"}' WHERE kind='agent_conversation'""", "outside owner membership", True),
        ("""UPDATE source_rows SET data=data||'{"entityId":"20000000-0000-4000-8000-000000000002"}' WHERE kind='recurring_transaction'""", "cross-book parent", True),
        ("""UPDATE source_rows SET data=data||'{"creditMinor":9,"baseCreditMinor":9}' WHERE kind='journal_line' AND data->>'lineNumber'='2'""", "journal does not balance", True),
        ("""UPDATE source_rows SET data=data||'{"toTransactionId":"50000000-0000-4000-8000-000000000002"}' WHERE kind='transfer' AND data->>'id' LIKE 'e%'""", "transfer leg", True),
        ("""UPDATE source_rows SET data=data||'{"currencyCode":"EUR"}' WHERE kind='account'""", "FX reconciliation", True),
        ("""UPDATE source_rows SET data=data||'{"revision":0}' WHERE kind='project_draft'""", "invalid project snapshot", True),
        ("DELETE FROM source_rows WHERE kind='agent_conversation'", "orphan message", True),
        ("""UPDATE source_rows SET data=data||'{"baseAmountMinor":100}' WHERE kind='transaction_line'""", "split totals", True),
    ]:
        db.execute(change)
        if reseal:
            db.execute("TRUNCATE source_manifest; INSERT INTO source_manifest TABLE received_manifest")
        expect_failure(db, script("forward"), reason)
        assert db.execute("SELECT (SELECT count(*) FROM books)+(SELECT count(*) FROM entries)+(SELECT count(*) FROM memberships)+(SELECT count(*) FROM book_files)").fetchone() == (0,)
        db.execute("TRUNCATE source_rows,source_manifest,source_json,source_files")
        for name, contents in originals.items():
            copy_in(db, name, contents)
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
    expect_failure(db, "UPDATE entries SET payload='{}' WHERE kind='audit'", "append-only")
    expect_failure(db, "DELETE FROM entries WHERE kind='audit'", "append-only")
    expect_failure(db, (ROOT / "migrations/20261213T141704_financial_reference/down.sql").read_text(),
                   "archive financial references")
    expect_failure(db, (EVIDENCE / "down.sql").read_text(), "preserve evidence")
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
        for table in ("identity_map", "source_files", "source_json"):
            copy_in(check, table, copy_out(db, "TABLE " + table))
        copy_in(check, "source_rows", copy_out(db, "TABLE candidate"))
        provision(check)
        restore_copy(check)
        check.execute("TRUNCATE source_rows,source_files,source_json")
        check.execute(script("extract"))
        check.execute(script("forward"))
        return copy_out(check, "TABLE reconstructed")


def freeze(db, directory):
    for table, kind, path in (("personal_records", "usageHistory", "{model}"),
                              ("entries", "wallet", "{transactions,0,memo}")):
        relation = sql.Identifier(table)
        key, original = db.execute(sql.SQL("SELECT id,payload FROM {} WHERE kind=%s LIMIT 1").format(
            relation), [kind]).fetchone()
        db.execute(sql.SQL("""UPDATE {} SET payload=jsonb_set(payload::jsonb,%s,'"changed"')::text
                              WHERE id=%s""").format(relation), [path, key])
        expect_failure(db, script("plan_replay"), "unsupported changes")
        db.execute(sql.SQL("UPDATE {} SET payload=%s WHERE id=%s").format(relation), [original, key])
    db.execute("""UPDATE entries SET payload=(payload::jsonb||'{"yes":false}')::text WHERE kind='preference'""")
    expect_failure(db, script("plan_replay"), "inconsistent derived fields")
    db.execute("""UPDATE entries SET payload=(payload::jsonb||'{"yes":true}')::text WHERE kind='preference'""")
    db.execute("""UPDATE personal_records SET payload=(payload::jsonb||'{"privateGuide":false}')::text
                  WHERE kind='settings' AND payload::jsonb->>'privateGuide'='true'""")
    expect_failure(db, script("plan_replay"), "unsupported changes")
    db.execute("""UPDATE personal_records SET payload=(payload::jsonb||'{"privateGuide":true}')::text
                  WHERE kind='settings' AND account_id::text LIKE '%2'""")
    db.execute("UPDATE daily_rates SET day='2026-01-20' WHERE day='2026-01-10'")
    expect_failure(db, script("plan_replay"), "invalid daily rate")
    db.execute("UPDATE daily_rates SET day='2026-01-10' WHERE day='2026-01-20'")
    db.execute("""UPDATE institutions SET payload=(payload::jsonb||'{"name":"Changed"}')::text
                  WHERE slug='local-mutual'""")
    expect_failure(db, script("plan_replay"), "unsupported changes")
    db.execute("""UPDATE institutions SET payload=(payload::jsonb||'{"name":"Local Mutual"}')::text
                  WHERE slug='local-mutual'""")
    db.execute("UPDATE memberships SET role='admin'")
    expect_failure(db, script("plan_replay"), "unsupported changes")
    db.execute("UPDATE memberships SET role='viewer'")
    tx, original = db.execute("""SELECT id,payload FROM entries WHERE kind='transaction'
                                  AND payload::jsonb->>'description'='Fixture food'""").fetchone()
    db.execute("""UPDATE entries SET payload=(payload::jsonb||'{"date":"2025-12-01","fxRateDate":"2025-12-01"}')::text WHERE id=%s""", [tx])
    expect_failure(db, script("plan_replay"), "locked, posted")
    db.execute("UPDATE entries SET payload=%s WHERE id=%s", [original, tx])
    file_id, content = db.execute("SELECT id,content FROM book_files LIMIT 1").fetchone()
    db.execute("""UPDATE book_files SET content='changed',digest=encode(sha256('changed'::bytea),'hex')
                  WHERE id=%s""", [file_id])
    expect_failure(db, script("plan_replay"), "invalid original")
    db.execute("""UPDATE book_files SET content=%s,digest=encode(sha256(%s),'hex')
                  WHERE id=%s""", [content, content, file_id])
    db.execute(script("plan_replay"))
    changes = dict(db.execute("""SELECT kind,count(*) FROM changes GROUP BY kind""").fetchall())
    assert changes["category"] == changes["monthly_allocation"] == 1
    assert changes["transaction_line"] in (1, 4)
    assert (changes["transaction"],changes["account"]) == ((2, 3) if changes["transaction_line"] == 4 else (1, 1))
    if changes["transaction_line"] == 4:
        assert changes["account_valuation"] == changes["user_settings"] == 1
        assert changes["project_draft"] == changes["ledger_period_lock"] == changes["audit_event"] == 1
        assert changes["document_link"] == changes["receipt_attachment"] == 1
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
        for table in ("books", "entries", "memberships", "book_files", "personal_records", "daily_rates", "institutions", "institution_locations"):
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

        db.execute("UPDATE retained_objects SET content=content||'x'::bytea")
        expect_failure(db, script("apply_replay"), "restored originals diverged")
        db.execute("TRUNCATE retained_objects; INSERT INTO retained_objects TABLE source_files")
        db.execute("UPDATE recovery_copy.notice SET steps=steps::jsonb::json")
        expect_failure(db, script("apply_replay"), "restored originals diverged")
        db.execute("SELECT pg_temp.restore_spelling()")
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
        assert db.execute('SELECT sum("balanceMinor") FROM recovery_copy.account WHERE "onBudget"').fetchone() == (11445,)
        assert db.execute("""SELECT "balanceMinor" FROM recovery_copy.account WHERE "currencyCode"='JPY'""").fetchone() == (
            150 if release else 152,)
        assert db.execute("""SELECT rate FROM recovery_copy.fx_rate WHERE "currencyCode"='GBP'
                             ORDER BY "rateDate" LIMIT 1""").fetchone() == ("0.7500",)
        assert db.execute('SELECT sum("costMicroUsd") FROM recovery_copy.agent_usage_record').fetchone() == (1105,)
        assert db.execute("SELECT address FROM recovery_copy.wallet").fetchone() == ("fixture-address-never-send",)
        assert db.execute("""SELECT "rawJson",memo FROM recovery_copy.wallet_transaction WHERE slot=9""").fetchone() == (
            '{"fixture":"source-only"}', "Keep this note")
        assert db.execute('SELECT "allocatedMinor" FROM recovery_copy.monthly_allocation').fetchone() == (6000,)
        assert db.execute("SELECT count(*) FROM recovery_copy.category WHERE id=%s", [UNUSED]).fetchone() == (0,)
        assert db.execute('SELECT count(*) FROM recovery_copy."transaction"').fetchone() == (8 if release else 7,)
        expect_failure(db, script("apply_replay"), "restored copy diverged")
        print("Verified cold logical restore, independent second conversion and guarded reverse replay")
        if release:
            assert db.execute("""SELECT "actorId" FROM recovery_copy.audit_event
                            WHERE action='lockSet'""").fetchone() == (uuid.UUID("00000000-0000-4000-8000-000000000001"),)
            assert db.execute("SELECT count(*) FROM recovery_copy.document_link").fetchone() == (2,)
            from release_check import application, verify_replayed
            db.execute("TRUNCATE source_rows,source_manifest,source_files,source_json")
            db.execute(script("extract"))
            with database(port) as (check, url), application(url) as client:
                setup(check, migrated=True)
                for table in ("identity_map", "source_rows", "source_manifest", "source_files", "source_json"):
                    copy_in(check, table, copy_out(db, "TABLE " + table))
                provision(check)
                check.execute(script("forward"))
                verify_replayed(client)


def refuse_linked_state(port, directory, receipt):
    # A separate database. The candidate must never be constructed from this copy.
    with database(port) as (db, _):
        setup(db)
        load(db, directory, receipt)
        restore_copy(db)
        db.execute("TRUNCATE source_rows,source_json,source_files,source_manifest")
        db.execute(script("linked_state"))
        counts = db.execute("SELECT kind,quantity FROM pg_temp.retention_counts() WHERE quantity>0").fetchall()
        assert dict(counts) == {"agent_usage_reservation": 1, "wallet_network_state": 1}
        expect_failure(db, script("extract"), "blocked table agent_usage_reservation")
        assert db.execute("SELECT count(*) FROM source_rows").fetchone() == (0,)
        assert db.execute("SELECT count(*) FROM source_manifest").fetchone() == (0,)
        print("Verified linked scanner and settled reservation stop extraction before copying records")


def run(port, release=False):
    with tempfile.TemporaryDirectory() as folder:
        directory = Path(folder)
        receipt = audit_source(port, directory)
        refuse_linked_state(port, directory, receipt)
        with database(port) as (db, url):
            if release:
                from release_check import application, exercise
                with application(url) as client:
                    setup(db, migrated=True)
                    restore(db, directory, receipt)
                    exercise(client, db)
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
