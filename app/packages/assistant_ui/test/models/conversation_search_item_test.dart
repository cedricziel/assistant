import 'package:assistant_ui/models.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  test('segments compare by value', () {
    expect(
      const SearchSegmentItem(text: 'a', highlighted: true),
      const SearchSegmentItem(text: 'a', highlighted: true),
    );
    expect(
      const SearchSegmentItem(text: 'a', highlighted: true),
      isNot(const SearchSegmentItem(text: 'a', highlighted: false)),
    );
  });
}
