import 'package:openbudget_core/openbudget_core.dart';
import 'package:openbudget_server/src/generated/protocol.dart';
import 'package:openbudget_server/src/notices/notice_service.dart';
import 'package:serverpod/serverpod.dart';

/// Tracked fine, penalty and fee notices, and the review of what fines and
/// fees cost. Every method requires sign-in and delegates to
/// [NoticeService], which owns the entity boundary.
class NoticeEndpoint extends Endpoint {
  @override
  bool get requireLogin => true;

  /// Open and challenged notices, soonest deadline first; with
  /// [includeClosed], the paid, cancelled and closed ones after them.
  Future<List<Notice>> list(
    Session session,
    UuidValue entityId, {
    bool? includeClosed,
  }) => NoticeService.list(
    session,
    entityId: entityId,
    includeClosed: includeClosed ?? false,
  );

  /// Tracks a notice and fills the deadlines its letter does not print.
  Future<Notice> create(
    Session session,
    UuidValue entityId,
    NoticeDraft draft,
  ) => NoticeService.create(session, entityId: entityId, draft: draft);

  /// Records a challenge, payment, cancellation or reminder setting.
  Future<Notice> update(
    Session session,
    UuidValue noticeId, {
    NoticeStatus? status,
    int? paidMinor,
    DateTime? paidOn,
    bool? remindByEmail,
    String? note,
    bool? clearNote,
  }) => NoticeService.update(
    session,
    noticeId: noticeId,
    status: status,
    paidMinor: paidMinor,
    paidOn: paidOn,
    remindByEmail: remindByEmail,
    note: note,
    clearNote: clearNote ?? false,
  );

  /// Stops tracking a notice.
  Future<Notice> delete(Session session, UuidValue noticeId) =>
      NoticeService.delete(session, noticeId: noticeId);

  /// What fines and fees cost over the last [months] months (12 by
  /// default), and what on-time action could have kept or did keep.
  Future<FineReviewView> review(
    Session session,
    UuidValue entityId, {
    int? months,
  }) => NoticeService.review(session, entityId: entityId, months: months ?? 12);
}
