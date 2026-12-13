import 'dart:convert';

import 'package:openbudget_server/src/agent/agent_access.dart';
import 'package:openbudget_server/src/generated/protocol.dart';
import 'package:openbudget_server/src/projects/project_service.dart';
import 'package:openbudget_server/src/projects/purchase_service.dart';
import 'package:serverpod/serverpod.dart';

class ProjectEndpoint extends Endpoint {
  @override
  bool get requireLogin => true;

  Future<String> forecast(
    Session session,
    UuidValue entityId,
    String operation,
    String request,
  ) async {
    try {
      if (operation.startsWith('purchase.')) {
        return jsonEncode(
          await PurchaseService.run(
            session,
            requireAgentUserId(session),
            entityId,
            operation.substring('purchase.'.length),
            ProjectService.decode(request),
          ),
        );
      }
      return jsonEncode(
        await ProjectService.run(
          session,
          requireAgentUserId(session),
          entityId,
          operation,
          ProjectService.decode(request),
          fromApp: true,
        ),
      );
    } on FormatException catch (error) {
      return jsonEncode({'error': error.message});
    } on ValidationException catch (error) {
      return jsonEncode({'error': error.message});
    }
  }
}
