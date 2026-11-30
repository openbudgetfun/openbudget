// This CI helper uses the workspace's resolved dependencies.
// ignore_for_file: depend_on_referenced_packages

import 'dart:io';

import 'package:crypto/crypto.dart';
// Read the release tag and digest from the same package as the native hook.
import 'package:sqlite3/src/hook/asset_hashes.dart';

/// Seeds the Linux x64 cache before Dart and Flutter run sqlite3's build hook.
Future<void> main() async {
  const asset = 'libsqlite3.x64.linux.so';
  final expectedHash = assetNameToSha256Hash[asset]!;
  const url =
      'https://github.com/simolus3/sqlite3.dart/releases/download/$releaseTag/$asset';

  // sqlite3 verifies files in this shared directory again when its hook runs.
  final cache = Directory(
    '.dart_tool/hooks_runner/shared/sqlite3/build/download-${expectedHash.substring(0, 8)}',
  );
  final library = File('${cache.path}/libsqlite3.so');

  if (library.existsSync() && await _sha256(library) == expectedHash) {
    return;
  }

  await cache.create(recursive: true);
  // Stage on the same filesystem so the verified file is published atomically.
  final staging = await cache.createTemp('fetch-');
  final download = File('${staging.path}/$asset');
  const maxAttempts = 3;

  try {
    for (var attempt = 1; attempt <= maxAttempts; attempt++) {
      final result = await Process.run('curl', [
        '--disable',
        '--fail',
        '--location',
        '--silent',
        '--show-error',
        '--max-time',
        '30',
        '--output',
        download.path,
        url,
      ]);
      final actualHash = result.exitCode == 0 ? await _sha256(download) : null;

      if (actualHash == expectedHash) {
        await download.rename(library.path);
        stdout.writeln('Prepared $asset from $releaseTag.');
        return;
      }

      final reason = actualHash == null
          ? 'curl exited with ${result.exitCode}: ${result.stderr.toString().trim()}'
          : 'SHA-256 was $actualHash, expected $expectedHash';
      stderr.writeln('$asset attempt $attempt/$maxAttempts failed: $reason');

      if (attempt < maxAttempts) {
        await Future<void>.delayed(Duration(seconds: 2 * attempt));
      }
    }

    exitCode = 1;
  } finally {
    await staging.delete(recursive: true);
  }
}

Future<String> _sha256(File file) async {
  final digest = await file.openRead().transform(sha256).first;
  return digest.toString();
}
