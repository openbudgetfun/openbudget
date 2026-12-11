import 'dart:convert';

import 'package:openbudget_server/src/money_guide/citation_resolver.dart';

/// Tool results actually sent to the model during one fresh conversation.
final class EvalEvidence {
  final Set<String> successfulTools = {};
  final Map<String, String> skillsByKey = {};
  final CitationCatalogue _citations = CitationCatalogue();

  Set<String> get retrievedKeys => _citations.keys;

  /// Reads the outbound provider messages, where compaction may omit a body
  /// even though the server still has enough information to resolve its key.
  void addMessages(Object? messages) {
    if (messages is! List<Object?>) return;

    final toolsByCall = <String, String>{};
    for (final message in messages.whereType<Map<String, Object?>>()) {
      switch (message) {
        case {'role': 'assistant', 'tool_calls': final List<Object?> calls}:
          for (final call in calls) {
            if (call case {
              'id': final String id,
              'function': {'name': final String name},
            }) {
              toolsByCall[id] = name;
            }
          }
        case {
          'role': 'tool',
          'tool_call_id': final String id,
          'content': final String content,
        }:
          if (toolsByCall[id] case final name?) _addResult(name, content);
      }
    }
  }

  void _addResult(String name, String content) {
    final result = jsonDecode(content);
    if (result is! Map<String, Object?> ||
        result['elided'] == true ||
        result.containsKey('error')) {
      return;
    }

    successfulTools.add(name);
    if (name == 'search_knowledge') {
      final rawCards = result['cards'];
      if (rawCards is! List<Object?>) return;

      final cards = <Map<String, Object?>>[];
      for (final card in rawCards.whereType<Map<String, Object?>>()) {
        if (card['body'] case final String body when body.trim().isNotEmpty) {
          cards.add(card);
          if (card case {
            'citeAs': final String key,
            'skill': final String skill,
          }) {
            skillsByKey[key] = skill;
          }
        }
      }
      _citations.addToolResult(jsonEncode({'cards': cards}));
    } else if (result.containsKey('citeAs')) {
      _citations.addToolResult(content);
    }
  }
}
