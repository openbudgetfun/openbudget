import 'dart:convert';
import 'dart:io';

import 'package:http/io_client.dart';

import '../support/open_code_go_key.dart';
import 'go_skill_router.dart';
import 'routing_benchmark.dart';
import 'skill_catalog.dart';

/// Run from openbudget_server. See README.md for the offline and live commands.
Future<void> main(List<String> args) async {
  if (args.length != 1 ||
      (args.single != '--live' && args.single != '--check')) {
    stderr.writeln(
      'Usage: dart run test/skill_routing/run.dart --check|--live',
    );
    exitCode = 64;
    return;
  }

  try {
    final inputs = loadRoutingInputs();
    final catalog = SkillCatalog(Directory('..'));
    if (args.single == '--check') {
      catalog.describe();
      stdout.writeln(
        'Ready: ${inputs.map((input) => input.grading.id).join(', ')}',
      );
      return;
    }

    final key = readOpenCodeGoKey(Platform.environment);
    if (key == null) {
      throw const RoutingSetupException(
        'Inject $openCodeGoKeyVariable or $openCodeKeyVariable with Monosecret.',
      );
    }

    // A local proxy must not receive the credential or the benchmark inputs.
    final client = IOClient(HttpClient()..findProxy = (_) => 'DIRECT');
    try {
      final router = GoSkillRouter(
        client: client,
        apiKey: key,
        catalog: catalog,
      );
      var passes = 0;

      for (final input in inputs) {
        try {
          final observation = await router.route(input.scenario);
          final report = gradeRouting(input.grading, observation);
          if (report['passed'] == true) passes++;

          stdout.writeln(jsonEncode(report));
        } on RoutingProviderException catch (error) {
          stderr.writeln('${input.grading.id}: ${error.message}');
          exitCode = 1;
          return;
        }
      }

      final summary = summarizeRouting(passed: passes, cases: inputs.length);
      stdout.writeln(jsonEncode(summary.report));
      exitCode = summary.exitStatus;
    } finally {
      client.close();
    }
  } on RoutingSetupException catch (error) {
    stderr.writeln(error.message);
    exitCode = 1;
  } on Object {
    // IO and parser exceptions can include private paths or input excerpts.
    stderr.writeln(
      'Skill routing setup or run failed. Check the working directory, '
      'the four integrated golden suites and each catalog SKILL.md.',
    );
    exitCode = 1;
  }
}
