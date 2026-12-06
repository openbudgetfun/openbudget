/// Turns one-row-per-transaction exports into a [MigrationBundle].
///
/// Monarch, Copilot, Mint, Rocket Money, Lunch Money, Goodbudget and YNAB's
/// register all export a flat table: account name, date, amount, payee,
/// category and sometimes a parent category. [FlatRowBuilder] makes the
/// accounts and envelopes those names describe, keeps income in Ready to
/// Assign, and pairs the two sides of a transfer between imported accounts
/// into one transfer. A transfer whose other side is not in the file stays a
/// plain transaction with no envelope.
library;

import 'dart:convert';

import 'package:crypto/crypto.dart';
import 'package:openbudget_core/src/generated/account_kind.dart';
import 'package:openbudget_core/src/migration/migration_bundle.dart';

/// What a flat row is.
enum FlatRowKind {
  /// Spending or a refund, with its envelope.
  regular,

  /// Money in that goes to Ready to Assign.
  income,

  /// One side of a move between the person's accounts.
  transfer,
}

/// One part of a split row.
final class FlatPart {
  /// Creates a part.
  const FlatPart({
    required this.amountMinor,
    this.group,
    this.category,
    this.income = false,
    this.memo,
  });

  /// Signed minor units.
  final int amountMinor;

  /// Envelope group name.
  final String? group;

  /// Envelope name.
  final String? category;

  /// Whether this part is income.
  final bool income;

  /// The part's memo.
  final String? memo;
}

/// One transaction as an export wrote it.
final class FlatRow {
  /// Creates a row.
  const FlatRow({
    required this.line,
    required this.account,
    required this.date,
    required this.amountMinor,
    this.kind = FlatRowKind.regular,
    this.payee,
    this.memo,
    this.group,
    this.category,
    this.clearing = MigrationClearing.cleared,
    this.sourceId,
    this.counterAccount,
    this.parts = const [],
    this.currencyCode,
  });

  /// The file line, for notes.
  final int line;

  /// The account's name.
  final String account;

  /// Calendar date, UTC midnight.
  final DateTime date;

  /// Signed minor units: negative is money out.
  final int amountMinor;

  /// Regular, income or a transfer side.
  final FlatRowKind kind;

  /// The payee or merchant.
  final String? payee;

  /// The note.
  final String? memo;

  /// Envelope group name; null puts the envelope in the app's own group.
  final String? group;

  /// Envelope name; null is uncategorised.
  final String? category;

  /// How far it had got with the bank.
  final MigrationClearing clearing;

  /// The app's own id for the row, when the export has one.
  final String? sourceId;

  /// For a transfer, the other account's name when the export says it.
  final String? counterAccount;

  /// Split parts; empty means one part for the whole amount.
  final List<FlatPart> parts;

  /// The row's currency when the export has a currency column.
  final String? currencyCode;
}

/// Builds a [MigrationBundle] from [FlatRow]s.
final class FlatRowBuilder {
  /// Creates a builder for [source].
  FlatRowBuilder(this.source, {this.defaultGroup});

  /// The app the rows came from.
  final MigrationSource source;

  /// The group for envelopes whose rows name no group.
  final String? defaultGroup;

  /// Notes collected while reading.
  final notes = MigrationNotes();

  /// Known account kinds by account name, from exports that say them.
  final accountKinds = <String, AccountKind>{};

  /// Accounts known to be outside the plan.
  final offBudgetAccounts = <String>{};

  final _rows = <FlatRow>[];
  final _allocations = <MigrationAllocation>[];
  final _groups = <String, MigrationCategoryGroup>{};
  final _envelopes = <String, MigrationEnvelope>{};

  /// Adds a row.
  void add(FlatRow row) => _rows.add(row);

  /// Adds an envelope even when no transaction uses it.
  String envelope(String? group, String category, {bool hidden = false}) {
    final groupName = _clean(group) ?? defaultGroup ?? 'Imported';
    final groupId = 'group:${_fold(groupName)}';
    _groups.putIfAbsent(
      groupId,
      () => MigrationCategoryGroup(sourceId: groupId, name: groupName),
    );
    final id = 'envelope:${_fold(groupName)}/${_fold(category)}';
    _envelopes.putIfAbsent(
      id,
      () => MigrationEnvelope(
        sourceId: id,
        groupSourceId: groupId,
        name: category.trim(),
        hidden: hidden,
      ),
    );
    return id;
  }

  /// Adds a monthly assignment for an envelope made by [envelope].
  void allocate(String envelopeId, int month, int amountMinor) {
    if (amountMinor == 0) return;
    _allocations.add(
      MigrationAllocation(
        envelopeSourceId: envelopeId,
        month: month,
        amountMinor: amountMinor,
      ),
    );
  }

  /// Builds the bundle, pairing transfers within [transferWindowDays].
  MigrationBundle build({
    String? currencyCode,
    int transferWindowDays = 3,
    String scope = '',
  }) {
    final accounts = <String, MigrationAccount>{};
    final names = <String>{for (final row in _rows) row.account};
    final currencies = <String, String>{};
    for (final row in _rows) {
      final code = row.currencyCode;
      if (code != null) currencies.putIfAbsent(row.account, () => code);
    }
    var guessed = false;
    for (final name in names) {
      final known = accountKinds[name];
      final kind = known ?? guessAccountKind(name);
      if (known == null) guessed = true;
      final budgetable = switch (kind) {
        AccountKind.cash ||
        AccountKind.checking ||
        AccountKind.savings ||
        AccountKind.creditCard => true,
        _ => false,
      };
      final onBudget = budgetable && !offBudgetAccounts.contains(name);
      accounts[name] = MigrationAccount(
        sourceId: 'account:${_fold(name)}',
        name: name,
        kind: kind,
        onBudget: onBudget,
        currencyCode: currencies[name] ?? currencyCode,
      );
    }
    if (guessed) {
      notes.add(
        'accountKindGuessed',
        "The export doesn't say what kind each account is, so OpenBudget "
            'guessed from the names. Check them after the import.',
      );
    }

    final idCounts = <String, int>{};
    String rowId(FlatRow row) {
      final own = row.sourceId;
      if (own != null && own.isNotEmpty) return own;
      final key = [
        row.account,
        _dateKey(row.date),
        row.amountMinor,
        row.payee ?? '',
        row.memo ?? '',
      ].join('|');
      final digest = sha256
          .convert(utf8.encode(key))
          .toString()
          .substring(0, 24);
      final n = idCounts[digest] = (idCounts[digest] ?? 0) + 1;
      return 'row:$digest:$n';
    }

    final ids = [for (final row in _rows) rowId(row)];
    final transfers = <MigrationTransfer>[];
    final paired = <int>{};
    final transferRows = [
      for (var i = 0; i < _rows.length; i++)
        if (_rows[i].kind == FlatRowKind.transfer) i,
    ];
    // Exact matches first: same day, named counter account, opposite amount.
    for (final strict in [true, false]) {
      for (final i in transferRows) {
        final out = _rows[i];
        if (paired.contains(i) || out.amountMinor >= 0) continue;
        int? match;
        var bestGap = transferWindowDays + 1;
        for (final j in transferRows) {
          if (j == i || paired.contains(j)) continue;
          final inn = _rows[j];
          if (inn.amountMinor <= 0 || inn.account == out.account) continue;
          if (accounts[inn.account]?.currencyCode !=
                  accounts[out.account]?.currencyCode ||
              inn.amountMinor != -out.amountMinor) {
            continue;
          }
          final gap = inn.date.difference(out.date).inDays.abs();
          final named =
              (out.counterAccount == null ||
                  out.counterAccount == inn.account) &&
              (inn.counterAccount == null || inn.counterAccount == out.account);
          if (strict && (gap != 0 || !named)) continue;
          if (!named || gap > transferWindowDays) continue;
          if (gap < bestGap) {
            bestGap = gap;
            match = j;
          }
        }
        if (match == null) continue;
        final inn = _rows[match];
        paired
          ..add(i)
          ..add(match);
        final pairIds = [ids[i], ids[match]]..sort();
        transfers.add(
          MigrationTransfer(
            sourceId: 'transfer:${pairIds.join('+')}',
            fromAccountSourceId: accounts[out.account]!.sourceId,
            toAccountSourceId: accounts[inn.account]!.sourceId,
            date: out.date,
            fromAmountMinor: -out.amountMinor,
            toAmountMinor: inn.amountMinor,
            memo: out.memo ?? inn.memo,
            clearing: out.clearing,
          ),
        );
      }
    }

    final transactions = <MigrationTransaction>[];
    for (var i = 0; i < _rows.length; i++) {
      if (paired.contains(i)) continue;
      final row = _rows[i];
      if (row.amountMinor == 0) {
        notes.add(
          'zeroAmount',
          'Transactions for nothing (0.00) were left out.',
        );
        continue;
      }
      if (row.kind == FlatRowKind.transfer) {
        notes.add(
          'unpairedTransfer',
          "Some transfers' other side wasn't in the file, so they came over "
              'as plain transactions with no envelope.',
        );
      }
      final account = accounts[row.account]!;
      final lines = <MigrationLine>[];
      if (row.parts.isNotEmpty) {
        for (final part in row.parts) {
          if (part.amountMinor == 0) continue;
          lines.add(
            MigrationLine(
              amountMinor: part.amountMinor,
              envelopeSourceId: !account.onBudget || part.income
                  ? null
                  : _envelopeFor(part.group, part.category),
              memo: part.memo,
            ),
          );
        }
        final sum = lines.fold<int>(
          0,
          (total, line) => total + line.amountMinor,
        );
        if (lines.isEmpty || sum != row.amountMinor) {
          notes.add(
            'splitMismatch',
            "Some split transactions' parts didn't add up, so they came over "
                'as one uncategorised amount.',
          );
          lines
            ..clear()
            ..add(MigrationLine(amountMinor: row.amountMinor));
        }
      } else {
        final envelope =
            !account.onBudget ||
                row.kind == FlatRowKind.income ||
                row.kind == FlatRowKind.transfer
            ? null
            : _envelopeFor(row.group, row.category);
        lines.add(
          MigrationLine(
            amountMinor: row.amountMinor,
            envelopeSourceId: envelope,
          ),
        );
      }
      transactions.add(
        MigrationTransaction(
          sourceId: ids[i],
          accountSourceId: account.sourceId,
          date: row.date,
          amountMinor: row.amountMinor,
          lines: lines,
          payeeName: _clean(row.payee),
          memo: _clean(row.memo),
          clearing: row.clearing,
        ),
      );
    }
    transactions.sort((a, b) => a.date.compareTo(b.date));
    transfers.sort((a, b) => a.date.compareTo(b.date));

    return MigrationBundle(
      source: source,
      scope: scope,
      currencyCode: currencyCode,
      accounts: accounts.values.toList(),
      groups: _groups.values.toList(),
      envelopes: _envelopes.values.toList(),
      transactions: transactions,
      transfers: transfers,
      allocations: _allocations,
      notes: notes.toList(),
    );
  }

  String? _envelopeFor(String? group, String? category) {
    final name = _clean(category);
    if (name == null) return null;
    return envelope(group, name);
  }

  /// Guesses an account's kind from its name.
  static AccountKind guessAccountKind(String name) {
    final folded = name.toLowerCase();
    bool has(List<String> words) => words.any(folded.contains);
    if (has(['mortgage'])) return AccountKind.mortgage;
    if (has(['loan', 'finance agreement', 'student'])) return AccountKind.loan;
    if (has([
      'credit',
      'card',
      'visa',
      'mastercard',
      'amex',
      'american express',
      'discover',
    ])) {
      return AccountKind.creditCard;
    }
    if (has(['saving', 'isa', 'high yield', 'hysa', 'emergency fund'])) {
      return AccountKind.savings;
    }
    if (has(['cash', 'wallet', 'petty'])) return AccountKind.cash;
    if (has([
      'invest',
      'brokerage',
      '401k',
      '401(k)',
      'ira',
      'pension',
      'sipp',
      'stocks',
    ])) {
      return AccountKind.investment;
    }
    return AccountKind.checking;
  }

  static String? _clean(String? value) {
    final trimmed = value?.trim();
    return trimmed == null || trimmed.isEmpty ? null : trimmed;
  }

  static String _fold(String value) =>
      value.trim().toLowerCase().replaceAll(RegExp(r'\s+'), ' ');

  static String _dateKey(DateTime date) =>
      '${date.year}-${date.month}-${date.day}';
}
