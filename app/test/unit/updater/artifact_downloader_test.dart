import 'package:flutter_test/flutter_test.dart';

import 'package:assistant_app/features/updater/artifact_downloader.dart';
import 'package:assistant_app/features/updater/update_service.dart';

ReleaseAsset _asset(String name) => ReleaseAsset(
  name: name,
  browserDownloadUrl: 'https://example.com/$name',
  size: 1,
);

void main() {
  final assets = [
    _asset('assistant-v1.0.0-linux-x86_64.tar.gz'),
    _asset('assistant-v1.0.0-macos-arm64.tar.gz'),
    _asset('assistant-v1.0.0-windows-x64.exe'),
    _asset('assistant-app-v1.0.0-windows-x64-setup.exe'),
    _asset('assistant-app-v1.0.0-macos-arm64.zip'),
    _asset('assistant-v1.0.0-x86_64.AppImage'),
    _asset('checksums.sha256'),
  ];

  for (final (os, expected) in [
    ('windows', 'assistant-app-v1.0.0-windows-x64-setup.exe'),
    ('macos', 'assistant-app-v1.0.0-macos-arm64.zip'),
    ('linux', 'assistant-v1.0.0-x86_64.AppImage'),
  ]) {
    test('$os updates from $expected', () {
      expect(selectReleaseAsset(assets, os)?.name, expected);
    });
  }

  test('finds nothing when the release has no asset for the platform', () {
    expect(selectReleaseAsset([assets.first], 'windows'), isNull);
  });
}
