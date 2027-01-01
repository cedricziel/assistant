import 'package:assistant_app/shared/ellipsize.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  for (final (text, expected) in [
    ('short', 'short'),
    ('12345678', '12345678'),
    ('123456789', '1234567…'),
    ('123456👩‍👩‍👧tail', '123456👩‍👩‍👧…'),
    ('👍👍👍👍👍👍👍👍', '👍👍👍👍👍👍👍👍'),
  ]) {
    test('"$text" in 8 characters is "$expected"', () {
      expect(ellipsize(text, 8), expected);
    });
  }
}
