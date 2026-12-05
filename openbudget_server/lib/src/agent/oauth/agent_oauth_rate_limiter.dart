/// Per-address request limits for the OAuth routes, which answer anyone.
///
/// Registration, sign-in and token calls need no credential, so without a
/// limit one source could fill the client table or hammer the database. Each
/// route has its own fixed one-minute window per client address. The limits
/// are generous because AI apps call `/oauth/register` and `/oauth/token`
/// from their own servers, so one address can stand for many people.
///
/// The windows live in memory, so each server instance counts on its own and
/// a restart forgets them. A per-address rule at the load balancer is the
/// wider defence; see `docs/agent-mcp.md`.
class AgentOAuthRateLimiter {
  AgentOAuthRateLimiter({
    Map<String, int>? limits,
    this.window = const Duration(minutes: 1),
    DateTime Function()? clock,
  }) : limits = limits ?? defaultLimits,
       _clock = clock ?? DateTime.now;

  /// Password naming how many proxies sit in front of the web server and
  /// append to `X-Forwarded-For`. Google Cloud's HTTPS load balancer appends
  /// two entries, so it is `2` there. Unset or `0` trusts no header and uses
  /// the connection's address.
  static const String trustedProxyHopsPassword = 'oauthTrustedProxyHops';

  /// Requests per address per window, by route.
  static const Map<String, int> defaultLimits = {
    'register': 60,
    'authorize': 30,
    'token': 600,
    'revoke': 120,
  };

  /// Past this many tracked keys, closed windows are dropped.
  static const int _maxTracked = 50000;

  final Map<String, int> limits;
  final Duration window;
  final DateTime Function() _clock;
  final Map<String, ({DateTime openedAt, int count})> _windows = {};

  /// Returns true when [address] may call [route] now. Routes without a
  /// limit are always allowed.
  bool allow(String route, String address) {
    final limit = limits[route];
    if (limit == null) return true;
    final now = _clock();
    if (_windows.length >= _maxTracked) {
      _windows.removeWhere(
        (_, entry) => now.difference(entry.openedAt) >= window,
      );
    }
    final key = '$route|$address';
    final current = _windows[key];
    if (current == null || now.difference(current.openedAt) >= window) {
      _windows[key] = (openedAt: now, count: 1);
      return true;
    }
    if (current.count >= limit) return false;
    _windows[key] = (openedAt: current.openedAt, count: current.count + 1);
    return true;
  }

  /// The client's address: [remote] itself, or with [trustedHops] proxies
  /// in front, the entry those proxies vouch for in [forwardedFor].
  ///
  /// The chain is the `X-Forwarded-For` entries followed by [remote]. Each
  /// trusted proxy appended the address it was called from, so the client
  /// is [trustedHops] entries left of the end. Entries further left were
  /// written by the client and are never trusted.
  static String clientAddress({
    required String remote,
    String? forwardedFor,
    int trustedHops = 0,
  }) {
    if (trustedHops <= 0 || forwardedFor == null) return remote;
    final chain = [
      ...forwardedFor
          .split(',')
          .map((entry) => entry.trim())
          .where((entry) => entry.isNotEmpty),
      remote,
    ];
    final index = chain.length - 1 - trustedHops;
    return chain[index < 0 ? 0 : index];
  }
}
