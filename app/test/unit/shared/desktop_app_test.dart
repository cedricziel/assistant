import 'package:assistant_app/shared/platform/platform.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  for (final (platform, expected) in [
    (TargetPlatform.macOS, true),
    (TargetPlatform.windows, true),
    (TargetPlatform.iOS, false),
    (TargetPlatform.linux, false),
  ]) {
    test('isDesktopApp is $expected on ${platform.name}', () {
      debugDefaultTargetPlatformOverride = platform;
      addTearDown(() => debugDefaultTargetPlatformOverride = null);
      expect(isDesktopApp, expected);
    });
  }
}
