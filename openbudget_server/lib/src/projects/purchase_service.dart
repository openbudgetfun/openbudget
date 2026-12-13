import 'dart:convert';

import 'package:openbudget_core/openbudget_core.dart';
import 'package:openbudget_server/src/agent/agent_access.dart';
import 'package:openbudget_server/src/generated/protocol.dart';
import 'package:openbudget_server/src/projects/project_service.dart';
import 'package:serverpod/serverpod.dart';

/// Only the authenticated app exposes select. A single transaction checks
/// both versions and swaps the projection keyed by the durable decision ID.
abstract final class PurchaseService {
  static Never _conflict() => throw ValidationException(
    message: 'Draft missing or changed. Reopen before editing.',
  );

  static Future<ProjectJson> run(
    Session session,
    UuidValue owner,
    UuidValue budget,
    String operation,
    ProjectJson request,
  ) async {
    final entity = await requireAgentEntity(
      session,
      userId: owner,
      entityId: budget,
    );
    final currency = entity.baseCurrencyCode;
    if (operation == 'list' && request.isEmpty) {
      final rows = await PurchaseDecision.db.find(
        session,
        where: (t) => t.userId.equals(owner) & t.entityId.equals(budget),
        orderByList: (t) => [t.updatedAt.desc()],
      );
      return {
        'decisions': [
          for (final row in rows)
            {
              'decisionId': row.id.toString(),
              'title': row.title,
              'revision': row.revision,
              'selectedPlan': ?row.selectedPlan,
              'projectId': ?row.projectId?.toString(),
            },
        ],
      };
    }
    final select = operation == 'select';
    final save = operation == 'save';
    final opening = operation == 'open';
    final id = request['decisionId'];
    final rev = request['revision'];
    final versioned = id is String && rev is int && rev > 0;
    final valid = switch (operation) {
      'open' => id is String && request.length == 1,
      'simulate' || 'save' =>
        request['decision'] is ProjectJson &&
            (request.length == 1 || (versioned && request.length == 3)),
      'select' =>
        versioned &&
            request.length == 4 &&
            request['projectRevision'] is int &&
            request.containsKey('planId') &&
            (request['planId'] == null || request['planId'] is String),
      _ => false,
    };
    if (!valid) throw const FormatException('Check decision, ID and revision.');
    return session.db.transaction((tx) async {
      PurchaseDecision? row;
      if (id is String) {
        row = await PurchaseDecision.db.findFirstRow(
          session,
          transaction: tx,
          where: (t) =>
              t.id.equals(UuidValue.withValidation(id)) &
              t.userId.equals(owner) &
              t.entityId.equals(budget),
          lockMode: LockMode.forUpdate,
        );
        if (row == null) {
          throw NotFoundException(message: 'Purchase not found.');
        }
        if (!opening && row.revision != rev) _conflict();
        if (save && row.selectedPlan != null) {
          throw const FormatException(
            'Remove the selection in Purchases before editing.',
          );
        }
      }
      final decision = select || opening
          ? ProjectService.decode(row!.planJson)
          : request['decision']! as ProjectJson;
      final rawProject = decision['projectId'];
      ProjectDraft? project;
      ProjectJson? plan;
      final projections = <String, Object?>{};
      ProjectJson? selected;
      if (rawProject is String) {
        final uuid = UuidValue.withValidation(rawProject);
        project = await ProjectDraft.db.findFirstRow(
          session,
          transaction: tx,
          where: (t) =>
              t.id.equals(uuid) &
              t.userId.equals(owner) &
              t.entityId.equals(budget),
          lockMode: LockMode.forUpdate,
        );
        if (project == null) {
          throw NotFoundException(message: 'Project not found.');
        }
        plan = ProjectService.decode(project.planJson);
        projections.addAll(plan.remove('purchases') as ProjectJson? ?? {});
        selected = projections.remove(row?.id.toString()) as ProjectJson?;
      }
      if (select &&
          (project == null || project.revision != request['projectRevision'])) {
        _conflict();
      }
      // An edited project may no longer cover the old order date, or
      // leave space for every alternative. Never trap a saved selection.
      ProjectJson? report;
      String? issue;
      try {
        report = PurchaseForecast.compare(
          decision,
          currency,
          selected: opening ? selected : null,
          project: plan == null
              ? null
              : ProjectService.withPurchases(plan, projections),
        );
      } on FormatException catch (error) {
        if (!opening && !(select && request['planId'] == null)) rethrow;
        issue = error.message;
      }
      if (save) {
        final json = ProjectService.encode(decision, {});
        for (final entry in PurchaseForecast.references(decision).entries) {
          final details = jsonEncode(entry.value);
          final inserted = await PurchaseReference.db.insert(
            session,
            [
              PurchaseReference(
                userId: owner,
                entityId: budget,
                reference: entry.key,
                detailsJson: details,
              ),
            ],
            transaction: tx,
            ignoreConflicts: true,
          );
          if (inserted.isEmpty) {
            final prior = await PurchaseReference.db.findFirstRow(
              session,
              transaction: tx,
              where: (t) =>
                  t.userId.equals(owner) &
                  t.entityId.equals(budget) &
                  t.reference.equals(entry.key),
            );
            if (prior?.detailsJson != details) {
              throw FormatException('Use a new ID for changed ${entry.key}.');
            }
          }
        }
        final title = decision['title']! as String;
        if (row == null) {
          row = await PurchaseDecision.db.insertRow(
            session,
            PurchaseDecision(
              userId: owner,
              entityId: budget,
              projectId: project?.id,
              title: title,
              planJson: json,
              revision: 1,
            ),
            transaction: tx,
          );
        } else {
          row
            ..planJson = json
            ..projectId = project?.id
            ..title = title;
        }
      }
      if (select) {
        final choice = request['planId'] as String?;
        if (choice != null) {
          final option = (report!['options']! as List<ProjectJson>)
              .where((o) => o['planId'] == choice)
              .firstOrNull;
          if (option?['historical'] == true || selected?['included'] != null) {
            throw const FormatException(
              'Review linked payments before replacing a schedule. New orders must start on or after opening.',
            );
          }
          if (option == null || option['flows'] == null) {
            throw const FormatException(
              'Choose a complete, unexpired schedule.',
            );
          }
          projections[row!.id.toString()] = {
            'planId': choice,
            'offerId': option['offerId'],
            'flows': option['flows'],
          };
        }
        row!.selectedPlan = choice;
        project!
          ..planJson = ProjectService.encode(plan!, projections)
          ..revision += 1
          ..updatedAt = DateTime.now().toUtc();
        await ProjectDraft.db.updateRow(session, project, transaction: tx);
      }
      if ((save || select) && id != null) {
        row!
          ..revision += 1
          ..updatedAt = DateTime.now().toUtc();
        await PurchaseDecision.db.updateRow(session, row, transaction: tx);
      }
      return {
        if (row != null) ...{
          'decisionId': row.id.toString(),
          'revision': row.revision,
          'selectedPlan': ?row.selectedPlan,
        },
        'projectRevision': ?project?.revision,
        if (opening && selected?['included'] != null)
          'hasIncludedPayments': true,
        'decision': decision,
        'report': ?report,
        'comparisonIssue': ?issue,
      };
    });
  }
}
