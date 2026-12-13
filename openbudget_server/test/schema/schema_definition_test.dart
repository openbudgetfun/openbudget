import 'dart:io';

import 'package:test/test.dart';

void main() {
  final migrations =
      Directory('migrations').listSync().whereType<Directory>().toList()
        ..sort((a, b) => a.path.compareTo(b.path));
  // The newest definition.sql is the full current schema; older ones are
  // history.
  final sql = File('${migrations.last.path}/definition.sql').readAsStringSync();
  final multichain = migrations.singleWhere(
    (m) => m.path.endsWith('multichain-wallet-schema'),
  );
  final journalOrder = migrations.singleWhere(
    (m) => m.path.endsWith('journal-line-order'),
  );
  final readerUsage = migrations.singleWhere(
    (m) => m.path.endsWith('reader-usage'),
  );
  final receiptInbox = migrations.singleWhere(
    (m) => m.path.endsWith('receipt-inbox'),
  );
  final receiptImage = migrations.singleWhere(
    (m) => m.path.endsWith('receipt-image'),
  );
  final receiptStorage = migrations.singleWhere(
    (m) => m.path.endsWith('receipt-storage'),
  );
  final agentOAuth = migrations.singleWhere(
    (m) => m.path.endsWith('agent-oauth-connections'),
  );
  final lifePreferences = migrations.singleWhere(
    (m) => m.path.endsWith('life-preferences'),
  );
  final imaginedFutures = migrations.singleWhere(
    (m) => m.path.endsWith('imagined-futures'),
  );
  final lifeGoals = migrations.singleWhere(
    (m) => m.path.endsWith('life-goals'),
  );
  final invoices = migrations.singleWhere(
    (m) => m.path.endsWith('-invoices'),
  );
  final finesAndDeadlines = migrations.singleWhere(
    (m) => m.path.endsWith('fines-and-deadlines'),
  );
  final agentViews = migrations.singleWhere(
    (m) => m.path.endsWith('agent-views'),
  );
  final scannedDocuments = migrations.singleWhere(
    (m) => m.path.endsWith('scanned-documents'),
  );
  final entityMembers = migrations.singleWhere(
    (m) => m.path.endsWith('entity-members'),
  );
  final privateAi = migrations.singleWhere(
    (m) => m.path.endsWith('private-ai'),
  );
  final tables = RegExp(r'CREATE TABLE "([^\"]+)" \(([\s\S]*?)\n\);')
      .allMatches(sql)
      .where((m) => !m[1]!.startsWith('serverpod_'))
      .toList();
  String tableSql(String name) => tables.singleWhere((m) => m[1] == name)[2]!;

  test(
    'the schema reset, multichain, journal order, citations, preview window, '
    'receipt attachment, reader usage, receipt inbox, receipt image, '
    'receipt storage, agent OAuth, life preferences, life goals, invoices, '
    'imagined futures, fines and deadlines, agent views, scanned documents, '
    'data import, entity members, private AI and project drafts, in order',
    () {
      expect(migrations, hasLength(23));
      expect(migrations[0].path, endsWith('schema-reset'));
      expect(migrations[1].path, endsWith('multichain-wallet-schema'));
      expect(migrations[2].path, endsWith('journal-line-order'));
      expect(migrations[3].path, endsWith('money-guide-citations'));
      expect(migrations[4].path, endsWith('wallet-preview-rate-window'));
      expect(migrations[5].path, endsWith('receipt-attachment'));
      expect(migrations[6], readerUsage);
      expect(migrations[7], receiptInbox);
      expect(migrations[8], receiptImage);
      expect(migrations[9], receiptStorage);
      expect(migrations[10], agentOAuth);
      expect(migrations[11], lifePreferences);
      expect(migrations[12], lifeGoals);
      expect(migrations[13], invoices);
      expect(migrations[14], imaginedFutures);
      expect(migrations[15], finesAndDeadlines);
      expect(migrations[16], agentViews);
      expect(migrations[17], scannedDocuments);
      expect(migrations[18].path, endsWith('data-import'));
      expect(migrations[19], entityMembers);
      expect(migrations[20], privateAi);
      expect(migrations[21].path, endsWith('project-drafts'));
      expect(migrations[22].path, endsWith('planned-purchases'));
      expect(tableSql('purchase_decision'), contains('"revision" bigint'));
      expect(tableSql('project_draft'), contains('"revision" bigint'));
    },
  );

  test(
    'the scanned documents migration is additive and links cascade with '
    'their document, transaction and account',
    () {
      final migrationSql = File(
        '${scannedDocuments.path}/migration.sql',
      ).readAsStringSync();
      expect(migrationSql, isNot(contains('DROP ')));
      expect(
        migrationSql,
        contains(
          'ALTER TABLE "receipt_attachment" ADD COLUMN "read" boolean '
          'NOT NULL DEFAULT false;',
        ),
      );
      for (final column in ['"title" text', '"pageCount" bigint']) {
        expect(tableSql('receipt_attachment'), contains(column));
      }
      final links = tableSql('document_link');
      expect(links, contains('"documentId" uuid NOT NULL'));
      expect(links, contains('"transactionId" uuid,'));
      expect(links, contains('"accountId" uuid,'));
      for (final target in [
        'receipt_attachment',
        'transaction',
        'account',
      ]) {
        expect(
          sql,
          matches(
            RegExp(
              'ALTER TABLE ONLY "document_link"[^;]*REFERENCES "$target"'
              r'\("id"\)[^;]*ON DELETE CASCADE',
            ),
          ),
        );
      }
    },
  );

  test('the invoices migration only adds tables and keeps numbers unique', () {
    final migrationSql = File(
      '${invoices.path}/migration.sql',
    ).readAsStringSync();
    expect(migrationSql, isNot(contains('DROP ')));
    for (final table in [
      'contact',
      'invoice',
      'invoice_line',
      'invoice_payment',
      'invoice_delivery',
      'invoice_profile',
    ]) {
      expect(sql, contains('CREATE TABLE "$table" ('));
    }
    expect(
      sql,
      contains(
        'CREATE UNIQUE INDEX "invoice_entity_number_unique_idx" '
        'ON "invoice" USING btree ("entityId", "number");',
      ),
    );
  });

  test('the fines and deadlines migration only adds the notice table', () {
    final migrationSql = File(
      '${finesAndDeadlines.path}/migration.sql',
    ).readAsStringSync();
    expect(migrationSql, contains('CREATE TABLE "notice" ('));
    expect(migrationSql, isNot(contains('DROP ')));
    final notice = tableSql('notice');
    for (final column in [
      '"entityId" uuid NOT NULL',
      '"kind" text NOT NULL',
      "\"status\" text NOT NULL DEFAULT 'open'::text",
      '"steps" json',
    ]) {
      expect(notice, contains(column));
    }
  });

  test('the agent views migration only adds its table', () {
    final migrationSql = File(
      '${agentViews.path}/migration.sql',
    ).readAsStringSync();
    expect(migrationSql, contains('CREATE TABLE "agent_view"'));
    expect(migrationSql, isNot(contains('DROP TABLE')));
    expect(tableSql('agent_view'), contains('"expiresAt" timestamp'));
  });

  test('the private AI migration only adds two columns with safe defaults', () {
    final migrationSql = File(
      '${privateAi.path}/migration.sql',
    ).readAsStringSync();
    expect(migrationSql, isNot(contains('DROP ')));
    expect(
      migrationSql,
      contains('ALTER TABLE "entitlement" ADD COLUMN "planId" text;'),
    );
    expect(
      migrationSql,
      contains(
        'ALTER TABLE "user_settings" ADD COLUMN '
        '"privateGuide" boolean NOT NULL DEFAULT false;',
      ),
    );
  });

  test('the entity members migration only adds the two new tables', () {
    final migrationSql = File(
      '${entityMembers.path}/migration.sql',
    ).readAsStringSync();
    expect(migrationSql, isNot(contains('DROP ')));
    expect(migrationSql, isNot(contains('ALTER TABLE "entity" ')));
    expect(tableSql('entity_member'), contains('"role" text NOT NULL'));
    expect(tableSql('entity_invite'), contains('"tokenHash" text NOT NULL'));
    expect(
      sql,
      contains(
        'CREATE UNIQUE INDEX "entity_member_entity_user_unique_idx" ON '
        '"entity_member" USING btree ("entityId", "userId");',
      ),
    );
  });

  test(
    'the agent OAuth migration is additive and keeps tokens below write',
    () {
      final migrationSql = File(
        '${agentOAuth.path}/migration.sql',
      ).readAsStringSync();
      expect(
        migrationSql,
        contains(
          'ALTER TABLE "agent_access_token" ADD COLUMN '
          '"canWrite" boolean NOT NULL DEFAULT false;',
        ),
      );
      expect(migrationSql, isNot(contains('DROP ')));
      for (final table in [
        'agent_oauth_client',
        'agent_oauth_request',
        'agent_oauth_grant',
      ]) {
        expect(sql, contains('CREATE TABLE "$table" ('));
      }
      expect(
        tableSql('agent_oauth_grant'),
        contains('"refreshTokenHash" text NOT NULL'),
      );
    },
  );

  test('reader holds have unique attempts and preserve legacy usage rows', () {
    expect(
      tableSql('agent_usage_reservation'),
      contains('"reservedMicroUsd" bigint NOT NULL'),
    );
    expect(
      sql,
      contains(
        'CREATE UNIQUE INDEX "agent_usage_reservation_attempt_idx" ON '
        '"agent_usage_reservation" USING btree ("attemptId");',
      ),
    );
    final migrationSql = File(
      '${readerUsage.path}/migration.sql',
    ).readAsStringSync();
    expect(
      migrationSql,
      contains(
        'ALTER TABLE "agent_usage_record" ADD COLUMN '
        '"allowancePeriodStart" timestamp without time zone;',
      ),
    );
  });

  test('the receipt image migration is additive and defaults prior rows', () {
    final migrationSql = File(
      '${receiptImage.path}/migration.sql',
    ).readAsStringSync();
    expect(
      migrationSql,
      contains(
        'ALTER TABLE "receipt_attachment" ADD COLUMN "optimized" boolean '
        'NOT NULL DEFAULT false;',
      ),
    );
    expect(
      migrationSql,
      contains(
        'ALTER TABLE "receipt_attachment" ADD COLUMN "originalSizeBytes" bigint;',
      ),
    );
    expect(migrationSql, isNot(contains('DROP ')));
    expect(migrationSql, isNot(contains('UPDATE "receipt_attachment"')));
  });

  test('the receipt storage migration adds a nullable object path', () {
    expect(
      tableSql('receipt_attachment'),
      contains('"storagePath" text'),
    );

    final migrationSql = File(
      '${receiptStorage.path}/migration.sql',
    ).readAsStringSync();
    expect(
      migrationSql,
      contains(
        'ALTER TABLE "receipt_attachment" ADD COLUMN "storagePath" text;',
      ),
    );
    expect(migrationSql, isNot(contains('DROP ')));
    expect(migrationSql, isNot(contains('UPDATE "receipt_attachment"')));
  });

  test('the receipt inbox migration adds explicit state and an entity index', () {
    const stagedColumn = '"inboxUpload" boolean NOT NULL DEFAULT false';
    const keptColumn = '"inboxKeptAt" timestamp without time zone';
    const index =
        'CREATE INDEX "receipt_attachment_inbox_idx" '
        'ON "receipt_attachment" USING btree ("entityId", "inboxUpload", "inboxKeptAt", "id");';
    expect(tableSql('receipt_attachment'), contains(stagedColumn));
    expect(tableSql('receipt_attachment'), contains(keptColumn));
    expect(sql, contains(index));

    final migrationSql = File('${receiptInbox.path}/migration.sql')
        .readAsStringSync();
    expect(migrationSql, contains('ADD COLUMN $stagedColumn;'));
    expect(migrationSql, contains('ADD COLUMN $keptColumn;'));
    expect(migrationSql, contains(index));
    expect(migrationSql, isNot(contains('DROP ')));
    expect(migrationSql, isNot(contains('UPDATE "receipt_attachment"')));
  });

  test('no legacy root or wallet tables', () {
    final names = tables.map((m) => m[1]).toSet();
    expect(
      names,
      containsAll([
        'entity',
        'account',
        'transaction',
        'transaction_line',
        'transfer',
        'account_valuation',
        'monthly_allocation',
        'fx_rate',
        'wallet',
        'audit_event',
      ]),
    );
    for (final old in [
      'budget',
      'fx_rate_entry',
      'fx_rate_snapshot',
      'solana_wallet',
      'wallet_connection',
      'ledger_audit_event',
    ]) {
      expect(names, isNot(contains(old)));
    }
  });

  test(
    'the newest definition has the multichain wallet tables and columns',
    () {
      final names = tables.map((m) => m[1]).toSet();
      expect(names, contains('wallet_network_state'));
      expect(
        tableSql('wallet_network_state'),
        contains('"historyCursor" text'),
      );
      expect(
        tableSql('wallet_holding'),
        contains('"network" text NOT NULL'),
      );
      expect(
        tableSql('wallet_holding'),
        contains("\"position\" text NOT NULL DEFAULT 'available'::text"),
      );
      expect(
        tableSql('wallet_holding'),
        contains("\"spamVerdict\" text NOT NULL DEFAULT 'clean'::text"),
      );
      expect(
        tableSql('wallet_transaction'),
        contains('"network" text NOT NULL'),
      );
      expect(tableSql('wallet'), contains('"scanNetworks" json'));
      expect(tableSql('wallet'), contains('"descriptorCiphertext" text'));
      expect(tableSql('wallet'), contains('"descriptorNonce" text'));
    },
  );

  test('the multichain indexes are in the newest definition', () {
    expect(
      sql,
      contains(
        'CREATE UNIQUE INDEX "wallet_holding_wallet_asset_unique_idx" ON '
        '"wallet_holding" USING btree '
        '("walletId", "network", "assetId", "position");',
      ),
    );
    expect(
      sql,
      contains(
        'CREATE INDEX "wallet_holding_asset_idx" ON "wallet_holding" '
        'USING btree ("network", "assetId");',
      ),
    );
    expect(
      sql,
      contains(
        'CREATE UNIQUE INDEX "wallet_transaction_wallet_signature_unique_idx" '
        'ON "wallet_transaction" USING btree '
        '("walletId", "network", "signature");',
      ),
    );
    expect(
      sql,
      contains(
        'CREATE UNIQUE INDEX "wallet_network_state_wallet_network_unique_idx" '
        'ON "wallet_network_state" USING btree ("walletId", "network");',
      ),
    );
  });

  test('the multichain migration backfills holdings and transactions', () {
    final migrationSql = File(
      '${multichain.path}/migration.sql',
    ).readAsStringSync();
    for (final entry in [
      ('wallet_holding', 'h'),
      ('wallet_transaction', 't'),
    ]) {
      final (table, alias) = entry;
      expect(
        migrationSql,
        contains('ALTER TABLE "$table" ADD COLUMN "network" text;'),
        reason: 'the column is added nullable so existing rows survive',
      );
      expect(
        migrationSql,
        contains(
          'UPDATE "$table" AS $alias SET "network" = w."network"\n'
          '  FROM "wallet" AS w WHERE $alias."walletId" = w."id";',
        ),
        reason: '$table is backfilled from its wallet',
      );
      expect(
        migrationSql,
        contains('ALTER TABLE "$table" ALTER COLUMN "network" SET NOT NULL;'),
      );
    }
    expect(migrationSql, isNot(contains('DROP TABLE')));
  });

  test('the journal order migration backfills line numbers', () {
    final migrationSql = File(
      '${journalOrder.path}/migration.sql',
    ).readAsStringSync();
    expect(
      migrationSql,
      contains('ALTER TABLE "journal_line" ADD COLUMN "lineNumber" bigint;'),
      reason: 'the column is added nullable so existing rows survive',
    );
    expect(
      migrationSql,
      contains(
        'ROW_NUMBER() OVER (PARTITION BY "journalId" ORDER BY "id") - 1',
      ),
      reason: 'existing lines are numbered 0..n-1 in id order',
    );
    expect(
      migrationSql,
      contains(
        'ALTER TABLE "journal_line" ALTER COLUMN "lineNumber" SET NOT NULL;',
      ),
    );
    expect(
      migrationSql,
      contains(
        'ALTER TABLE "journal_line" ALTER COLUMN "lineNumber" SET DEFAULT 0;',
      ),
    );
    expect(
      sql,
      contains(
        'CREATE UNIQUE INDEX "journal_line_journal_line_number_idx" ON '
        '"journal_line" USING btree ("journalId", "lineNumber");',
      ),
      reason:
          'the newest definition carries the unique (journalId, '
          'lineNumber) index',
    );
    expect(migrationSql, isNot(contains('DROP TABLE')));
  });

  test('the preview window table is in the newest definition', () {
    expect(
      tableSql('wallet_preview_rate_window'),
      contains('"requestCount" bigint NOT NULL'),
    );
    expect(
      tableSql('wallet_preview_rate_window'),
      contains('"windowStart" timestamp without time zone NOT NULL'),
    );
    expect(
      sql,
      contains(
        'CREATE UNIQUE INDEX "wallet_preview_rate_window_user_unique_idx" ON '
        '"wallet_preview_rate_window" USING btree ("userId");',
      ),
      reason: 'the unique userId row is what ON CONFLICT serialises on',
    );
  });

  test('all OpenBudget primary keys are UUIDs', () {
    expect(tables, isNotEmpty);
    for (final table in tables) {
      expect(table[2], contains('"id" uuid'), reason: table[1]);
    }
  });
  test(
    'OpenBudget minor amounts are bigint and no table stores double precision',
    () {
      var amounts = 0;
      for (final table in tables) {
        expect(table[2], isNot(contains('double precision')), reason: table[1]);
        for (final amount in RegExp(
          r'"(\w*Minor)" ([a-z]+)',
        ).allMatches(table[2]!)) {
          amounts++;
          expect(amount[2], 'bigint', reason: '${table[1]}.${amount[1]}');
        }
      }
      expect(amounts, greaterThan(20));
    },
  );
  test(
    'ownership cascades and protective references are in the definition',
    () {
      final constraints = RegExp(
        r'ALTER TABLE ONLY "([^\"]+)"[\s\S]*?FOREIGN KEY\s*\("([^\"]+)"\)[\s\S]*?ON DELETE ([A-Z ]+?)(?:;|\s+ON UPDATE)',
      ).allMatches(sql).toList();
      expect(constraints, isNotEmpty);
      for (final constraint in constraints) {
        final column = constraint[2]!;
        final action = constraint[3]!.trim();
        if (column == 'entityId') {
          expect(action, 'CASCADE', reason: constraint[1]);
        }
        if (column == 'ownerId') {
          expect(action, 'RESTRICT', reason: constraint[1]);
        }
      }
    },
  );
}
