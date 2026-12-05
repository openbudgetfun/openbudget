import 'dart:convert';

import 'package:crypto/crypto.dart';
import 'package:serverpod/serverpod.dart';

/// Where the OAuth authorization server and the MCP resource live.
///
/// The MCP server and its authorization server share one origin, the
/// Serverpod web server, so the issuer is that origin and the resource is
/// `<origin>/mcp`. Deployments behind another host set the `mcpPublicUrl`
/// password to the exact MCP URL people paste into their AI app.
class AgentOAuthConfig {
  const AgentOAuthConfig({
    required this.resource,
    required this.consentUrl,
    required this.signingKey,
    this.appSchemes = const {},
  });

  /// Password naming the public MCP URL, such as `https://app.openbudget.app/mcp`.
  static const String publicUrlPassword = 'mcpPublicUrl';

  /// Password naming the connect screen in the OpenBudget app.
  static const String consentUrlPassword = 'agentOAuthConsentUrl';

  /// Optional password with the HMAC key for access tokens. Without it the
  /// key is derived from `serviceSecret`.
  static const String signingKeyPassword = 'agentOAuthSigningKey';

  /// Optional password: comma-separated redirect schemes allowed beside
  /// the built-in desktop apps, such as `zed,jetbrains`.
  static const String appSchemesPassword = 'agentOAuthAppSchemes';

  /// The canonical MCP server URL (RFC 8707), without a trailing slash.
  final Uri resource;

  /// The app screen where a person approves or denies a connection.
  final Uri consentUrl;

  /// HMAC-SHA256 key that signs access tokens.
  final List<int> signingKey;

  /// Extra redirect URI schemes this deployment allows, lower-cased.
  final Set<String> appSchemes;

  /// The issuer: the resource's origin.
  String get issuer => resource.origin;

  String get authorizationEndpoint => '$issuer/oauth/authorize';
  String get tokenEndpoint => '$issuer/oauth/token';
  String get registrationEndpoint => '$issuer/oauth/register';
  String get revocationEndpoint => '$issuer/oauth/revoke';

  /// The protected resource metadata URL for this resource (RFC 9728).
  String get resourceMetadataUrl {
    final path = resource.path;
    return path.isEmpty || path == '/'
        ? '$issuer/.well-known/oauth-protected-resource'
        : '$issuer/.well-known/oauth-protected-resource$path';
  }

  /// Reads the configuration for [session]'s server.
  ///
  /// Returns null when no signing key can be found, which turns OAuth off.
  static AgentOAuthConfig? of(Session session) {
    final passwords = session.passwords;
    final key = _signingKey(passwords);
    if (key == null) return null;

    final resource = _resource(session);
    final consent = passwords[consentUrlPassword]?.trim();
    return AgentOAuthConfig(
      resource: resource,
      consentUrl: consent == null || consent.isEmpty
          ? Uri.parse('${resource.origin}/connect')
          : Uri.parse(consent),
      signingKey: key,
      appSchemes: {
        for (final scheme in (passwords[appSchemesPassword] ?? '').split(','))
          if (_isCustomScheme(scheme.trim().toLowerCase()))
            scheme.trim().toLowerCase(),
      },
    );
  }

  static Uri _resource(Session session) {
    final configured = session.passwords[publicUrlPassword]?.trim();
    if (configured != null && configured.isNotEmpty) {
      return Uri.parse(canonicalResource(configured));
    }
    final web = session.serverpod.config.webServer;
    final scheme = web?.publicScheme ?? 'http';
    final host = web?.publicHost ?? 'localhost';
    final port = web?.publicPort;
    final defaultPort = scheme == 'https' ? 443 : 80;
    final origin = port == null || port == defaultPort || port == 0
        ? '$scheme://$host'
        : '$scheme://$host:$port';
    return Uri.parse('$origin/mcp');
  }

  /// A URI scheme (RFC 3986) that is not a web, file or script scheme.
  static bool _isCustomScheme(String scheme) =>
      RegExp(r'^[a-z][a-z0-9+.-]*$').hasMatch(scheme) &&
      !const {
        'http',
        'https',
        'javascript',
        'data',
        'file',
        'vbscript',
        'about',
        'blob',
        'ftp',
        'ws',
        'wss',
        'intent',
      }.contains(scheme);

  static List<int>? _signingKey(Map<String, String> passwords) {
    final explicit = passwords[signingKeyPassword]?.trim();
    if (explicit != null && explicit.length >= 32) return utf8.encode(explicit);
    final secret = passwords['serviceSecret']?.trim();
    if (secret == null || secret.isEmpty) return null;
    return Hmac(
      sha256,
      utf8.encode(secret),
    ).convert(utf8.encode('openbudget-agent-oauth-v1')).bytes;
  }

  /// Lower-cases the scheme and host and drops a trailing slash and any
  /// fragment, so two spellings of one URL compare equal.
  static String canonicalResource(String value) {
    final uri = Uri.tryParse(value.trim());
    if (uri == null || !uri.hasScheme || uri.host.isEmpty) return value.trim();
    var path = uri.path;
    while (path.length > 1 && path.endsWith('/')) {
      path = path.substring(0, path.length - 1);
    }
    if (path == '/') path = '';
    return Uri(
      scheme: uri.scheme.toLowerCase(),
      host: uri.host.toLowerCase(),
      port: uri.hasPort ? uri.port : null,
      path: path,
      query: uri.hasQuery ? uri.query : null,
    ).toString();
  }
}
