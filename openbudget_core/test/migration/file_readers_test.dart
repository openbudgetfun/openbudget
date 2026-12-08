import 'package:openbudget_core/openbudget_core.dart';
import 'package:test/test.dart';

// Every file here is constructed in the column layout each app documents or
// is recorded with; none is a real person's export.

MigrationBundle _read(
  MigrationSource source,
  List<MigrationFile> files, {
  String currency = 'USD',
  DateOrder order = DateOrder.monthFirst,
}) => MigrationReader.read(
  source,
  files,
  currencyCode: currency,
  dateOrder: order,
);

void main() {
  group('YNAB export', () {
    const register =
        '"Account","Flag","Date","Payee","Category Group/Category","Category Group","Category","Memo","Outflow","Inflow","Cleared"\n'
        '"Checking","","12/15/2026","Employer","Inflow: Ready to Assign","Inflow","Ready to Assign","","\$0.00","\$2,500.00","Reconciled"\n'
        '"Checking","","12/16/2026","Transfer : Visa","","","","","\$100.00","\$0.00","Cleared"\n'
        '"Visa","","12/16/2026","Transfer : Checking","","","","","\$0.00","\$100.00","Cleared"\n'
        '"Visa","Red","12/17/2026","Shop","Bills: Groceries","Bills","Groceries","Split (2/2) Spotify","\$9.99","\$0.00","Uncleared"\n'
        '"Visa","Red","12/17/2026","Shop","Fun: Music","Fun","Music","Split (1/2) ","\$40.01","\$0.00","Uncleared"\n'
        '"Visa","","12/18/2026","Transfer : Savings","","","","","\$5.00","\$0.00","Cleared"\n'
        '"House","","12/18/2026","Valuation","","","","","\$0.00","\$1,000.00","Cleared"\n';
    const plan =
        '"Month","Category Group/Category","Category Group","Category","Assigned","Activity","Available"\n'
        '"Dec 2026","Bills: Groceries","Bills","Groceries","\$300.00","-\$9.99","\$290.01"\n'
        '"Dec 2026","Fun: Music","Fun","Music","\$0.00","-\$40.01","-\$40.01"\n'
        '"Dec 2026","Credit Card Payments: Visa","Credit Card Payments","Visa","\$50.00","\$0.00","\$50.00"\n';

    test('reads the register and plan into one import', () {
      final bundle = _read(MigrationSource.ynabExport, [
        const MigrationFile(
          'YNAB Export - Home as of 2026-12-20 Register.csv',
          register,
        ),
        const MigrationFile(
          'YNAB Export - Home as of 2026-12-20 Plan.csv',
          plan,
        ),
      ]);
      expect(
        bundle.accounts.map((a) => a.name),
        containsAll(['Checking', 'Visa', 'House']),
      );
      expect(
        bundle.accounts.firstWhere((a) => a.name == 'Visa').kind,
        AccountKind.creditCard,
      );
      expect(
        bundle.envelopes.map((e) => e.name),
        containsAll(['Groceries', 'Music']),
      );
      expect(bundle.envelopes.map((e) => e.name), isNot(contains('Visa')));
      expect(bundle.allocations.single.amountMinor, 30000);
      expect(bundle.allocations.single.month, 202612);

      final income = bundle.transactions.firstWhere(
        (t) => t.amountMinor == 250000,
      );
      expect(income.lines.single.envelopeSourceId, isNull);
      expect(income.clearing, MigrationClearing.reconciled);

      expect(bundle.transfers, hasLength(1));
      expect(bundle.transfers.single.fromAmountMinor, 10000);

      final split = bundle.transactions.firstWhere(
        (t) => t.amountMinor == -5000,
      );
      expect(split.lines, hasLength(2));
      expect(split.lines.map((l) => l.memo), contains('Spotify'));

      // The other side of the savings transfer was not exported.
      final orphan = bundle.transactions.firstWhere(
        (t) => t.amountMinor == -500,
      );
      expect(orphan.lines.single.envelopeSourceId, isNull);
      expect(bundle.notes.map((n) => n.code), contains('unpairedTransfer'));
    });

    test('reads tab-separated files with decimal commas', () {
      const tsv =
          'Account\tFlag\tDate\tPayee\tCategory Group/Category\tCategory Group\tCategory\tMemo\tOutflow\tInflow\tCleared\n'
          'Girokonto\t\t22.06.2026\tBäcker\tEssen: Brot\tEssen\tBrot\t\t1.234,50 €\t0,00 €\tCleared\n';
      final bundle = _read(MigrationSource.ynabExport, [
        const MigrationFile('register.tsv', tsv),
      ], currency: 'EUR');
      expect(bundle.transactions.single.amountMinor, -123450);
      expect(bundle.transactions.single.date, DateTime.utc(2026, 6, 22));
    });

    test('is found from its header when another app is chosen', () {
      expect(
        MigrationReader.detect([const MigrationFile('r.csv', register)]),
        MigrationSource.ynabExport,
      );
      final bundle = _read(MigrationSource.otherCsv, [
        const MigrationFile('r.csv', register),
      ]);
      expect(bundle.source, MigrationSource.ynabExport);
    });
  });

  group('budgeting app CSVs', () {
    test('Monarch: negative is money out and income has no envelope', () {
      const csv =
          'Date,Merchant,Category,Account,Original Statement,Notes,Amount,Tags,Owner\n'
          '2026-12-01,Whole Foods,Groceries,Chase Checking,WHOLEFDS 123,,-84.23,,Shared\n'
          '2026-12-01,Acme Corp,Paychecks,Chase Checking,ACME PAYROLL,,2500.00,,Shared\n'
          '2026-12-02,Chase,Credit Card Payment,Chase Checking,PAYMENT,,-300.00,,Shared\n'
          '2026-12-02,Chase,Credit Card Payment,Sapphire Card,PAYMENT THANK YOU,,300.00,,Shared\n';
      final bundle = _read(MigrationSource.monarch, [
        const MigrationFile('t.csv', csv),
      ]);
      expect(
        MigrationReader.detect([const MigrationFile('t.csv', csv)]),
        MigrationSource.monarch,
      );
      final groceries = bundle.transactions.firstWhere(
        (t) => t.amountMinor == -8423,
      );
      expect(groceries.payeeName, 'Whole Foods');
      expect(groceries.lines.single.envelopeSourceId, isNotNull);
      final pay = bundle.transactions.firstWhere(
        (t) => t.amountMinor == 250000,
      );
      expect(pay.lines.single.envelopeSourceId, isNull);
      expect(bundle.transfers.single.fromAmountMinor, 30000);
      expect(
        bundle.accounts.firstWhere((a) => a.name == 'Sapphire Card').kind,
        AccountKind.creditCard,
      );
      expect(bundle.groups.single.name, 'From Monarch');
    });

    test('Copilot: positive is money out and transfers pair by type', () {
      const csv =
          '"date","name","amount","status","category","parent category","excluded","tags","type","account","account mask","note","recurring"\n'
          '"2026-12-03","Trader Joes","45.10","posted","Groceries","Food","false","","regular","Amex Gold","1001","",""\n'
          '"2026-12-03","Refund","-5.00","pending","Groceries","Food","false","","regular","Amex Gold","1001","",""\n'
          '"2026-12-04","Payroll","-3000.00","posted","","","false","","income","Checking","2002","",""\n'
          '"2026-12-05","Amex","200.00","posted","","","false","","internal transfer","Checking","2002","",""\n'
          '"2026-12-06","Payment","-200.00","posted","","","false","","internal transfer","Amex Gold","1001","",""\n';
      final bundle = _read(MigrationSource.otherCsv, [
        const MigrationFile('c.csv', csv),
      ]);
      expect(bundle.source, MigrationSource.copilot);
      final shop = bundle.transactions.firstWhere(
        (t) => t.payeeName == 'Trader Joes',
      );
      expect(shop.amountMinor, -4510);
      final refund = bundle.transactions.firstWhere(
        (t) => t.payeeName == 'Refund',
      );
      expect(refund.amountMinor, 500);
      expect(refund.clearing, MigrationClearing.uncleared);
      expect(bundle.groups.map((g) => g.name), contains('Food'));
      final pay = bundle.transactions.firstWhere(
        (t) => t.payeeName == 'Payroll',
      );
      expect(pay.amountMinor, 300000);
      expect(pay.lines.single.envelopeSourceId, isNull);
      expect(bundle.transfers.single.fromAccountSourceId, 'account:checking');
      expect(bundle.transfers.single.toAccountSourceId, 'account:amex gold');
    });

    test('Mint: direction comes from the transaction type', () {
      const csv =
          '"Date","Description","Original Description","Amount","Transaction Type","Category","Account Name","Labels","Notes"\n'
          '"8/1/2023","Starbucks","STARBUCKS 123","4.50","debit","Coffee Shops","Visa Signature","",""\n'
          '"8/2/2023","Paycheck","ACME","1500.00","credit","Paycheck","Checking","",""\n';
      final bundle = _read(MigrationSource.mint, [
        const MigrationFile('transactions.csv', csv),
      ]);
      expect(bundle.transactions.map((t) => t.amountMinor), [-450, 150000]);
      expect(bundle.transactions.last.lines.single.envelopeSourceId, isNull);
    });

    test('Rocket Money: positive is spending and account types are kept', () {
      const csv =
          'Date,Original Date,Account Type,Account Name,Account Number,Institution Name,Name,Custom Name,Amount,Description,Category,Note,Ignored From,Tax Deductible,Transaction Tags\n'
          '2026-12-01,2026-12-01,Credit Card,Freedom,1234,Chase,AMZN MKTP,Amazon,25.99,AMZN,Shopping,,,,\n'
          '2026-12-02,2026-12-02,Savings,Ally Savings,5678,Ally,Interest,,-1.23,INTEREST,Income,,,,\n';
      final bundle = _read(MigrationSource.rocketMoney, [
        const MigrationFile('rm.csv', csv),
      ]);
      expect(bundle.transactions.first.amountMinor, -2599);
      expect(bundle.transactions.first.payeeName, 'Amazon');
      expect(bundle.transactions.last.amountMinor, 123);
      expect(
        bundle.accounts.firstWhere((a) => a.name == 'Freedom').kind,
        AccountKind.creditCard,
      );
      expect(
        bundle.notes.map((n) => n.code),
        isNot(contains('accountKindGuessed')),
      );
    });

    test('Lunch Money: each row has its own currency', () {
      const csv =
          'Date,Category Group,Category,Payee,Amount,Currency,Notes,Tags,Account Name\n'
          '2026-12-01,Food,Restaurants,Sushi Place,1200,JPY,,,Travel Card\n'
          '2026-12-02,Food,Restaurants,Diner,12.50,USD,,,Checking\n';
      final bundle = _read(MigrationSource.lunchMoney, [
        const MigrationFile('lm.csv', csv),
      ]);
      expect(bundle.transactions.first.amountMinor, -1200);
      expect(
        bundle.accounts.firstWhere((a) => a.name == 'Travel Card').currencyCode,
        'JPY',
      );
      expect(bundle.transactions.last.amountMinor, -1250);
    });

    test('Goodbudget: splits from Details and fills stay behind', () {
      const csv =
          'Date,Envelope,Account,Name,Notes,Check #,Amount,Status,Details\n'
          '12/01/2026,,Checking,Costco,,,-120.00,,Groceries|-100.00||Household|-20.00\n'
          '12/02/2026,[Available],Checking,Salary,,,2000.00,,\n'
          '12/03/2026,Groceries,,Fill,,,50.00,,\n';
      final bundle = _read(MigrationSource.goodbudget, [
        const MigrationFile('history.csv', csv),
      ]);
      final costco = bundle.transactions.firstWhere(
        (t) => t.payeeName == 'Costco',
      );
      expect(costco.lines.map((l) => l.amountMinor), [-10000, -2000]);
      final salary = bundle.transactions.firstWhere(
        (t) => t.payeeName == 'Salary',
      );
      expect(salary.lines.single.envelopeSourceId, isNull);
      expect(bundle.transactions, hasLength(2));
      expect(bundle.notes.map((n) => n.code), contains('envelopeFills'));
    });

    test('another app: reads money in and out columns by name', () {
      const csv =
          'Transaction Date,Counterparty,Money Out,Money In,Category,Account\n'
          '01/12/2026,Tesco,12.34,,Groceries,Monzo\n'
          '13/12/2026,Employer,,1000.00,Income,Monzo\n';
      final bundle = _read(
        MigrationSource.otherCsv,
        [const MigrationFile('emma.csv', csv)],
        currency: 'GBP',
        order: DateOrder.dayFirst,
      );
      expect(bundle.transactions.map((t) => t.amountMinor), [-1234, 100000]);
      expect(bundle.transactions.first.date, DateTime.utc(2026, 12));
      expect(bundle.transactions.last.lines.single.envelopeSourceId, isNull);
    });

    test('another app: a file of positive amounts is spending', () {
      const csv =
          'Date,Description,Amount\n2026-12-01,Cafe,3.20\n2026-12-02,Bus,2.00\n';
      final bundle = _read(MigrationSource.otherCsv, [
        const MigrationFile('x.csv', csv),
      ]);
      expect(bundle.transactions.map((t) => t.amountMinor), [-320, -200]);
      expect(bundle.notes.map((n) => n.code), contains('signsUnknown'));
      expect(bundle.accounts.single.name, 'Imported from another app');
    });

    test('ids stay stable for identical rows', () {
      const csv =
          'Date,Merchant,Category,Account,Original Statement,Notes,Amount,Tags\n'
          '2026-12-01,Bus,Transport,Card,,,-2.00,\n'
          '2026-12-01,Bus,Transport,Card,,,-2.00,\n';
      final first = _read(MigrationSource.monarch, [
        const MigrationFile('a.csv', csv),
      ]);
      final again = _read(MigrationSource.monarch, [
        const MigrationFile('a.csv', csv),
      ]);
      final ids = first.transactions.map((t) => t.sourceId).toList();
      expect(ids.toSet(), hasLength(2));
      expect(again.transactions.map((t) => t.sourceId), ids);
    });

    test('refuses a profile file without its amount column', () {
      expect(
        () => _read(MigrationSource.monarch, [
          const MigrationFile('a.csv', 'Date,Merchant\n2026-12-01,Bus\n'),
        ]),
        throwsA(
          isA<MigrationFormatException>().having(
            (e) => e.message,
            'message',
            contains('It has: Date, Merchant'),
          ),
        ),
      );
    });
  });

  group('Xero', () {
    const contacts =
        '*ContactName,EmailAddress,FirstName,LastName,POAddressLine1,POAddressLine2,POCity,PORegion,POPostalCode,POCountry,TaxNumber,AccountNumber\n'
        'Acme Ltd,accounts@acme.example,Ada,Lovelace,1 High Street,,London,,EC1A 1AA,United Kingdom,GB123456789,ACME01\n';
    const invoices =
        'ContactName,InvoiceNumber,Reference,InvoiceDate,DueDate,Total,TaxTotal,InvoiceAmountPaid,InvoiceAmountDue,InventoryItemCode,Description,Quantity,UnitAmount,Discount,LineAmount,AccountCode,TaxType,TaxAmount,Currency,Type,Status\n'
        'Acme Ltd,INV-0041,PO-9,01/11/2026,15/11/2026,120.00,20.00,120.00,0.00,,Design work,2,50.00,,100.00,200,20% (VAT on Income),20.00,GBP,Sales invoice,Paid\n'
        'Acme Ltd,INV-0042,,13/11/2026,27/11/2026,60.00,10.00,0.00,60.00,,Hosting,1,60.00,,60.00,200,20% (VAT on Income),10.00,GBP,Sales invoice,Awaiting Payment\n'
        'Acme Ltd,CN-0001,,20/11/2026,,12.00,2.00,0.00,12.00,,Refund,1,-10.00,,-10.00,200,20% (VAT on Income),-2.00,GBP,Sales credit note,Awaiting Payment\n';
    const bills =
        'ContactName,InvoiceNumber,InvoiceDate,DueDate,Description,Quantity,UnitAmount,AccountCode,TaxType,TaxAmount,Currency\n'
        'Paper Co,B-77,02/11/2026,30/11/2026,Paper,3,1.333,429,No VAT,0.00,GBP\n';

    test('reads contacts, invoices, credit notes and bills', () {
      final bundle = _read(
        MigrationSource.xero,
        [
          const MigrationFile('Contacts.csv', contacts),
          const MigrationFile('Invoices.csv', invoices),
          const MigrationFile('Bills.csv', bills),
        ],
        currency: 'GBP',
        order: DateOrder.dayFirst,
      );
      final acme = bundle.contacts.firstWhere((c) => c.name == 'Acme Ltd');
      expect(acme.email, 'accounts@acme.example');
      expect(acme.addressLines, ['1 High Street']);
      expect(acme.postalCode, 'EC1A 1AA');
      expect(acme.taxNumber, 'GB123456789');
      expect(acme.isCustomer, isTrue);
      final paper = bundle.contacts.firstWhere((c) => c.name == 'Paper Co');
      expect(paper.isSupplier, isTrue);

      final paid = bundle.invoices.firstWhere((i) => i.number == 'INV-0041');
      expect(paid.kind, MigrationInvoiceKind.sales);
      expect(paid.status, MigrationInvoiceStatus.paid);
      expect(paid.taxInclusive, isFalse);
      expect(paid.subtotalMinor, 10000);
      expect(paid.taxMinor, 2000);
      expect(paid.totalMinor, 12000);
      expect(paid.issueDate, DateTime.utc(2026, 11));
      expect(paid.reference, 'PO-9');
      expect(paid.lines.single.quantity, '2');
      expect(paid.lines.single.unitAmount, '50.00');

      final inclusive = bundle.invoices.firstWhere(
        (i) => i.number == 'INV-0042',
      );
      expect(inclusive.taxInclusive, isTrue);
      expect(inclusive.subtotalMinor, 5000);
      expect(inclusive.dueMinor, 6000);

      final credit = bundle.invoices.firstWhere((i) => i.number == 'CN-0001');
      expect(credit.kind, MigrationInvoiceKind.salesCredit);
      expect(credit.lines.single.lineAmountMinor, 1000);

      final bill = bundle.invoices.firstWhere((i) => i.number == 'B-77');
      expect(bill.kind, MigrationInvoiceKind.bill);
      // 3 x 1.333 = 3.999, rounded to 4.00.
      expect(bill.lines.single.lineAmountMinor, 400);
      expect(bill.lines.single.unitAmount, '1.333');
      expect(bundle.notes.map((n) => n.code), contains('invoiceTaxAssumed'));
    });

    test('is found from its headers', () {
      expect(
        MigrationReader.detect([const MigrationFile('Contacts.csv', contacts)]),
        MigrationSource.xero,
      );
    });
  });
}
