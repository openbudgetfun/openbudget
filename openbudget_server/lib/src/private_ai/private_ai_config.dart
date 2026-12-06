import 'package:serverpod/serverpod.dart';

/// Ceiling rates for one enclave model, in micro-dollars per million tokens.
///
/// These are not the provider's prices. The enclave reports the real cost
/// of each call; these ceilings only size the allowance hold before a
/// call, and price a call whose cost the enclave did not report. They sit
/// above the rates published at https://tinfoil.sh/pricing on 2026-12-06,
/// so a hold never runs short. Recheck them when the provider's prices
/// change.
final class PrivateModelRate {
  const PrivateModelRate({
    required this.inputMicroUsdPerMillion,
    required this.outputMicroUsdPerMillion,
  });

  final int inputMicroUsdPerMillion;
  final int outputMicroUsdPerMillion;
}

/// What the privacy relay forwards, and to where.
///
/// The relay sends sealed request bodies to a Tinfoil enclave. It holds the
/// provider key, so a person's device never does, but it has no key that
/// opens a body: the device encrypts each request to a key it has already
/// checked belongs to an attested enclave.
abstract final class PrivateAiConfig {
  /// The password holding the enclave provider's API key.
  static const String apiKeyPassword = 'tinfoilApiKey';

  /// Where the relay is mounted on the web server.
  static const String relayPath = '/private-ai';

  /// The attestation bundle the device verifies before sending anything.
  static final Uri attestationUrl = Uri.parse(
    'https://atc.tinfoil.sh/attestation',
  );

  /// Enclave URLs must be on this host or one of its subdomains.
  static const String enclaveHost = 'tinfoil.sh';

  /// The chat model the app asks for unless the person picks another. The
  /// same DeepSeek model the reader uses, served inside an enclave.
  static const String defaultModel = 'deepseek-v4-1-flash';

  /// The speech-to-text model for spoken notes.
  static const String transcriptionModel = 'whisper-large-v3-turbo';

  /// The most output tokens one chat request may produce.
  static const int maxOutputTokens = 8192;

  /// The largest sealed chat request the relay reads.
  static const int maxChatRequestBytes = 512 * 1024;

  /// The largest sealed audio upload the relay reads: a few minutes of
  /// compressed speech.
  static const int maxAudioRequestBytes = 8 * 1024 * 1024;

  /// The largest enclave reply the relay passes back.
  static const int maxResponseBytes = 4 * 1024 * 1024;

  /// How long the relay waits for the enclave.
  static const Duration upstreamTimeout = Duration(seconds: 120);

  /// The hold for one audio transcription: $0.05.
  static const int audioHoldMicroUsd = 50000;

  /// Chat models the relay forwards, with ceiling rates.
  static const Map<String, PrivateModelRate> chatModels = {
    'deepseek-v4-1-flash': PrivateModelRate(
      inputMicroUsdPerMillion: 1000000,
      outputMicroUsdPerMillion: 4000000,
    ),
    'gpt-oss-120b': PrivateModelRate(
      inputMicroUsdPerMillion: 1000000,
      outputMicroUsdPerMillion: 4000000,
    ),
    'glm-5-3': PrivateModelRate(
      inputMicroUsdPerMillion: 3000000,
      outputMicroUsdPerMillion: 12000000,
    ),
    'kimi-k3-1-pro': PrivateModelRate(
      inputMicroUsdPerMillion: 3000000,
      outputMicroUsdPerMillion: 12000000,
    ),
  };

  /// Speech-to-text models the relay forwards.
  static const Set<String> audioModels = {
    'whisper-large-v3-turbo',
    'voxtral-small-24b',
  };

  /// The provider key, or null when privacy mode is not configured.
  static String? apiKey(Session session) {
    final value = session.passwords[apiKeyPassword]?.trim();
    return value == null || value.isEmpty ? null : value;
  }

  /// Whether [url] names an enclave the relay may forward to: HTTPS on the
  /// provider's host or a subdomain, the default port, no credentials, and
  /// no path, query or fragment of its own.
  static bool isEnclaveUrl(Uri url) {
    final host = url.host.toLowerCase();
    return url.scheme == 'https' &&
        url.userInfo.isEmpty &&
        (!url.hasPort || url.port == 443) &&
        (host == enclaveHost || host.endsWith('.$enclaveHost')) &&
        (url.path.isEmpty || url.path == '/') &&
        !url.hasQuery &&
        !url.hasFragment;
  }
}
