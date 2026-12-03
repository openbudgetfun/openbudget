import 'package:openbudget_server/src/agent/agent_endpoint.dart';
import 'package:openbudget_server/src/generated/protocol.dart';
import 'package:serverpod/serverpod.dart';
import 'package:test/test.dart';

class _UnusedSession implements Session {
  @override
  dynamic noSuchMethod(Invocation invocation) => super.noSuchMethod(invocation);
}

class _ScriptedEndpoint extends AgentEndpoint {
  _ScriptedEndpoint(this.events);
  final Stream<AgentEvent> events;

  @override
  Stream<AgentEvent> chat(
    Session session,
    UuidValue entityId,
    UuidValue? conversationId,
    String message,
  ) => events;
}

void main() {
  final id = UuidValue.fromString('10000000-0000-4000-8000-000000000001');
  final session = _UnusedSession();
  AgentEvent event(AgentEventKind kind, {String? text}) =>
      AgentEvent(kind: kind, conversationId: id, text: text);

  test('returns the conversation only after a reply and done', () async {
    final endpoint = _ScriptedEndpoint(
      Stream.fromIterable([
        event(AgentEventKind.usage),
        event(AgentEventKind.textDelta, text: 'A reply'),
        event(AgentEventKind.done),
      ]),
    );
    expect(await endpoint.chatComplete(session, id, null, 'Hello'), id);
  });

  test('rejects an incomplete turn and propagates stream failures', () async {
    for (final events in [
      Stream<AgentEvent>.fromIterable([event(AgentEventKind.done)]),
      Stream<AgentEvent>.fromIterable([
        event(AgentEventKind.textDelta, text: 'A reply'),
      ]),
      Stream<AgentEvent>.error(StateError('interrupted')),
    ]) {
      await expectLater(
        _ScriptedEndpoint(events).chatComplete(session, id, null, 'Hello'),
        throwsStateError,
      );
    }
  });
}
