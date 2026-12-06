/// What an import from another app found, in one provider-neutral shape.
///
/// Every reader (YNAB's API and export, Monarch, Copilot, Mint, Rocket Money,
/// Lunch Money, Goodbudget, Xero and a mapped CSV) produces a
/// [MigrationBundle]. The server applies a bundle in steps and remembers each
/// source id it wrote, so running the same import again adds only what is
/// new. Amounts are signed integer minor units of the record's currency:
/// money in is positive and money out is negative, on cards too.
library;

import 'package:openbudget_core/src/generated/account_kind.dart';

/// Where an import came from.
enum MigrationSource {
  /// YNAB through its API with a personal access token.
  ynabApi('YNAB'),

  /// YNAB's "Export plan" files: the register and the plan.
  ynabExport('YNAB'),

  /// Monarch's transactions download.
  monarch('Monarch'),

  /// Copilot Money's transactions export.
  copilot('Copilot'),

  /// Mint's transactions.csv, from before Mint closed in 2024.
  mint('Mint'),

  /// Rocket Money's transactions export.
  rocketMoney('Rocket Money'),

  /// Lunch Money's transactions export.
  lunchMoney('Lunch Money'),

  /// Goodbudget's transaction history export.
  goodbudget('Goodbudget'),

  /// Xero's contacts, sales invoices and bills exports.
  xero('Xero'),

  /// Any other app's transactions CSV, read by its column names.
  otherCsv('another app');

  const MigrationSource(this.appName);

  /// The app's name as people know it.
  final String appName;

  /// Parses a stored name, or null.
  static MigrationSource? byName(String name) {
    for (final value in values) {
      if (value.name == name) return value;
    }
    return null;
  }
}

/// How far a transaction had got with the bank.
enum MigrationClearing {
  /// Not yet seen on a statement.
  uncleared,

  /// Seen on a statement.
  cleared,

  /// Matched in a completed reconciliation.
  reconciled,
}

/// An account to create, or to reuse when the same import ran before.
final class MigrationAccount {
  /// Creates an account record.
  const MigrationAccount({
    required this.sourceId,
    required this.name,
    required this.kind,
    this.onBudget = true,
    this.closed = false,
    this.currencyCode,
    this.note,
    this.balanceMinor,
  });

  /// Reads [json] written by [toJson].
  factory MigrationAccount.fromJson(Map<String, Object?> json) =>
      MigrationAccount(
        sourceId: json['sourceId']! as String,
        name: json['name']! as String,
        kind: AccountKind.fromJson(json['kind']! as String),
        onBudget: json['onBudget'] as bool? ?? true,
        closed: json['closed'] as bool? ?? false,
        currencyCode: json['currencyCode'] as String?,
        note: json['note'] as String?,
        balanceMinor: json['balanceMinor'] as int?,
      );

  /// The source's id, or the account's name when the source has none.
  final String sourceId;

  /// The name shown in the source app.
  final String name;

  /// The closest OpenBudget kind.
  final AccountKind kind;

  /// Whether its money is in the envelope plan.
  final bool onBudget;

  /// Whether the source app had closed it.
  final bool closed;

  /// ISO 4217 code; null means the budget's base currency.
  final String? currencyCode;

  /// The source's note.
  final String? note;

  /// The balance the source reported, to check the import against.
  final int? balanceMinor;

  /// A JSON-safe map.
  Map<String, Object?> toJson() => {
    'sourceId': sourceId,
    'name': name,
    'kind': kind.name,
    'onBudget': onBudget,
    'closed': closed,
    'currencyCode': ?currencyCode,
    'note': ?note,
    'balanceMinor': ?balanceMinor,
  };
}

/// A group of envelopes (YNAB's category group, Copilot's parent category).
final class MigrationCategoryGroup {
  /// Creates a group record.
  const MigrationCategoryGroup({
    required this.sourceId,
    required this.name,
    this.hidden = false,
  });

  /// Reads [json] written by [toJson].
  factory MigrationCategoryGroup.fromJson(Map<String, Object?> json) =>
      MigrationCategoryGroup(
        sourceId: json['sourceId']! as String,
        name: json['name']! as String,
        hidden: json['hidden'] as bool? ?? false,
      );

  /// The source's id, or the group's name.
  final String sourceId;

  /// The group's name.
  final String name;

  /// Whether the source hid it.
  final bool hidden;

  /// A JSON-safe map.
  Map<String, Object?> toJson() => {
    'sourceId': sourceId,
    'name': name,
    'hidden': hidden,
  };
}

/// An envelope (a YNAB category, a Monarch or Copilot category).
final class MigrationEnvelope {
  /// Creates an envelope record.
  const MigrationEnvelope({
    required this.sourceId,
    required this.groupSourceId,
    required this.name,
    this.hidden = false,
    this.note,
  });

  /// Reads [json] written by [toJson].
  factory MigrationEnvelope.fromJson(Map<String, Object?> json) =>
      MigrationEnvelope(
        sourceId: json['sourceId']! as String,
        groupSourceId: json['groupSourceId']! as String,
        name: json['name']! as String,
        hidden: json['hidden'] as bool? ?? false,
        note: json['note'] as String?,
      );

  /// The source's id, or `group/name`.
  final String sourceId;

  /// The [MigrationCategoryGroup.sourceId] it sits in.
  final String groupSourceId;

  /// The envelope's name.
  final String name;

  /// Whether the source hid it.
  final bool hidden;

  /// The source's note.
  final String? note;

  /// A JSON-safe map.
  Map<String, Object?> toJson() => {
    'sourceId': sourceId,
    'groupSourceId': groupSourceId,
    'name': name,
    'hidden': hidden,
    'note': ?note,
  };
}

/// One part of a transaction. Parts sum exactly to the transaction.
final class MigrationLine {
  /// Creates a line.
  const MigrationLine({
    required this.amountMinor,
    this.envelopeSourceId,
    this.memo,
  });

  /// Reads [json] written by [toJson].
  factory MigrationLine.fromJson(Map<String, Object?> json) => MigrationLine(
    amountMinor: json['amountMinor']! as int,
    envelopeSourceId: json['envelopeSourceId'] as String?,
    memo: json['memo'] as String?,
  );

  /// Signed minor units of the account's currency.
  final int amountMinor;

  /// The envelope, or null for income (Ready to Assign) and uncategorised.
  final String? envelopeSourceId;

  /// The part's own memo.
  final String? memo;

  /// A JSON-safe map.
  Map<String, Object?> toJson() => {
    'amountMinor': amountMinor,
    'envelopeSourceId': ?envelopeSourceId,
    'memo': ?memo,
  };
}

/// A transaction on one account.
final class MigrationTransaction {
  /// Creates a transaction record.
  const MigrationTransaction({
    required this.sourceId,
    required this.accountSourceId,
    required this.date,
    required this.amountMinor,
    required this.lines,
    this.payeeName,
    this.memo,
    this.clearing = MigrationClearing.uncleared,
  });

  /// Reads [json] written by [toJson].
  factory MigrationTransaction.fromJson(Map<String, Object?> json) =>
      MigrationTransaction(
        sourceId: json['sourceId']! as String,
        accountSourceId: json['accountSourceId']! as String,
        date: _parseDateKey(json['date']! as String),
        amountMinor: json['amountMinor']! as int,
        lines: [
          for (final line in json['lines']! as List<Object?>)
            MigrationLine.fromJson((line! as Map).cast<String, Object?>()),
        ],
        payeeName: json['payeeName'] as String?,
        memo: json['memo'] as String?,
        clearing: MigrationClearing.values.byName(
          json['clearing'] as String? ?? 'uncleared',
        ),
      );

  /// The source's id, or a stable hash of the row and its occurrence.
  final String sourceId;

  /// The [MigrationAccount.sourceId] it belongs to.
  final String accountSourceId;

  /// Calendar date, UTC midnight.
  final DateTime date;

  /// Signed minor units: negative is money out.
  final int amountMinor;

  /// At least one line; they sum to [amountMinor].
  final List<MigrationLine> lines;

  /// The payee or merchant.
  final String? payeeName;

  /// The source's memo or note.
  final String? memo;

  /// How far it had got with the bank.
  final MigrationClearing clearing;

  /// A JSON-safe map.
  Map<String, Object?> toJson() => {
    'sourceId': sourceId,
    'accountSourceId': accountSourceId,
    'date': _dateKey(date),
    'amountMinor': amountMinor,
    'lines': [for (final line in lines) line.toJson()],
    'payeeName': ?payeeName,
    'memo': ?memo,
    'clearing': clearing.name,
  };
}

/// Money moved between two of the person's accounts.
final class MigrationTransfer {
  /// Creates a transfer record.
  const MigrationTransfer({
    required this.sourceId,
    required this.fromAccountSourceId,
    required this.toAccountSourceId,
    required this.date,
    required this.fromAmountMinor,
    required this.toAmountMinor,
    this.envelopeSourceId,
    this.memo,
    this.clearing = MigrationClearing.uncleared,
  });

  /// Reads [json] written by [toJson].
  factory MigrationTransfer.fromJson(Map<String, Object?> json) =>
      MigrationTransfer(
        sourceId: json['sourceId']! as String,
        fromAccountSourceId: json['fromAccountSourceId']! as String,
        toAccountSourceId: json['toAccountSourceId']! as String,
        date: _parseDateKey(json['date']! as String),
        fromAmountMinor: json['fromAmountMinor']! as int,
        toAmountMinor: json['toAmountMinor']! as int,
        envelopeSourceId: json['envelopeSourceId'] as String?,
        memo: json['memo'] as String?,
        clearing: MigrationClearing.values.byName(
          json['clearing'] as String? ?? 'uncleared',
        ),
      );

  /// A stable id for the pair.
  final String sourceId;

  /// The account the money left.
  final String fromAccountSourceId;

  /// The account the money reached.
  final String toAccountSourceId;

  /// Calendar date of both legs.
  final DateTime date;

  /// What left, positive, in the from-account's minor units.
  final int fromAmountMinor;

  /// What arrived, positive, in the to-account's minor units.
  final int toAmountMinor;

  /// The envelope paying for money that leaves the plan, such as a mortgage
  /// payment to an off-budget loan.
  final String? envelopeSourceId;

  /// The source's memo.
  final String? memo;

  /// How far the from-leg had got with the bank.
  final MigrationClearing clearing;

  /// A JSON-safe map.
  Map<String, Object?> toJson() => {
    'sourceId': sourceId,
    'fromAccountSourceId': fromAccountSourceId,
    'toAccountSourceId': toAccountSourceId,
    'date': _dateKey(date),
    'fromAmountMinor': fromAmountMinor,
    'toAmountMinor': toAmountMinor,
    'envelopeSourceId': ?envelopeSourceId,
    'memo': ?memo,
    'clearing': clearing.name,
  };
}

/// Money assigned to an envelope for one month.
final class MigrationAllocation {
  /// Creates an allocation record.
  const MigrationAllocation({
    required this.envelopeSourceId,
    required this.month,
    required this.amountMinor,
  });

  /// Reads [json] written by [toJson].
  factory MigrationAllocation.fromJson(Map<String, Object?> json) =>
      MigrationAllocation(
        envelopeSourceId: json['envelopeSourceId']! as String,
        month: json['month']! as int,
        amountMinor: json['amountMinor']! as int,
      );

  /// The envelope.
  final String envelopeSourceId;

  /// yyyymm.
  final int month;

  /// Signed minor units of the plan's currency, never zero.
  final int amountMinor;

  /// A JSON-safe map.
  Map<String, Object?> toJson() => {
    'envelopeSourceId': envelopeSourceId,
    'month': month,
    'amountMinor': amountMinor,
  };
}

/// What a goal asks of an envelope, in OpenBudget's three kinds.
enum MigrationGoalKind {
  /// Keep at least the amount available.
  targetBalance,

  /// Assign the amount every month.
  monthlyFunding,

  /// Have the amount available by a date.
  targetByDate,
}

/// A savings or spending target on an envelope.
final class MigrationGoal {
  /// Creates a goal record.
  const MigrationGoal({
    required this.envelopeSourceId,
    required this.kind,
    required this.amountMinor,
    this.targetDate,
  });

  /// Reads [json] written by [toJson].
  factory MigrationGoal.fromJson(Map<String, Object?> json) => MigrationGoal(
    envelopeSourceId: json['envelopeSourceId']! as String,
    kind: MigrationGoalKind.values.byName(json['kind']! as String),
    amountMinor: json['amountMinor']! as int,
    targetDate: switch (json['targetDate']) {
      final String date => _parseDateKey(date),
      _ => null,
    },
  );

  /// The envelope.
  final String envelopeSourceId;

  /// What the goal asks for.
  final MigrationGoalKind kind;

  /// Positive minor units of the plan's currency.
  final int amountMinor;

  /// Required for [MigrationGoalKind.targetByDate].
  final DateTime? targetDate;

  /// A JSON-safe map.
  Map<String, Object?> toJson() => {
    'envelopeSourceId': envelopeSourceId,
    'kind': kind.name,
    'amountMinor': amountMinor,
    if (targetDate != null) 'targetDate': _dateKey(targetDate!),
  };
}

/// A customer or supplier from an accounting app.
final class MigrationContact {
  /// Creates a contact record.
  const MigrationContact({
    required this.sourceId,
    required this.name,
    this.email,
    this.firstName,
    this.lastName,
    this.phone,
    this.taxNumber,
    this.accountNumber,
    this.addressLines = const [],
    this.city,
    this.region,
    this.postalCode,
    this.country,
    this.isCustomer = false,
    this.isSupplier = false,
  });

  /// Reads [json] written by [toJson].
  factory MigrationContact.fromJson(Map<String, Object?> json) =>
      MigrationContact(
        sourceId: json['sourceId']! as String,
        name: json['name']! as String,
        email: json['email'] as String?,
        firstName: json['firstName'] as String?,
        lastName: json['lastName'] as String?,
        phone: json['phone'] as String?,
        taxNumber: json['taxNumber'] as String?,
        accountNumber: json['accountNumber'] as String?,
        addressLines: [
          for (final line in json['addressLines'] as List<Object?>? ?? [])
            line! as String,
        ],
        city: json['city'] as String?,
        region: json['region'] as String?,
        postalCode: json['postalCode'] as String?,
        country: json['country'] as String?,
        isCustomer: json['isCustomer'] as bool? ?? false,
        isSupplier: json['isSupplier'] as bool? ?? false,
      );

  /// The source's id, or the contact's name.
  final String sourceId;

  /// The contact's display name.
  final String name;

  /// Billing email.
  final String? email;

  /// A person's first name.
  final String? firstName;

  /// A person's last name.
  final String? lastName;

  /// Phone number as written.
  final String? phone;

  /// VAT, GST or tax id.
  final String? taxNumber;

  /// The contact's account number in the source app.
  final String? accountNumber;

  /// Postal address lines, without empty ones.
  final List<String> addressLines;

  /// City or town.
  final String? city;

  /// State, county or region.
  final String? region;

  /// Postcode or ZIP.
  final String? postalCode;

  /// Country as written.
  final String? country;

  /// Whether it appears on a sales invoice.
  final bool isCustomer;

  /// Whether it appears on a bill.
  final bool isSupplier;

  /// A JSON-safe map.
  Map<String, Object?> toJson() => {
    'sourceId': sourceId,
    'name': name,
    'email': ?email,
    'firstName': ?firstName,
    'lastName': ?lastName,
    'phone': ?phone,
    'taxNumber': ?taxNumber,
    'accountNumber': ?accountNumber,
    if (addressLines.isNotEmpty) 'addressLines': addressLines,
    'city': ?city,
    'region': ?region,
    'postalCode': ?postalCode,
    'country': ?country,
    'isCustomer': isCustomer,
    'isSupplier': isSupplier,
  };
}

/// Whether an invoice was sent or received, and whether it is a credit.
enum MigrationInvoiceKind {
  /// A sales invoice the business sent.
  sales,

  /// A supplier bill the business received.
  bill,

  /// A credit note the business sent.
  salesCredit,

  /// A credit note the business received.
  billCredit,
}

/// Where an invoice stood in the source app.
enum MigrationInvoiceStatus {
  /// Not yet approved.
  draft,

  /// Waiting for approval.
  awaitingApproval,

  /// Approved and unpaid or partly paid.
  awaitingPayment,

  /// Paid in full.
  paid,

  /// Cancelled.
  voided,
}

/// One line of an invoice, with the amounts as the source stated them.
final class MigrationInvoiceLine {
  /// Creates an invoice line.
  const MigrationInvoiceLine({
    required this.description,
    required this.quantity,
    required this.unitAmount,
    required this.lineAmountMinor,
    this.taxAmountMinor = 0,
    this.accountCode,
    this.taxName,
    this.itemCode,
  });

  /// Reads [json] written by [toJson].
  factory MigrationInvoiceLine.fromJson(Map<String, Object?> json) =>
      MigrationInvoiceLine(
        description: json['description']! as String,
        quantity: json['quantity']! as String,
        unitAmount: json['unitAmount']! as String,
        lineAmountMinor: json['lineAmountMinor']! as int,
        taxAmountMinor: json['taxAmountMinor'] as int? ?? 0,
        accountCode: json['accountCode'] as String?,
        taxName: json['taxName'] as String?,
        itemCode: json['itemCode'] as String?,
      );

  /// What was sold or bought.
  final String description;

  /// Exact decimal text, such as `1.5`.
  final String quantity;

  /// Exact decimal text of the unit price, which can have more places than
  /// the currency.
  final String unitAmount;

  /// The line's amount as stated: net when the invoice is tax exclusive,
  /// gross when it is inclusive.
  final int lineAmountMinor;

  /// The stated tax on the line, never recomputed.
  final int taxAmountMinor;

  /// The ledger account code, kept as text so leading zeros survive.
  final String? accountCode;

  /// The tax rate's name in the source (Xero's `TaxType`).
  final String? taxName;

  /// The inventory item code.
  final String? itemCode;

  /// A JSON-safe map.
  Map<String, Object?> toJson() => {
    'description': description,
    'quantity': quantity,
    'unitAmount': unitAmount,
    'lineAmountMinor': lineAmountMinor,
    'taxAmountMinor': taxAmountMinor,
    'accountCode': ?accountCode,
    'taxName': ?taxName,
    'itemCode': ?itemCode,
  };
}

/// A sales invoice, bill or credit note.
final class MigrationInvoice {
  /// Creates an invoice record.
  const MigrationInvoice({
    required this.sourceId,
    required this.kind,
    required this.number,
    required this.contactName,
    required this.issueDate,
    required this.currencyCode,
    required this.lines,
    required this.subtotalMinor,
    required this.taxMinor,
    required this.totalMinor,
    this.contactSourceId,
    this.reference,
    this.dueDate,
    this.status = MigrationInvoiceStatus.awaitingPayment,
    this.taxInclusive = false,
    this.paidMinor = 0,
    this.dueMinor,
  });

  /// Reads [json] written by [toJson].
  factory MigrationInvoice.fromJson(Map<String, Object?> json) =>
      MigrationInvoice(
        sourceId: json['sourceId']! as String,
        kind: MigrationInvoiceKind.values.byName(json['kind']! as String),
        number: json['number']! as String,
        contactName: json['contactName']! as String,
        contactSourceId: json['contactSourceId'] as String?,
        issueDate: _parseDateKey(json['issueDate']! as String),
        dueDate: switch (json['dueDate']) {
          final String date => _parseDateKey(date),
          _ => null,
        },
        currencyCode: json['currencyCode']! as String,
        reference: json['reference'] as String?,
        status: MigrationInvoiceStatus.values.byName(json['status']! as String),
        taxInclusive: json['taxInclusive'] as bool? ?? false,
        lines: [
          for (final line in json['lines']! as List<Object?>)
            MigrationInvoiceLine.fromJson(
              (line! as Map).cast<String, Object?>(),
            ),
        ],
        subtotalMinor: json['subtotalMinor']! as int,
        taxMinor: json['taxMinor']! as int,
        totalMinor: json['totalMinor']! as int,
        paidMinor: json['paidMinor'] as int? ?? 0,
        dueMinor: json['dueMinor'] as int?,
      );

  /// A stable id: the kind and the invoice number.
  final String sourceId;

  /// Sales, bill or a credit note.
  final MigrationInvoiceKind kind;

  /// The number as issued, such as `INV-0042`. Never renumbered.
  final String number;

  /// The contact's name as written on the invoice.
  final String contactName;

  /// The [MigrationContact.sourceId] when known.
  final String? contactSourceId;

  /// The issue date.
  final DateTime issueDate;

  /// The due date.
  final DateTime? dueDate;

  /// ISO 4217 code.
  final String currencyCode;

  /// The customer's reference or PO number.
  final String? reference;

  /// Where it stood.
  final MigrationInvoiceStatus status;

  /// Whether line amounts include tax.
  final bool taxInclusive;

  /// Its lines in source order.
  final List<MigrationInvoiceLine> lines;

  /// Net total.
  final int subtotalMinor;

  /// Tax total as stated.
  final int taxMinor;

  /// Gross total as stated.
  final int totalMinor;

  /// Paid so far.
  final int paidMinor;

  /// Still owed, as stated; null when the export has no such column.
  final int? dueMinor;

  /// A JSON-safe map.
  Map<String, Object?> toJson() => {
    'sourceId': sourceId,
    'kind': kind.name,
    'number': number,
    'contactName': contactName,
    'contactSourceId': ?contactSourceId,
    'issueDate': _dateKey(issueDate),
    if (dueDate != null) 'dueDate': _dateKey(dueDate!),
    'currencyCode': currencyCode,
    'reference': ?reference,
    'status': status.name,
    'taxInclusive': taxInclusive,
    'lines': [for (final line in lines) line.toJson()],
    'subtotalMinor': subtotalMinor,
    'taxMinor': taxMinor,
    'totalMinor': totalMinor,
    'paidMinor': paidMinor,
    'dueMinor': ?dueMinor,
  };
}

/// Something the reader left out or changed, said once with a count.
final class MigrationNote {
  /// Creates a note.
  const MigrationNote(this.code, this.message, {this.count = 1});

  /// Reads [json] written by [toJson].
  factory MigrationNote.fromJson(Map<String, Object?> json) => MigrationNote(
    json['code']! as String,
    json['message']! as String,
    count: json['count'] as int? ?? 1,
  );

  /// A stable code, such as `rowUnreadable`.
  final String code;

  /// One plain sentence for the person.
  final String message;

  /// How many records it covers.
  final int count;

  /// A JSON-safe map.
  Map<String, Object?> toJson() => {
    'code': code,
    'message': message,
    'count': count,
  };
}

/// Everything one import found.
final class MigrationBundle {
  /// Creates a bundle.
  const MigrationBundle({
    required this.source,
    this.scope = '',
    this.currencyCode,
    this.accounts = const [],
    this.groups = const [],
    this.envelopes = const [],
    this.transactions = const [],
    this.transfers = const [],
    this.allocations = const [],
    this.goals = const [],
    this.contacts = const [],
    this.invoices = const [],
    this.notes = const [],
  });

  /// Reads [json] written by [toJson].
  factory MigrationBundle.fromJson(Map<String, Object?> json) {
    List<T> list<T>(String key, T Function(Map<String, Object?>) read) => [
      for (final item in json[key] as List<Object?>? ?? const [])
        read((item! as Map).cast<String, Object?>()),
    ];
    return MigrationBundle(
      source: MigrationSource.byName(json['source']! as String)!,
      scope: json['scope'] as String? ?? '',
      currencyCode: json['currencyCode'] as String?,
      accounts: list('accounts', MigrationAccount.fromJson),
      groups: list('groups', MigrationCategoryGroup.fromJson),
      envelopes: list('envelopes', MigrationEnvelope.fromJson),
      transactions: list('transactions', MigrationTransaction.fromJson),
      transfers: list('transfers', MigrationTransfer.fromJson),
      allocations: list('allocations', MigrationAllocation.fromJson),
      goals: list('goals', MigrationGoal.fromJson),
      contacts: list('contacts', MigrationContact.fromJson),
      invoices: list('invoices', MigrationInvoice.fromJson),
      notes: list('notes', MigrationNote.fromJson),
    );
  }

  /// The app it came from.
  final MigrationSource source;

  /// Narrows source ids to one origin, such as a YNAB plan id, so two plans
  /// imported into one budget never share an account or envelope.
  final String scope;

  /// The plan's currency when the source has one (YNAB).
  final String? currencyCode;

  /// Accounts.
  final List<MigrationAccount> accounts;

  /// Envelope groups.
  final List<MigrationCategoryGroup> groups;

  /// Envelopes.
  final List<MigrationEnvelope> envelopes;

  /// Transactions that are not transfers.
  final List<MigrationTransaction> transactions;

  /// Transfers between the person's accounts.
  final List<MigrationTransfer> transfers;

  /// Monthly assignments.
  final List<MigrationAllocation> allocations;

  /// Envelope goals.
  final List<MigrationGoal> goals;

  /// Customers and suppliers.
  final List<MigrationContact> contacts;

  /// Invoices, bills and credit notes.
  final List<MigrationInvoice> invoices;

  /// What was left out or changed.
  final List<MigrationNote> notes;

  /// The link namespace for this import: the source family and [scope].
  String get linkScope {
    final family = switch (source) {
      MigrationSource.ynabApi || MigrationSource.ynabExport => 'ynab',
      _ => source.name,
    };
    return scope.isEmpty ? family : '$family:$scope';
  }

  /// The first and last transaction or transfer dates, or null when empty.
  (DateTime, DateTime)? get span {
    DateTime? first;
    DateTime? last;
    for (final date in [
      for (final row in transactions) row.date,
      for (final row in transfers) row.date,
    ]) {
      if (first == null || date.isBefore(first)) first = date;
      if (last == null || date.isAfter(last)) last = date;
    }
    return first == null ? null : (first, last!);
  }

  /// A JSON-safe map.
  Map<String, Object?> toJson() => {
    'source': source.name,
    'scope': scope,
    'currencyCode': ?currencyCode,
    'accounts': [for (final row in accounts) row.toJson()],
    'groups': [for (final row in groups) row.toJson()],
    'envelopes': [for (final row in envelopes) row.toJson()],
    'transactions': [for (final row in transactions) row.toJson()],
    'transfers': [for (final row in transfers) row.toJson()],
    'allocations': [for (final row in allocations) row.toJson()],
    'goals': [for (final row in goals) row.toJson()],
    'contacts': [for (final row in contacts) row.toJson()],
    'invoices': [for (final row in invoices) row.toJson()],
    'notes': [for (final row in notes) row.toJson()],
  };
}

/// Thrown when files cannot be read as the chosen app's export.
final class MigrationFormatException implements Exception {
  /// Creates the exception with one sentence for the person.
  const MigrationFormatException(this.message);

  /// What is wrong and what to export instead.
  final String message;

  @override
  String toString() => 'MigrationFormatException: $message';
}

/// Collects notes by code so each problem is said once with a count.
final class MigrationNotes {
  final _messages = <String, String>{};
  final _counts = <String, int>{};

  /// Records one occurrence of [code].
  void add(String code, String message) {
    _messages.putIfAbsent(code, () => message);
    _counts[code] = (_counts[code] ?? 0) + 1;
  }

  /// The collected notes in first-seen order.
  List<MigrationNote> toList() => [
    for (final entry in _messages.entries)
      MigrationNote(entry.key, entry.value, count: _counts[entry.key]!),
  ];
}

String _dateKey(DateTime date) =>
    '${date.year.toString().padLeft(4, '0')}-'
    '${date.month.toString().padLeft(2, '0')}-'
    '${date.day.toString().padLeft(2, '0')}';

DateTime _parseDateKey(String key) {
  final parts = key.split('-');
  return DateTime.utc(
    int.parse(parts[0]),
    int.parse(parts[1]),
    int.parse(parts[2]),
  );
}
