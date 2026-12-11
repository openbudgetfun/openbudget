import 'package:openbudget_server/src/agent/agent_provider_resolver.dart';

import '../../support/open_code_go_key.dart';

/// Fixed live destinations so credentials cannot follow an endpoint override.
enum LiveEvalProvider {
  zen(AgentProviderResolver.zenEndpoint),
  go('https://opencode.ai/inference/go/openai/v1/chat/completions');

  const LiveEvalProvider(this.endpoint);

  static const String model = AgentProviderResolver.zenModel;
  static const providerVariable = 'MONEY_GUIDE_EVAL_PROVIDER';
  static const filesVariable = 'MONEY_GUIDE_EVAL_FILES';
  static const _zenKeyVariable = 'OPENCODE_ZEN_API_KEY';

  final String endpoint;

  static LiveEvalProvider select(Map<String, String> environment) =>
      switch (environment[providerVariable]) {
        null || 'zen' => LiveEvalProvider.zen,
        'go' => LiveEvalProvider.go,
        _ => throw StateError('$providerVariable must be zen or go.'),
      };

  String readKey(Map<String, String> environment) {
    if (this == go) {
      return readOpenCodeGoKey(environment) ??
          (throw StateError(
            'Set $openCodeGoKeyVariable or $openCodeKeyVariable '
            'for the OpenCode Go eval.',
          ));
    }

    final key = environment[_zenKeyVariable]?.trim();
    if (key == null || key.isEmpty) {
      throw StateError('Set $_zenKeyVariable for the OpenCode Zen eval.');
    }
    return key;
  }
}
