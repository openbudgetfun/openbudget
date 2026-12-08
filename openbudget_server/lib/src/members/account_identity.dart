import 'package:serverpod/serverpod.dart';
import 'package:serverpod_auth_idp_server/core.dart' show UserProfile;
import 'package:serverpod_auth_idp_server/providers/apple.dart'
    show AppleAccount;
import 'package:serverpod_auth_idp_server/providers/email.dart'
    show EmailAccount;
import 'package:serverpod_auth_idp_server/providers/google.dart'
    show GoogleAccount;

/// Reads what the sign-in providers know about a user: the emails they
/// signed in with and a name to show to the people they share a budget with.
abstract final class AccountIdentity {
  /// Lower-case emails the user has signed in with, from every provider.
  ///
  /// Apple's private relay addresses are included: they are the address
  /// Apple gave this app for the user.
  static Future<Set<String>> emailsOf(
    Session session,
    UuidValue userId,
  ) async {
    final emails = <String>{};
    final profile = await UserProfile.db.findFirstRow(
      session,
      where: (t) => t.authUserId.equals(userId),
    );
    final profileEmail = profile?.email;
    if (profileEmail != null) emails.add(profileEmail.toLowerCase());
    for (final row in await EmailAccount.db.find(
      session,
      where: (t) => t.authUserId.equals(userId),
    )) {
      emails.add(row.email.toLowerCase());
    }
    for (final row in await GoogleAccount.db.find(
      session,
      where: (t) => t.authUserId.equals(userId),
    )) {
      emails.add(row.email.toLowerCase());
    }
    for (final row in await AppleAccount.db.find(
      session,
      where: (t) => t.authUserId.equals(userId),
    )) {
      final email = row.email;
      if (email != null) emails.add(email.toLowerCase());
    }
    return emails;
  }

  /// A name or email to show for each of [userIds]. Users with neither are
  /// left out.
  static Future<Map<UuidValue, String>> labelsOf(
    Session session,
    Set<UuidValue> userIds,
  ) async {
    if (userIds.isEmpty) return const {};
    final labels = <UuidValue, String>{};
    for (final profile in await UserProfile.db.find(
      session,
      where: (t) => t.authUserId.inSet(userIds),
    )) {
      final label = _firstNonBlank([
        profile.fullName,
        profile.userName,
        profile.email,
      ]);
      if (label != null) labels[profile.authUserId] = label;
    }
    final missing = userIds.difference(labels.keys.toSet());
    if (missing.isEmpty) return labels;
    for (final row in await EmailAccount.db.find(
      session,
      where: (t) => t.authUserId.inSet(missing),
    )) {
      labels.putIfAbsent(row.authUserId, () => row.email);
    }
    final stillMissing = userIds.difference(labels.keys.toSet());
    if (stillMissing.isEmpty) return labels;
    for (final row in await GoogleAccount.db.find(
      session,
      where: (t) => t.authUserId.inSet(stillMissing),
    )) {
      labels.putIfAbsent(row.authUserId, () => row.email);
    }
    return labels;
  }

  static String? _firstNonBlank(List<String?> values) {
    for (final value in values) {
      final trimmed = value?.trim();
      if (trimmed != null && trimmed.isNotEmpty) return trimmed;
    }
    return null;
  }
}
