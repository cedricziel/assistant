import 'dart:convert';

import 'package:assistant_app/services/share_service.dart';
import 'package:file_picker/file_picker.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter_test/flutter_test.dart';

class _FakeFilePicker extends FilePickerPlatform {
  Uint8List? saved;

  @override
  Future<Uri?> saveFile({
    required String fileName,
    required Uint8List bytes,
    required String mimeType,
    String? dialogTitle,
    String? initialDirectory,
    List<String>? allowedExtensions,
    dynamic Function(FilePickerStatus)? onFileSaving,
    DarwinOptions darwinOptions = const DarwinOptions(),
    WindowsOptions windowsOptions = const WindowsOptions(),
    LinuxOptions linuxOptions = const LinuxOptions(),
    WebOptions webOptions = const WebOptions(),
  }) async {
    saved = bytes;
    return Uri.file('/tmp/$fileName');
  }
}

void main() {
  test('saveText writes UTF-8', () async {
    debugDefaultTargetPlatformOverride = TargetPlatform.windows;
    addTearDown(() => debugDefaultTargetPlatformOverride = null);
    final picker = _FakeFilePicker();
    FilePickerPlatform.instance = picker;
    const text = 'Grüße – 日本語 🎉';

    await ShareService.instance.saveText(text, suggestedFilename: 'chat.md');

    expect(utf8.decode(picker.saved!), text);
  });
}
