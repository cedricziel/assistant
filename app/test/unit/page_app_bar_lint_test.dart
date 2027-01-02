import 'dart:io';

import 'package:flutter_test/flutter_test.dart';

final _plainAppBar = RegExp(r'(?<!\w)(AppBar|SliverAppBar)(\.\w+)?\(');

/// The wrappers that keep their app bar clear of the navigation toggle.
const _wrappers = {
  'shared/platform/page_app_bar.dart',
  'shared/platform/adaptive_sliver_nav_bar.dart',
};

void main() {
  test('pages use PageAppBar or AdaptiveSliverNavBar', () {
    final offenders = <String>[];
    for (final entity in Directory('lib').listSync(recursive: true)) {
      if (entity is! File || !entity.path.endsWith('.dart')) continue;
      final relative = entity.uri.path.substring('lib/'.length);
      if (_wrappers.contains(relative)) continue;
      final lines = entity.readAsLinesSync();
      for (var i = 0; i < lines.length; i++) {
        if (_plainAppBar.hasMatch(lines[i])) {
          offenders.add('$relative:${i + 1}: ${lines[i].trim()}');
        }
      }
    }
    expect(
      offenders,
      isEmpty,
      reason: 'The navigation toggle of the wide layout covers a plain AppBar',
    );
  });
}
