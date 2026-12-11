import 'dart:convert';
import 'dart:io';

import 'package:openbudget_server/src/agent/chat_completions_client.dart';

import '../money_guide/eval/strict_yaml.dart';

/// The complete discovery catalog. A null jurisdiction denotes a shared skill.
const Map<String, String?> skillJurisdictions = {
  'double-entry-ledger': null,
  'germany-tax': 'DE',
  'nigeria-tax': 'NG',
  'tax-planning-guardrails': null,
  'uae-company-tax': 'AE',
  'uk-company-tax': 'GB',
  'uk-personal-tax': 'GB',
  'uk-vat-payroll': 'GB',
  'us-federal-tax': 'US',
};

const loadSkillTool = 'load_skill';

/// Records only tool names and arguments recognized by the catalog.
enum SkillCallStatus {
  loaded,
  alreadyLoaded,
  unknownTool,
  invalidArguments,
  unknownSkill,
  unavailable,
  notServed,
}

typedef SkillCall = ({
  String? tool,
  String? skill,
  SkillCallStatus status,
});

typedef SkillToolResult = ({SkillCall call, String content});

/// Serves a fixed set of repository skills without exposing file paths.
final class SkillCatalog {
  SkillCatalog(Directory repository)
    : _root = repository.resolveSymbolicLinksSync();

  final String _root;
  static const excerptLimit = 768;
  static final _frontMatter = RegExp(
    r'^---\r?\n([\s\S]*?)\r?\n---(?:\r?\n|$)',
  );

  /// All cases receive the same frontmatter names and descriptions.
  String describe() => [
    for (final skill in skillJurisdictions.keys)
      '- $skill: ${_read(skill).description}',
  ].join('\n');

  /// The tool argument is a catalog slug, never a path.
  Map<String, Object?> get tool => {
    'type': 'function',
    'function': {
      'name': loadSkillTool,
      'description': 'Open the named skill from the discovery catalog.',
      'parameters': {
        'type': 'object',
        'properties': {
          'name': {'type': 'string', 'enum': skillJurisdictions.keys.toList()},
        },
        'required': ['name'],
        'additionalProperties': false,
      },
    },
  };

  /// Reads content only after an exact tool and argument match.
  SkillToolResult load(
    ChatCompletionToolCall request,
    Set<String> loadedSkills, {
    bool serve = true,
  }) {
    if (request.name != loadSkillTool) {
      return _result(SkillCallStatus.unknownTool);
    }

    final Object? arguments;
    try {
      arguments = jsonDecode(request.argumentsJson);
    } on FormatException {
      return _result(SkillCallStatus.invalidArguments, tool: loadSkillTool);
    }

    final name = switch (arguments) {
      {'name': final String name} && final args when args.length == 1 => name,
      _ => null,
    };
    if (name == null) {
      return _result(SkillCallStatus.invalidArguments, tool: loadSkillTool);
    }

    if (!skillJurisdictions.containsKey(name)) {
      return _result(SkillCallStatus.unknownSkill, tool: loadSkillTool);
    }

    if (!serve) {
      return _result(
        SkillCallStatus.notServed,
        tool: loadSkillTool,
        skill: name,
      );
    }

    if (loadedSkills.contains(name)) {
      return _result(
        SkillCallStatus.alreadyLoaded,
        tool: loadSkillTool,
        skill: name,
      );
    }

    final String excerpt;
    try {
      excerpt = _read(name).excerpt;
    } on FileSystemException {
      return _result(
        SkillCallStatus.unavailable,
        tool: loadSkillTool,
        skill: name,
      );
    } on EvalFormatException {
      return _result(
        SkillCallStatus.unavailable,
        tool: loadSkillTool,
        skill: name,
      );
    }

    loadedSkills.add(name);
    return (
      call: (tool: loadSkillTool, skill: name, status: SkillCallStatus.loaded),
      content: jsonEncode({'name': name, 'excerpt': excerpt}),
    );
  }

  /// Reads an allowlisted file without following any symlink out of its slot.
  ({String description, String excerpt}) _read(String name) {
    final path = '$_root/.claude/skills/$name/SKILL.md';
    final file = File(path);

    // Compare canonical paths so a symlink in any segment is rejected.
    if (file.resolveSymbolicLinksSync() != path) {
      throw EvalFormatException(name, 'the skill path must not be a symlink');
    }

    final source = file.readAsStringSync();
    final frontMatter = _frontMatter.firstMatch(source);
    if (frontMatter == null) {
      throw EvalFormatException(name, 'missing skill frontmatter');
    }

    final metadata = parseYamlMap(frontMatter[1]!, name: name);
    if (metadata['name'] != name) {
      throw EvalFormatException(name, 'frontmatter name differs from catalog');
    }

    final description = asString(metadata['description'], '$name.description');
    final body = source.substring(frontMatter.end).trim();
    if (body.isEmpty) {
      throw EvalFormatException(name, 'empty skill body');
    }

    // The intro establishes that the file was opened. References and the rest
    // of the guidance are unnecessary for measuring routing.
    final sections = body.split(RegExp(r'\r?\n## '));
    final excerpt = String.fromCharCodes(
      sections.first.trim().runes.take(excerptLimit),
    );

    return (description: description, excerpt: excerpt);
  }

  /// Returns a fixed response for rejected, unavailable or repeated requests.
  SkillToolResult _result(
    SkillCallStatus status, {
    String? tool,
    String? skill,
  }) => (
    call: (tool: tool, skill: skill, status: status),
    content: jsonEncode({'status': status.name}),
  );
}
