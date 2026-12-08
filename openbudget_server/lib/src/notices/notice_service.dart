import 'package:openbudget_core/openbudget_core.dart';
import 'package:openbudget_server/src/common/currency_validation.dart';
import 'package:openbudget_server/src/entities/entity_access.dart';
import 'package:openbudget_server/src/entities/entity_clock.dart';
import 'package:openbudget_server/src/generated/protocol.dart' hide Transaction;
import 'package:openbudget_server/src/generated/protocol.dart' as protocol;
import 'package:serverpod/serverpod.dart';

/// Owns tracked fine, penalty and fee notices and the review of what fines
/// and fees cost (docs/fines-and-deadlines.md).
///
/// Every read and write crosses [EntityAccess]. Nothing here pays, submits
/// or sends anything for the person except the reminders they turned on.
abstract final class NoticeService {
  static final _log = ObLogger('NoticeService');

  /// The longest issuer or appeal body name kept.
  static const int maxNameLength = 200;

  /// The longest reference kept.
  static const int maxReferenceLength = 64;

  /// The longest note kept.
  static const int maxNoteLength = 2000;

  /// The most stages or deadlines one notice holds.
  static const int maxSteps = 12;

  /// The most steps read from a letter that one notice keeps.
  static const int maxLetterSteps = 8;

  /// The longest step read from a letter.
  static const int maxStepLength = 240;

  /// The window a review may cover, in months.
  static const int maxReviewMonths = 36;

  /// What every review assumes, in plain words.
  static const List<String> reviewAssumptions = <String>[
    _assumeFound,
    _assumeCeiling,
    _assumeKept,
  ];

  static const String _assumeFound =
      'Payments are found by their description and payee, so a fine or fee '
      'with an unusual description is missed.';
  static const String _assumeCeiling =
      'Savings are ceilings: a payment alone does not show whether it was '
      'already the reduced amount.';
  static const String _assumeKept =
      'What tracked notices kept counts reductions taken and charges '
      "cancelled, against each notice's full amount.";

  /// The guidance disclaimer key shown with a review.
  static const String disclaimerKey = 'guidance.general';

  /// Notices of an owned entity: open and challenged ones first, each group
  /// by its next deadline, then the rest newest first.
  static Future<List<Notice>> list(
    Session session, {
    required UuidValue entityId,
    bool includeClosed = false,
    SystemEntityOwner? systemOwner,
  }) async {
    await EntityAccess.requireAccess(
      session,
      entityId,
      systemOwner: systemOwner,
      permission: EntityPermission.read,
    );
    final rows = await Notice.db.find(
      session,
      where: (t) => includeClosed
          ? t.entityId.equals(entityId)
          : t.entityId.equals(entityId) &
                t.status.inSet({NoticeStatus.open, NoticeStatus.challenged}),
      orderBy: (t) => t.issuedOn.desc(),
    );
    return rows..sort(_byUrgency);
  }

  /// Tracks a notice read from a letter or typed in, filling any deadline
  /// the letter does not print from the default rules. The same letter
  /// read again updates the notice already tracked rather than adding one.
  static Future<Notice> create(
    Session session, {
    required UuidValue entityId,
    required NoticeDraft draft,
  }) async {
    final entity = await EntityAccess.requireAccess(session, entityId);
    if (entity.archivedAt != null) {
      throw ValidationException(
        message: 'An archived entity rejects new notices',
      );
    }
    final issuer = _requireText(draft.issuer, 'issuer', maxNameLength);
    final reference = _optionalText(
      draft.reference,
      'reference',
      maxReferenceLength,
    );
    final appealTo = _optionalText(draft.appealTo, 'appealTo', maxNameLength);
    final note = _optionalText(draft.note, 'note', maxNoteLength);
    final currencyCode = requireSupportedCurrency(draft.currencyCode);
    _requireAmount(draft.fullAmountMinor, 'fullAmountMinor');
    if (draft.reducedAmountMinor case final reduced?) {
      _requireAmount(reduced, 'reducedAmountMinor');
      if (reduced > draft.fullAmountMinor) {
        throw ValidationException(
          message: 'reducedAmountMinor is more than fullAmountMinor',
        );
      }
    }
    final issuedOn = _requireCivilDate(draft.issuedOn, 'issuedOn');
    final offenceOn = draft.offenceOn == null
        ? null
        : _requireCivilDate(draft.offenceOn!, 'offenceOn');
    if (draft.stages.length > maxSteps || draft.deadlines.length > maxSteps) {
      throw ValidationException(message: 'Too many stages or deadlines');
    }
    for (final stage in draft.stages) {
      _requireAmount(stage.amountMinor, 'stage amountMinor');
      if (stage.until case final until?) {
        _requireCivilDate(until, 'stage until');
      }
    }
    for (final deadline in draft.deadlines) {
      _requireCivilDate(deadline.dueOn, 'deadline dueOn');
    }
    final steps = draft.steps ?? const <String>[];
    if (steps.length > maxLetterSteps) {
      throw ValidationException(message: 'Too many steps');
    }
    final letterSteps = [
      for (final step in steps) _requireText(step, 'step', maxStepLength),
    ];

    final schedule = defaultNoticeSchedule(
      kind: draft.kind,
      issuedOn: issuedOn,
      fullAmountMinor: draft.fullAmountMinor,
      reducedAmountMinor: draft.reducedAmountMinor,
      byPost: draft.byPost,
      letterStages: draft.stages,
      letterDeadlines: draft.deadlines,
    );
    final now = DateTime.now().toUtc();
    final same = await _sameLetter(
      session,
      entityId: entityId,
      kind: draft.kind,
      reference: reference,
      issuer: issuer,
      issuedOn: issuedOn,
    );
    if (same != null) {
      // The same letter read again, such as with its back page: its facts
      // are replaced, and what the person recorded on it stays.
      _log.info(
        'Updating tracked notice entity=$entityId kind=${draft.kind.name}',
      );
      return Notice.db.updateRow(
        session,
        same.copyWith(
          issuer: issuer,
          reference: reference ?? same.reference,
          currencyCode: currencyCode,
          fullAmountMinor: draft.fullAmountMinor,
          issuedOn: issuedOn,
          offenceOn: offenceOn ?? same.offenceOn,
          stages: schedule.stages,
          deadlines: schedule.deadlines,
          appealTo: appealTo ?? same.appealTo,
          steps: letterSteps.isEmpty ? same.steps : letterSteps,
          updatedAt: now,
        ),
      );
    }
    _log.info('Tracking notice entity=$entityId kind=${draft.kind.name}');
    return Notice.db.insertRow(
      session,
      Notice(
        entityId: entityId,
        kind: draft.kind,
        issuer: issuer,
        reference: reference,
        currencyCode: currencyCode,
        fullAmountMinor: draft.fullAmountMinor,
        issuedOn: issuedOn,
        offenceOn: offenceOn,
        stages: schedule.stages,
        deadlines: schedule.deadlines,
        appealTo: appealTo,
        steps: letterSteps.isEmpty ? null : letterSteps,
        remindByEmail: draft.remindByEmail,
        note: note,
        createdAt: now,
        updatedAt: now,
      ),
    );
  }

  /// An open or challenged notice of the same kind from the same letter:
  /// the same reference when the letter has one, otherwise the same issuer
  /// and date of notice.
  static Future<Notice?> _sameLetter(
    Session session, {
    required UuidValue entityId,
    required NoticeKind kind,
    required String? reference,
    required String issuer,
    required DateTime issuedOn,
  }) async {
    final open = await Notice.db.find(
      session,
      where: (t) =>
          t.entityId.equals(entityId) &
          t.kind.equals(kind) &
          t.status.inSet({NoticeStatus.open, NoticeStatus.challenged}),
    );
    String fold(String text) => text.trim().toLowerCase();
    for (final notice in open) {
      final matches = reference != null && notice.reference != null
          ? fold(notice.reference!) == fold(reference)
          : fold(notice.issuer) == fold(issuer) && notice.issuedOn == issuedOn;
      if (matches) return notice;
    }
    return null;
  }

  /// Records what happened to a notice: a challenge, a payment, a
  /// cancellation, or a reminder setting.
  static Future<Notice> update(
    Session session, {
    required UuidValue noticeId,
    NoticeStatus? status,
    int? paidMinor,
    DateTime? paidOn,
    bool? remindByEmail,
    String? note,
    bool clearNote = false,
  }) async {
    final notice = await _requireOwnedNotice(session, noticeId);
    if (paidMinor != null) _requireAmount(paidMinor, 'paidMinor');
    final paidDate = paidOn == null
        ? null
        : _requireCivilDate(paidOn, 'paidOn');
    final nextStatus = status ?? notice.status;
    if (nextStatus == NoticeStatus.paid &&
        (paidMinor ?? notice.paidMinor) == null) {
      throw ValidationException(message: 'A paid notice needs paidMinor');
    }
    return Notice.db.updateRow(
      session,
      notice.copyWith(
        status: nextStatus,
        paidMinor: paidMinor ?? notice.paidMinor,
        paidOn: paidDate ?? notice.paidOn,
        remindByEmail: remindByEmail ?? notice.remindByEmail,
        note: clearNote
            ? null
            : _optionalText(note, 'note', maxNoteLength) ?? notice.note,
        updatedAt: DateTime.now().toUtc(),
      ),
    );
  }

  /// Stops tracking a notice.
  static Future<Notice> delete(
    Session session, {
    required UuidValue noticeId,
  }) async {
    final notice = await _requireOwnedNotice(session, noticeId);
    await Notice.db.deleteRow(session, notice);
    return notice;
  }

  /// What fines and fees cost over the last [months] months up to the
  /// entity's today, and what on-time action could have kept or did keep.
  static Future<FineReviewView> review(
    Session session, {
    required UuidValue entityId,
    int months = 12,
    DateTime? now,
    SystemEntityOwner? systemOwner,
  }) async {
    if (months < 1 || months > maxReviewMonths) {
      throw ValidationException(
        message: 'months must be between 1 and $maxReviewMonths',
      );
    }
    final entity = await EntityAccess.requireAccess(
      session,
      entityId,
      systemOwner: systemOwner,
    );
    final to = EntityClock.today(entity, now: now);
    final from = DateTime.utc(to.year, to.month - months, to.day + 1);

    final transactions = await protocol.Transaction.db.find(
      session,
      where: (t) =>
          t.entityId.equals(entityId) &
          (t.date >= from) &
          (t.date <= to) &
          (t.amountMinor < 0),
    );
    final accounts = {
      for (final account in await Account.db.find(
        session,
        where: (t) => t.entityId.equals(entityId),
      ))
        account.id: account,
    };
    final payeeIds = {
      for (final row in transactions)
        if (row.payeeId != null) row.payeeId!,
    };
    final payees = payeeIds.isEmpty
        ? const <UuidValue, Payee>{}
        : {
            for (final payee in await Payee.db.find(
              session,
              where: (t) => t.id.inSet(payeeIds),
            ))
              payee.id: payee,
          };
    final notices = await Notice.db.find(
      session,
      where: (t) => t.entityId.equals(entityId),
    );

    final reviews = reviewFinesAndFees(
      payments: [
        for (final row in transactions)
          if (accounts[row.accountId] case final account?)
            (
              date: row.date,
              amountMinor: -row.amountMinor,
              currencyCode: account.currencyCode,
              text: [
                row.description,
                if (row.payeeId != null) payees[row.payeeId]?.name ?? '',
                row.memo ?? '',
              ].join(' '),
            ),
      ],
      notices: [
        for (final notice in notices)
          (
            kind: notice.kind,
            status: notice.status,
            currencyCode: notice.currencyCode,
            fullAmountMinor: notice.fullAmountMinor,
            paidMinor: notice.paidMinor,
            issuedOn: notice.issuedOn,
            paidOn: notice.paidOn,
          ),
      ],
      from: from,
      to: to,
    );

    final currencies = <FineReviewCurrencyView>[
      for (final review in reviews)
        FineReviewCurrencyView(
          currencyCode: review.currencyCode,
          spentMinor: review.spentMinor,
          couldHaveSavedUpToMinor: review.couldHaveSavedUpToMinor,
          hasSavedMinor: review.hasSavedMinor,
          monthlyUpToMinor: review.monthlyUpToMinor(months),
          lines: [
            for (final line
                in review.lines.values.toList()
                  ..sort((a, b) => b.spentMinor.compareTo(a.spentMinor)))
              FineReviewLineView(
                kind: line.kind,
                count: line.count,
                spentMinor: line.spentMinor,
                savingUpToMinor: line.savingUpToMinor,
                assumption: feeSavingAssumption(line.kind),
              ),
          ],
        ),
    ];
    return FineReviewView(
      from: from,
      to: to,
      months: months,
      currencies: currencies,
      assumptions: reviewAssumptions,
      disclaimerKey: disclaimerKey,
    );
  }

  static Future<Notice> _requireOwnedNotice(
    Session session,
    UuidValue noticeId,
  ) async {
    final notice = await Notice.db.findById(session, noticeId);
    if (notice == null) throw NotFoundException(message: 'Notice not found');
    await EntityAccess.requireAccess(session, notice.entityId);
    return notice;
  }

  static int _byUrgency(Notice a, Notice b) {
    final aOpen = _isActive(a);
    final bOpen = _isActive(b);
    if (aOpen != bOpen) return aOpen ? -1 : 1;
    if (!aOpen) return b.issuedOn.compareTo(a.issuedOn);
    final aNext = _nextDue(a);
    final bNext = _nextDue(b);
    if (aNext == null) return bNext == null ? 0 : 1;
    if (bNext == null) return -1;
    return aNext.compareTo(bNext);
  }

  static bool _isActive(Notice notice) =>
      notice.status == NoticeStatus.open ||
      notice.status == NoticeStatus.challenged;

  static DateTime? _nextDue(Notice notice) {
    final today = DateTime.now().toUtc();
    final day = DateTime.utc(today.year, today.month, today.day);
    DateTime? next;
    for (final deadline in notice.deadlines) {
      if (!deadline.dueOn.isBefore(day) &&
          (next == null || deadline.dueOn.isBefore(next))) {
        next = deadline.dueOn;
      }
    }
    return next;
  }

  static String _requireText(String raw, String field, int max) {
    final text = raw.trim();
    if (text.isEmpty || text.length > max) {
      throw ValidationException(
        message: '$field must be 1 to $max characters',
      );
    }
    return text;
  }

  static String? _optionalText(String? raw, String field, int max) {
    final text = raw?.trim();
    if (text == null || text.isEmpty) return null;
    if (text.length > max) {
      throw ValidationException(message: '$field is longer than $max');
    }
    return text;
  }

  static void _requireAmount(int amountMinor, String field) {
    if (amountMinor < 0 || amountMinor > maxSafeMinor) {
      throw ValidationException(
        message: '$field must be a nonnegative ledger amount',
      );
    }
  }

  static DateTime _requireCivilDate(DateTime date, String field) {
    if (!isCivilDate(date)) {
      throw ValidationException(
        message: '$field must be a calendar date at UTC midnight',
      );
    }
    return date;
  }
}
