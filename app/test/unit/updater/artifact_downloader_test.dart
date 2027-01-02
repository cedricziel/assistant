import 'dart:convert';
import 'dart:io';

import 'package:dio/dio.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';

import 'package:assistant_app/features/updater/artifact_downloader.dart';
import 'package:assistant_app/features/updater/update_service.dart';

const _releasePage = 'https://example.com/releases/v2.0.0';
const _wrongSha256 =
    'deadbeefdeadbeefdeadbeefdeadbeefdeadbeefdeadbeefdeadbeefdeadbeef';

ReleaseAsset _asset(String name, {String scheme = 'https'}) => ReleaseAsset(
  name: name,
  browserDownloadUrl: '$scheme://example.com/$name',
  size: 1,
);

/// The installers and server binaries of a release, without its checksums.
List<ReleaseAsset> _binaries({String scheme = 'https'}) => [
  _asset('assistant-v1.0.0-linux-x86_64.tar.gz', scheme: scheme),
  _asset('assistant-v1.0.0-macos-arm64.tar.gz', scheme: scheme),
  _asset('assistant-v1.0.0-windows-x64.exe', scheme: scheme),
  _asset('assistant-app-v1.0.0-windows-x64-setup.exe', scheme: scheme),
  _asset('assistant-app-v1.0.0-macos-arm64.zip', scheme: scheme),
  _asset('assistant-v1.0.0-x86_64.AppImage', scheme: scheme),
];

String get _hostInstaller =>
    selectReleaseAsset(_binaries(), Platform.operatingSystem)!.name;

/// Serves `checksums.sha256` with [checksums] and every other file as bytes.
class _ReleaseAdapter implements HttpClientAdapter {
  _ReleaseAdapter(this.checksums);

  final String checksums;
  final requested = <String>[];

  @override
  Future<ResponseBody> fetch(
    RequestOptions options,
    Stream<Uint8List>? requestStream,
    Future<void>? cancelFuture,
  ) async {
    final name = options.uri.pathSegments.last;
    requested.add(name);
    return ResponseBody.fromBytes(
      utf8.encode(name == 'checksums.sha256' ? checksums : 'hello world'),
      200,
    );
  }

  @override
  void close({bool force = false}) {}
}

// No case lets verification succeed: that would launch the installer and
// exit the process.
void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  late Directory supportDir;
  late List<String> opened;
  late List<String> statuses;

  void mockChannel(String name, Object? Function(MethodCall call) handler) {
    final channel = MethodChannel(name);
    final messenger =
        TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
    messenger.setMockMethodCallHandler(channel, (call) async => handler(call));
    addTearDown(() => messenger.setMockMethodCallHandler(channel, null));
  }

  setUp(() async {
    supportDir = await Directory.systemTemp.createTemp('updater_test_');
    addTearDown(() => supportDir.delete(recursive: true));
    opened = [];
    statuses = [];
    mockChannel('plugins.flutter.io/path_provider', (_) => supportDir.path);
    mockChannel('plugins.flutter.io/url_launcher', (call) {
      if (call.method == 'launch') {
        opened.add((call.arguments as Map)['url'] as String);
      }
      return true;
    });
  });

  Future<void> install(_ReleaseAdapter adapter, List<ReleaseAsset> assets) =>
      ArtifactDownloader(dio: Dio()..httpClientAdapter = adapter)
          .downloadAndInstall(
            ReleaseInfo(
              tagName: 'v2.0.0',
              body: '',
              htmlUrl: _releasePage,
              assets: assets,
            ),
            onProgress: (_, _) {},
            onStatus: statuses.add,
            cancelToken: CancelToken(),
            stopServer: () async => fail('nothing may be installed'),
          );

  for (final (os, expected) in [
    ('windows', 'assistant-app-v1.0.0-windows-x64-setup.exe'),
    ('macos', 'assistant-app-v1.0.0-macos-arm64.zip'),
    ('linux', 'assistant-v1.0.0-x86_64.AppImage'),
  ]) {
    test('$os updates from $expected', () {
      expect(selectReleaseAsset(_binaries(), os)?.name, expected);
    });
  }

  test('finds nothing when the release has no asset for the platform', () {
    expect(selectReleaseAsset([_binaries().first], 'windows'), isNull);
  });

  final checksumMismatch = throwsA(
    isA<Exception>().having((e) => '$e', 'message', contains('Checksum')),
  );

  test('a checksum mismatch deletes the download and throws', () async {
    final adapter = _ReleaseAdapter('$_wrongSha256  $_hostInstaller\n');

    await expectLater(
      install(adapter, [..._binaries(), _asset('checksums.sha256')]),
      checksumMismatch,
    );

    expect(adapter.requested, ['checksums.sha256', _hostInstaller]);
    expect(supportDir.listSync(), isEmpty);
    expect(statuses, isNot(contains('Launching installer…')));
  });

  test('an installer the checksum file does not list is rejected', () async {
    final adapter = _ReleaseAdapter('$_wrongSha256  some-other-file\n');

    await expectLater(
      install(adapter, [..._binaries(), _asset('checksums.sha256')]),
      checksumMismatch,
    );

    expect(supportDir.listSync(), isEmpty);
  });

  test('without a checksum file it opens the release page instead', () async {
    await install(_ReleaseAdapter(''), _binaries());

    expect(opened, [_releasePage]);
    expect(supportDir.listSync(), isEmpty);
    expect(statuses, isNot(contains('Launching installer…')));
  });

  test('a download URL that is not HTTPS is refused', () async {
    final adapter = _ReleaseAdapter('');

    await expectLater(
      install(adapter, _binaries(scheme: 'http')),
      throwsA(
        isA<Exception>().having((e) => '$e', 'message', contains('non-HTTPS')),
      ),
    );

    expect(adapter.requested, isEmpty);
  });

  test('without an installer for this platform it opens the page', () async {
    final adapter = _ReleaseAdapter('');

    await install(adapter, [_asset('assistant-unknown.tar.gz')]);

    expect(opened, [_releasePage]);
    expect(adapter.requested, isEmpty);
  });
}
