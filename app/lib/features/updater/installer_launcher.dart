import 'dart:io';

import 'package:collection/collection.dart';

/// Launches the platform-appropriate installer after a successful
/// checksum verification and then exits the app.
abstract final class InstallerLauncher {
  /// Installs [path] using the strategy matching the current platform.
  ///
  /// [stopServer] ends the server bundled with the macOS app, which would
  /// otherwise outlive this process.
  ///
  /// Throws if the installer launch fails so the caller can surface an error
  /// rather than silently exiting.
  static Future<void> launch(
    String path, {
    required Future<void> Function() stopServer,
  }) async {
    // Self-update is not supported on iOS
    if (Platform.isIOS) return;

    if (Platform.isMacOS) {
      await _launchMacOS(path, stopServer);
    } else if (Platform.isLinux) {
      await _launchLinux(path);
    } else if (Platform.isWindows) {
      await _launchWindows(path);
    } else {
      throw UnsupportedError('Self-update is not supported on this platform.');
    }
    exit(0);
  }

  // -- macOS ------------------------------------------------------------------

  static Future<void> _launchMacOS(
    String path,
    Future<void> Function() stopServer,
  ) async {
    // <bundle>.app/Contents/MacOS/<executable>
    final bundle = File(Platform.resolvedExecutable).parent.parent.parent;
    await replaceMacOSBundle(zipPath: path, installedBundle: bundle);
    await stopServer();
    // Without -n, `open` would only bring this process to the front.
    await _run('open', ['-n', bundle.path]);
  }

  // -- Linux ------------------------------------------------------------------

  static Future<void> _launchLinux(String path) async {
    await _run('chmod', ['+x', path]);
    await Process.start(path, [], mode: ProcessStartMode.detached);
  }

  // -- Windows ----------------------------------------------------------------

  /// The installer replaces the files of this process and then starts the new
  /// version, so it has to outlive the app.
  static Future<void> _launchWindows(String path) async {
    await Process.start(path, ['/SILENT'], mode: ProcessStartMode.detached);
  }
}

/// Replaces [installedBundle] with the app in the archive at [zipPath] and
/// deletes the archive. The installed app stays as it is when this throws.
///
/// macOS lets a running app be replaced: the process keeps its open files.
Future<void> replaceMacOSBundle({
  required String zipPath,
  required Directory installedBundle,
}) async {
  // Next to the installed app, so that both moves are renames on one volume.
  final folder = installedBundle.parent.path;
  final staging = Directory('$folder/.assistant-update');
  try {
    if (staging.existsSync()) await staging.delete(recursive: true);
    await staging.create();
  } on FileSystemException {
    throw Exception(
      'Assistant cannot replace itself in $folder. '
      'Download the new version from the release page instead.',
    );
  }

  try {
    // ditto keeps the symlinks and metadata that the code signature covers.
    await _run('ditto', ['-x', '-k', zipPath, staging.path]);
    final update = staging.listSync().whereType<Directory>().firstWhereOrNull(
      (d) => d.path.endsWith('.app'),
    );
    if (update == null) throw Exception('The update contains no app.');

    final previous = await installedBundle.rename('${staging.path}/previous');
    try {
      await update.rename(installedBundle.path);
    } catch (_) {
      await previous.rename(installedBundle.path);
      rethrow;
    }
  } finally {
    await staging.delete(recursive: true);
    await File(zipPath).delete();
  }
}

Future<void> _run(String executable, List<String> arguments) async {
  final result = await Process.run(executable, arguments);
  if (result.exitCode != 0) {
    throw Exception(
      '$executable failed (exit ${result.exitCode}): ${result.stderr}',
    );
  }
}
