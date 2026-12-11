const openCodeGoKeyVariable = 'OPENCODE_GO_API_KEY';
const openCodeKeyVariable = 'OPENCODE_API_KEY';

/// Reads the credential for a test harness that has selected the Go endpoint.
String? readOpenCodeGoKey(Map<String, String> environment) {
  final key =
      (environment[openCodeGoKeyVariable] ?? environment[openCodeKeyVariable])
          ?.trim();
  return key == null || key.isEmpty ? null : key;
}
