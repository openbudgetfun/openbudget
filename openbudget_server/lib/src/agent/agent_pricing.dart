/// Prices for the built-in OpenCode Zen provider, in micro-dollars per
/// million tokens.
abstract final class AgentPricing {
  /// The model priced by this rate card.
  static const String zenModel = 'deepseek-v4.1-flash';

  /// Uncached input tokens.
  static const int inputMicroUsdPerMillionTokens = 300000;

  /// Cached input tokens, which the provider bills far cheaper.
  static const int cachedInputMicroUsdPerMillionTokens = 6000;

  /// Completion tokens.
  static const int outputMicroUsdPerMillionTokens = 1200000;

  /// Sanity bounds on provider reports, with room beyond dispatch estimates.
  static const int maxReportedPromptTokens = 2000000;
  static const int maxReportedCompletionTokens = 131072;

  static const int _tokensPerMillion = 1000000;

  /// Returns the cost of one call in micro-dollars, rounded up.
  ///
  /// A micro-dollar is a millionth of a US dollar, so multiplying the token
  /// counts by the per-million prices gives the numerator directly. Integer
  /// math keeps the charge exact at these small amounts.
  static int costMicroUsd({
    required int promptTokens,
    required int cachedTokens,
    required int completionTokens,
  }) {
    final prompt = promptTokens < 0 ? 0 : promptTokens;
    final completion = completionTokens < 0 ? 0 : completionTokens;
    final cached = cachedTokens < 0
        ? 0
        : (cachedTokens > prompt ? prompt : cachedTokens);
    final uncached = prompt - cached;

    final numerator =
        BigInt.from(uncached) * BigInt.from(inputMicroUsdPerMillionTokens) +
        BigInt.from(cached) * BigInt.from(cachedInputMicroUsdPerMillionTokens) +
        BigInt.from(completion) * BigInt.from(outputMicroUsdPerMillionTokens);
    final cost =
        (numerator + BigInt.from(_tokensPerMillion - 1)) ~/
        BigInt.from(_tokensPerMillion);
    if (!cost.isValidInt) {
      throw RangeError('Usage cost exceeds the database integer range.');
    }
    return cost.toInt();
  }

  /// The transcription model that writes spoken notes down, billed by the
  /// length of the recording rather than by tokens.
  static const String speechModel = 'gpt-transcribe';

  /// OpenAI's published price for `gpt-transcribe`: $0.0045 a minute.
  static const int speechMicroUsdPerMinute = 4500;

  /// The longest recording settlement accepts. The app stops at a minute;
  /// this leaves room for a low-bitrate upload within the size limit.
  static const int maxReportedSpeechSeconds = 600;

  /// Returns the cost of transcribing [seconds] of audio in micro-dollars,
  /// rounded up.
  static int speechCostMicroUsd(int seconds) {
    final length = seconds < 0 ? 0 : seconds;
    return (length * speechMicroUsdPerMinute + 59) ~/ 60;
  }
}
