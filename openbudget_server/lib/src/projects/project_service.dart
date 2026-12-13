import 'dart:convert';

import 'package:openbudget_core/openbudget_core.dart';
import 'package:openbudget_server/src/agent/agent_access.dart';
import 'package:openbudget_server/src/entities/entity_clock.dart';
import 'package:openbudget_server/src/generated/protocol.dart';
import 'package:serverpod/serverpod.dart';

/// Both transports use the same identity, budget, validation and CAS checks.
/// Only project_draft is writable. Opening a draft never reloads balances.
abstract final class ProjectService {
  static ProjectJson decode(String request) {
    if (request.length <= 65536) {
      final value = jsonDecode(request);
      if (value is ProjectJson) return value;
    }
    throw const FormatException('Expected a small project object.');
  }

  // Projections are server-owned. Neither a project edit nor a new draft
  // copied from the editable fields can create or overwrite them.
  static ProjectJson withPurchases(ProjectJson plan, ProjectJson projections) {
    if (projections.isEmpty) return plan;
    if (plan['flows'] is! List || (plan['flows']! as List).isEmpty) {
      throw const FormatException('Keep at least one project item.');
    }
    return {
      ...plan,
      'flows': [
        ...plan['flows']! as List,
        ..._outstanding(plan, projections),
      ],
    };
  }

  static Iterable<ProjectJson> _outstanding(
    ProjectJson plan,
    ProjectJson projections,
  ) sync* {
    for (final link in projections.values.cast<ProjectJson>()) {
      final flows = (link['flows']! as List).cast<ProjectJson>();
      for (final (i, flow) in flows.indexed) {
        final cost = PurchaseForecast.atOpening(flow, i, plan['start'], link);
        if (cost != null) yield cost;
      }
    }
  }

  static ProjectJson _report(
    ProjectJson plan,
    ProjectJson links,
    String currency,
  ) {
    final report = ProjectForecast.calculate(
      withPurchases(plan, links),
      currency,
    );
    final review = _outstanding(
      plan,
      links,
    ).where((flow) => flow['date'] == plan['start']).length;
    if (review > 0) {
      report['openingReview'] =
          '$review linked payment(s) reserved at opening. Confirm any already reflected in opening cash in Projects.';
    }
    return report;
  }

  // The app sends only changed checkboxes against a saved revision.
  // The index refers to an immutable flow within that exact projection.
  static void _resolve(
    ProjectJson links,
    ProjectJson edits,
    Object? opening,
  ) {
    for (final entry in edits.entries) {
      final link = links[entry.key] as ProjectJson?;
      final changes = entry.value;
      if (link == null || changes is! ProjectJson || opening is! String) {
        throw const FormatException('Reopen the project to review payments.');
      }
      final flows = (link['flows']! as List).cast<ProjectJson>();
      final included = link['included'] as ProjectJson? ?? <String, Object?>{};
      for (final change in changes.entries) {
        final i = int.tryParse(change.key);
        if (i == null ||
            i < 0 ||
            i >= flows.length ||
            '$i' != change.key ||
            change.value is! bool ||
            (flows[i]['date']! as String).compareTo(opening) > 0) {
          throw const FormatException('Review payments on or before opening.');
        }
        if (change.value == true) {
          included[change.key] = opening;
        } else {
          included.remove(change.key);
        }
      }
      if (included.isEmpty) {
        link.remove('included');
      } else {
        link['included'] = included;
      }
    }
  }

  static String encode(ProjectJson plan, ProjectJson projections) {
    final value = jsonEncode({
      ...plan,
      if (projections.isNotEmpty) 'purchases': projections,
    });
    if (value.length > 65536) throw const FormatException('Draft too large.');
    return value;
  }

  static Future<ProjectJson> run(
    Session session,
    UuidValue owner,
    UuidValue budget,
    String operation,
    ProjectJson request, {
    bool fromApp = false,
  }) async {
    final entity = await requireAgentEntity(
      session,
      userId: owner,
      entityId: budget,
    );
    final currency = entity.baseCurrencyCode;
    final keys = request.keys.toSet();
    final id = request['projectId'];
    final revision = request['revision'];
    if (operation == 'baseline' && keys.isEmpty) {
      final accounts = await Account.db.find(
        session,
        where: (t) => t.entityId.equals(budget) & t.closedAt.equals(null),
      );
      final drafts = await ProjectDraft.db.find(
        session,
        where: (t) => t.userId.equals(owner) & t.entityId.equals(budget),
        orderByList: (t) => [t.updatedAt.desc()],
      );
      return {
        'currency': currency,
        'start': EntityClock.today(entity).toIso8601String().substring(0, 10),
        'openingMinor': accounts
            .where(
              (a) =>
                  a.onBudget &&
                  a.currencyCode == currency &&
                  const {
                    AccountKind.cash,
                    AccountKind.checking,
                    AccountKind.savings,
                  }.contains(a.kind),
            )
            .fold<int>(0, (total, a) => total + a.balanceMinor),
        'projects': [
          for (final d in drafts)
            {
              'projectId': d.id.toString(),
              'title': d.title,
              'revision': d.revision,
            },
        ],
      };
    }
    if (operation == 'open' && keys.length == 1 && id is String) {
      final row = await ProjectDraft.db.findFirstRow(
        session,
        where: (t) =>
            t.id.equals(UuidValue.withValidation(id)) &
            t.userId.equals(owner) &
            t.entityId.equals(budget),
      );
      if (row == null) throw NotFoundException(message: 'Project not found.');
      final plan = decode(row.planJson);
      final purchases = plan.remove('purchases') as ProjectJson? ?? {};
      return {
        'projectId': id,
        'revision': row.revision,
        'plan': plan,
        'purchases': purchases,
        'report': _report(plan, purchases, currency),
      };
    }
    final edits = request['includedPayments'];
    if (fromApp && edits is ProjectJson && id is String) {
      keys.remove('includedPayments');
    }
    final plan = request['plan'];
    if (plan is! ProjectJson ||
        !{'simulate', 'save'}.contains(operation) ||
        !(keys.length == 1 ||
            (keys.length == 3 &&
                id is String &&
                revision is int &&
                revision > 0))) {
      throw const FormatException(
        'Use a plan alone or save with both projectId and revision.',
      );
    }
    var purchases = <String, Object?>{};
    if (id is String && revision is int) {
      final existing = await ProjectDraft.db.findFirstRow(
        session,
        where: (t) =>
            t.id.equals(UuidValue.withValidation(id)) &
            t.userId.equals(owner) &
            t.entityId.equals(budget) &
            t.revision.equals(revision),
      );
      if (existing == null) {
        throw ValidationException(
          message: 'Project missing or changed. Reopen before editing.',
        );
      }
      purchases = decode(existing.planJson)['purchases'] as ProjectJson? ?? {};
    }
    if (edits is ProjectJson) _resolve(purchases, edits, plan['start']);
    final report = _report(plan, purchases, currency);
    if (operation == 'simulate') {
      return {'plan': plan, 'purchases': purchases, 'report': report};
    }
    final title = plan['title']! as String;
    final json = encode(plan, purchases);
    final ProjectDraft saved;
    if (id is String && revision is int) {
      final uuid = UuidValue.withValidation(id);
      final rows = await ProjectDraft.db.updateWhere(
        session,
        columnValues: (t) => [
          t.title(title),
          t.planJson(json),
          t.revision(revision + 1),
          t.updatedAt(DateTime.now().toUtc()),
        ],
        where: (t) =>
            t.id.equals(uuid) &
            t.userId.equals(owner) &
            t.entityId.equals(budget) &
            t.revision.equals(revision),
      );
      if (rows.isEmpty) {
        throw ValidationException(
          message: 'Project missing or changed. Reopen before editing.',
        );
      }
      saved = rows.single;
    } else {
      saved = await ProjectDraft.db.insertRow(
        session,
        ProjectDraft(
          userId: owner,
          entityId: budget,
          title: title,
          planJson: json,
          revision: 1,
        ),
      );
    }
    return {
      'projectId': saved.id.toString(),
      'revision': saved.revision,
      'purchases': purchases,
      'plan': plan,
      'report': report,
    };
  }
}
