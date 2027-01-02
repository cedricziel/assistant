@TestOn('mac-os')
library;

import 'dart:io';

import 'package:assistant_app/features/updater/installer_launcher.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  late Directory root;
  late Directory installed;

  setUp(() {
    root = Directory.systemTemp.createTempSync('assistant-update');
    installed = _bundle('${root.path}/Applications', 'old');
  });
  tearDown(() => root.deleteSync(recursive: true));

  String marker() =>
      File('${installed.path}/Contents/version').readAsStringSync();

  Future<String> zipOf(Directory bundle) async {
    final zip = '${root.path}/update.zip';
    final result = await Process.run('ditto', [
      '-c',
      '-k',
      '--keepParent',
      bundle.path,
      zip,
    ]);
    expect(result.exitCode, 0, reason: '${result.stderr}');
    return zip;
  }

  test('replaces the installed app and drops files of the old one', () async {
    File('${installed.path}/Contents/stale').writeAsStringSync('old');
    final release = _bundle('${root.path}/release', 'new');
    Link('${release.path}/Contents/Current').createSync('version');
    final zip = await zipOf(release);

    await replaceMacOSBundle(zipPath: zip, installedBundle: installed);

    expect(marker(), 'new');
    expect(
      File('${installed.path}/Contents/stale').existsSync(),
      isFalse,
      reason: 'a leftover file breaks the code signature',
    );
    expect(
      Link('${installed.path}/Contents/Current').targetSync(),
      'version',
      reason: 'frameworks rely on symlinks',
    );
    expect(
      root.listSync().map((e) => e.uri.pathSegments.lastWhere((s) => s != '')),
      unorderedEquals(['Applications', 'release']),
      reason: 'the download and its extracted copy are cleaned up',
    );
  });

  test('keeps the installed app when the archive holds no app', () async {
    final other = Directory('${root.path}/release/readme')
      ..createSync(recursive: true);
    final zip = await zipOf(other);

    await expectLater(
      replaceMacOSBundle(zipPath: zip, installedBundle: installed),
      throwsException,
    );
    expect(marker(), 'old');
  });

  test('keeps the installed app when its folder is read-only', () async {
    final zip = await zipOf(_bundle('${root.path}/release', 'new'));
    final folder = installed.parent.path;
    Process.runSync('chmod', ['u-w', folder]);
    addTearDown(() => Process.runSync('chmod', ['u+w', folder]));

    await expectLater(
      replaceMacOSBundle(zipPath: zip, installedBundle: installed),
      throwsException,
    );
    Process.runSync('chmod', ['u+w', folder]);
    expect(marker(), 'old');
  });
}

Directory _bundle(String parent, String version) {
  final bundle = Directory('$parent/assistant_app.app');
  File('${bundle.path}/Contents/version')
    ..createSync(recursive: true)
    ..writeAsStringSync(version);
  return bundle;
}
