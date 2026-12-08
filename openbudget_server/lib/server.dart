import 'dart:io';

import 'package:openbudget_server/src/accounts/balance_verify_future_call.dart';
import 'package:openbudget_server/src/agent/agent_usage_prune_future_call.dart';
import 'package:openbudget_server/src/agent/mcp/agent_mcp_gateway_route.dart';
import 'package:openbudget_server/src/agent/oauth/agent_oauth_routes.dart';
import 'package:openbudget_server/src/auth/apple_oauth_callback_route.dart';
import 'package:openbudget_server/src/auth/email_sender.dart';
import 'package:openbudget_server/src/auth/idp_settings.dart';
import 'package:openbudget_server/src/fx_rates/fx_service.dart';
import 'package:openbudget_server/src/generated/serverpod.dart';
import 'package:openbudget_server/src/institutions/institution_service.dart';
import 'package:openbudget_server/src/invoices/invoice_reminder_future_call.dart';
import 'package:openbudget_server/src/invoices/invoice_routes.dart';
import 'package:openbudget_server/src/logging/server_logging.dart';
import 'package:openbudget_server/src/notices/notice_reminder_future_call.dart';
import 'package:openbudget_server/src/private_ai/private_ai_route.dart';
import 'package:openbudget_server/src/recurring_transactions/recurring_post_future_call.dart';
import 'package:openbudget_server/src/tax/export/tax_export_route.dart';
import 'package:openbudget_server/src/wallets/wallet_refresh_future_call.dart';
import 'package:openbudget_server/src/web/compression_middleware.dart';
import 'package:openbudget_server/src/web/routes/app_config_route.dart';
import 'package:openbudget_server/src/web/routes/billing_webhook_routes.dart';
import 'package:openbudget_server/src/web/routes/reader_usage_route.dart';
import 'package:openbudget_server/src/web/routes/root.dart';
import 'package:serverpod_auth_idp_server/core.dart';
import 'package:serverpod_auth_idp_server/providers/apple.dart';
import 'package:serverpod_auth_idp_server/providers/email.dart';
import 'package:serverpod_auth_idp_server/providers/google.dart';

const List<String> _smtpPasswordKeys = [
  'smtpHost',
  'smtpPort',
  'smtpUsername',
  'smtpPassword',
  'smtpFromAddress',
];

/// The starting point of the Serverpod server.
Future<void> run(List<String> args) async {
  // Initialize logging before anything else.
  initServerLogging();

  final pod = Serverpod(args);
  final emailSender = createEmailSender(
    runMode: pod.runMode,
    smtpHost: _readPassword(pod, 'smtpHost'),
    smtpPort: _readIntPassword(pod, 'smtpPort'),
    smtpUsername: _readPassword(pod, 'smtpUsername'),
    smtpPassword: _readPassword(pod, 'smtpPassword'),
    smtpFromAddress: _readPassword(pod, 'smtpFromAddress'),
    smtpFromName: _readPassword(pod, 'smtpFromName'),
    smtpUseSsl: _readBoolPassword(pod, 'smtpUseSsl'),
    smtpIgnoreBadCertificate:
        _readBoolPassword(pod, 'smtpIgnoreBadCertificate') ?? false,
  );
  EmailSender.current = emailSender;
  final emailIdpEnabled = emailSender != null;
  final idpSettings = SocialIdpSettings.fromPasswords(pod.getPassword);
  final googleIdpEnabled = idpSettings.googleEnabled;
  final appleIdpEnabled = idpSettings.appleEnabled;
  if (!emailIdpEnabled) {
    stderr.writeln(
      'Email IDP disabled for run mode "${pod.runMode}". Missing required SMTP passwords: ${_smtpPasswordKeys.join(', ')}.',
    );
  }

  // Initialize Serverpod and connect it with your generated code.
  pod.initializeAuthServices(
    tokenManagerBuilders: [
      // Use JWT for authentication keys towards the server.
      JwtConfigFromPasswords(),
    ],
    identityProviderBuilders: [
      // Configure the email identity provider for email/password
      // authentication.
      if (emailIdpEnabled)
        EmailIdpConfigFromPasswords(
          sendRegistrationVerificationCode:
              (
                session, {
                required email,
                required accountRequestId,
                required verificationCode,
                required transaction,
              }) => emailSender.sendVerificationCode(
                session,
                email: email,
                code: verificationCode,
              ),
          sendPasswordResetVerificationCode:
              (
                session, {
                required email,
                required passwordResetRequestId,
                required verificationCode,
                required transaction,
              }) => emailSender.sendPasswordResetCode(
                session,
                email: email,
                code: verificationCode,
              ),
        ),
      if (googleIdpEnabled) GoogleIdpConfigFromPasswords(),
      if (appleIdpEnabled) AppleIdpConfigFromPasswords(),
    ],
  );

  // Gzip endpoint results and served files. JSON shrinks to about a tenth.
  pod.server.addMiddleware(CompressionMiddleware().call);
  pod.webServer.addMiddleware(CompressionMiddleware().call, '/');

  // Setup a default page at the web root.
  // These are used by the default page.
  pod.webServer.addRoute(RootRoute());
  pod.webServer.addRoute(RootRoute(), '/index.html');

  // Serve all files in the web/static relative directory under /.
  // These are used by the default web page.
  final root = Directory(Uri(path: 'web/static').toFilePath());
  pod.webServer.addRoute(StaticRoute.directory(root));

  // Setup the app config route.
  pod.webServer.addRoute(
    AppConfigRoute(apiConfig: pod.config.apiServer),
    '/app/assets/assets/config.json',
  );

  // Payment provider webhooks.
  pod.webServer.addRoute(StripeWebhookRoute(), '/webhooks/stripe');
  pod.webServer.addRoute(RevenueCatWebhookRoute(), '/webhooks/revenuecat');

  // The data side of the MCP server for outside AI apps, which the Kit
  // server serves at /mcp, and the OAuth authorization server that signs
  // those apps in.
  pod.webServer.addRoute(
    AgentMcpGatewayRoute(),
    AgentMcpGatewayRoute.mountPath,
  );
  AgentOAuthRoute.addAll(pod.webServer);

  // Privacy mode: forwards sealed model requests from the person's device to
  // an attested enclave, adding the provider key and metering the allowance.
  PrivateAiRoute.addAll(pod.webServer);

  // Tax summary export downloads, authorised by a signed short-lived token.
  pod.webServer.addRoute(TaxExportRoute(), '/tax/export/:token');

  // Customers' private links to issued invoices, and logos for emails.
  pod.webServer.addRoute(InvoiceLogoRoute(), '/invoices/logo/:token');
  pod.webServer.addRoute(InvoicePdfRoute(), '/invoices/:token');

  if (appleIdpEnabled) {
    pod.webServer.addRoute(
      AppleOauthCallbackRoute(
        androidPackageIdentifier: _readPassword(
          pod,
          'appleAndroidPackageIdentifier',
        ),
      ),
      '/auth/apple/callback',
    );
    pod.webServer.addRoute(
      AuthServices.instance.appleIdp.revokedNotificationRoute(),
      '/hooks/apple-notification',
    );
  }

  // Checks if the flutter web app has been built and serves it if it has.
  final appDir = Directory(Uri(path: 'web/app').toFilePath());
  if (appDir.existsSync()) {
    pod.webServer.addRoute(
      FlutterRoute(Directory(Uri(path: 'web/app').toFilePath())),
      '/app',
    );
  } else {
    pod.webServer.addRoute(
      StaticRoute.file(
        File(Uri(path: 'web/pages/build_flutter_app.html').toFilePath()),
      ),
      '/app/**',
    );
  }

  FxService.configure(
    apiKey: _readPassword(pod, 'currencyApiKey'),
    baseUrl: _readPassword(pod, 'currencyApiBaseUrl'),
  );

  // Start the server.
  await pod.start();
  final readerPortSetting =
      Platform.environment['OPENBUDGET_READER_USAGE_PORT'];
  if (readerPortSetting != null) {
    final port = int.tryParse(readerPortSetting);
    if (port == null || port < 1 || port > 65535) {
      throw ArgumentError('OPENBUDGET_READER_USAGE_PORT must be a valid port.');
    }
    final listener = await ReaderUsageRoute.start(
      pod: pod,
      port: port,
      serviceKey: pod.getPassword(ReaderUsageRoute.passwordKey),
    );
    if (listener != null) {
      pod.experimental.shutdownTasks.addTask(
        'reader-usage-listener',
        listener.close,
      );
    }
  }

  // Ensure institution catalog seed data exists for account linking/search.
  await _seedInstitutions(pod);

  await pod.futureCalls.cancel(AgentUsagePruneFutureCall.identifier);
  await pod.futureCalls
      .callRecurring(identifier: AgentUsagePruneFutureCall.identifier)
      .every(AgentUsagePruneFutureCall.interval)
      .agentUsagePrune
      .prune();

  // Refresh today's daily FX rows every hour.
  const fxRefreshIdentifier = 'fx-refresh-hourly';
  await pod.futureCalls.cancel(fxRefreshIdentifier);
  await pod.futureCalls
      .callRecurring(identifier: fxRefreshIdentifier)
      .every(const Duration(hours: 1))
      .fxRefresh
      .refresh();

  // Repair cached balance drift at the next 03:00 UTC boundary.
  await pod.futureCalls.cancel('balance-verify-nightly');
  await pod.futureCalls
      .callAtTime(
        BalanceVerifyFutureCall.nextRun(DateTime.now()),
        identifier: 'balance-verify-nightly',
      )
      .balanceVerify
      .verify();

  // Charge due Solana subscriptions once an hour.
  const collectorIdentifier = 'solana-billing-collector';
  await pod.futureCalls.cancel(collectorIdentifier);
  await pod.futureCalls
      .callRecurring(identifier: collectorIdentifier)
      .every(const Duration(hours: 1))
      .solanaBillingCollector
      .collect();

  // Post due recurring transactions across every entity once an hour. The
  // stable identifier removes a stale schedule before replacing it, and the
  // generated dispatch name survives restarts with the future-call table.
  await pod.futureCalls.cancel(RecurringPostFutureCall.identifier);
  await pod.futureCalls
      .callRecurring(identifier: RecurringPostFutureCall.identifier)
      .every(RecurringPostFutureCall.interval)
      .recurringPost
      .postDue();

  // Email customers their due invoice reminders once an hour.
  await pod.futureCalls.cancel(InvoiceReminderFutureCall.identifier);
  await pod.futureCalls
      .callRecurring(identifier: InvoiceReminderFutureCall.identifier)
      .every(InvoiceReminderFutureCall.interval)
      .invoiceReminder
      .remind();

  // Email the deadline reminders people turned on for tracked notices.
  NoticeReminderFutureCall.sender = emailSender;
  await pod.futureCalls.cancel(NoticeReminderFutureCall.identifier);
  await pod.futureCalls
      .callRecurring(identifier: NoticeReminderFutureCall.identifier)
      .every(NoticeReminderFutureCall.interval)
      .noticeReminder
      .send();

  // Refresh wallets hourly: due reads by plan, then revalue the rest.
  const walletRefreshIdentifier = 'wallet-refresh-hourly';
  await pod.futureCalls.cancel(walletRefreshIdentifier);
  await pod.futureCalls
      .callRecurring(identifier: walletRefreshIdentifier)
      .every(WalletRefreshFutureCall.interval)
      .walletRefresh
      .refresh();
}

String? _readPassword(Serverpod pod, String key) {
  final value = pod.getPassword(key)?.trim();
  if (value == null || value.isEmpty) return null;
  return value;
}

int? _readIntPassword(Serverpod pod, String key) {
  final value = _readPassword(pod, key);
  if (value == null) return null;
  return int.tryParse(value);
}

bool? _readBoolPassword(Serverpod pod, String key) {
  final value = _readPassword(pod, key)?.toLowerCase();
  if (value == null) return null;

  switch (value) {
    case '1':
    case 'true':
    case 'yes':
    case 'on':
      return true;
    case '0':
    case 'false':
    case 'no':
    case 'off':
      return false;
    default:
      return null;
  }
}

Future<void> _seedInstitutions(Serverpod pod) async {
  final session = await pod.createSession(enableLogging: false);
  try {
    await InstitutionService.ensureCatalogSeeded(session);
  } on Exception catch (error, stackTrace) {
    stderr.writeln('Institution seed failed: $error\n$stackTrace');
  } finally {
    await session.close();
  }
}

EmailSender? createEmailSender({
  required String runMode,
  required String? smtpHost,
  required int? smtpPort,
  required String? smtpUsername,
  required String? smtpPassword,
  required String? smtpFromAddress,
  String? smtpFromName,
  bool? smtpUseSsl,
  bool smtpIgnoreBadCertificate = false,
}) {
  if (_isLocalRunMode(runMode)) {
    return ConsoleEmailSender();
  }

  if (smtpHost == null ||
      smtpPort == null ||
      smtpUsername == null ||
      smtpPassword == null ||
      smtpFromAddress == null) {
    return null;
  }

  return SmtpEmailSender(
    host: smtpHost,
    port: smtpPort,
    username: smtpUsername,
    password: smtpPassword,
    fromAddress: smtpFromAddress,
    fromName: smtpFromName,
    useSsl: smtpUseSsl,
    ignoreBadCertificate: smtpIgnoreBadCertificate,
  );
}

bool _isLocalRunMode(String runMode) =>
    runMode == ServerpodRunMode.development || runMode == ServerpodRunMode.test;
