import 'package:assistant_ui/assistant_ui.dart';
import 'package:assistant_ui/models.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';

void main() {
  testWidgets('arguments are shown next to an approval as they will run', (
    tester,
  ) async {
    await tester.pumpWidget(
      MaterialApp(
        home: Scaffold(
          body: GenericToolResultView(
            record: ToolCallRecord(
              toolName: 'bash',
              status: ToolCallStatus.pending,
              arguments: const {'command': 'ls \u202egpj.exe'},
            ),
          ),
        ),
      ),
    );

    expect(find.textContaining(r'ls \u202egpj.exe'), findsOneWidget);
    expect(find.textContaining('\u202e'), findsNothing);
  });
}
