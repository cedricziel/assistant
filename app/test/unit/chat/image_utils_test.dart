import 'package:assistant_app/features/chat/image_utils.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  test('mimeFromExtension ignores case and falls back to octet-stream', () {
    const cases = {
      'png': 'image/png',
      'jpg': 'image/jpeg',
      'jpeg': 'image/jpeg',
      'gif': 'image/gif',
      'webp': 'image/webp',
      'heic': 'image/heic',
      'heif': 'image/heic',
      'HEIC': 'image/heic',
      'PNG': 'image/png',
      'Jpg': 'image/jpeg',
      'xyz': 'application/octet-stream',
      null: 'application/octet-stream',
    };
    cases.forEach((extension, mime) {
      expect(mimeFromExtension(extension), mime, reason: '$extension');
    });
  });

  test('needsConversion is true only for HEIC and HEIF', () {
    const cases = {
      'heic': true,
      'heif': true,
      'HEIC': true,
      'Heif': true,
      'png': false,
      'jpg': false,
      'jpeg': false,
      'gif': false,
      'webp': false,
      null: false,
    };
    cases.forEach((extension, converts) {
      expect(needsConversion(extension), converts, reason: '$extension');
    });
  });
}
