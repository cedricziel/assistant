import 'dart:io';

import 'package:flutter_test/flutter_test.dart';

void main() {
  test('web startup shows status until Flutter paints its first frame', () {
    final html = File('web/index.html').readAsStringSync();
    expect(html, contains('role="status"'));
    expect(html, contains('Loading Assistant'));
    expect(html, contains('flutter-first-frame'));
    expect(
      html.indexOf('flutter-first-frame'),
      lessThan(html.indexOf('src="flutter_bootstrap.js"')),
    );
  });
}
