import 'package:assistant_api/assistant_api.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:go_router/go_router.dart';
import 'package:material_ui/material_ui.dart';

import 'package:assistant_app/features/workflows/workflow_editor_model.dart';
import 'package:assistant_app/features/workflows/workflow_editor_screen.dart';
import 'package:assistant_app/features/workflows/workflow_mobile_editor.dart';
import 'package:assistant_app/features/workflows/workflow_node_config_sheet.dart';
import 'package:assistant_app/features/workflows/workflows_provider.dart';

const _mobile = Size(400, 844);
const _desktop = Size(1200, 900);

// Indentation, quotes and newlines must survive editing unchanged.
const _code =
    'total = 0\nfor n in [1, 2]:\n    total += n\nresult = "t=\'x\'"\n';

final _field = find.byKey(const ValueKey('code-step-field'));

void _useViewport(WidgetTester tester, Size size) {
  tester.view.physicalSize = size;
  tester.view.devicePixelRatio = 1.0;
  addTearDown(tester.view.reset);
}

Future<_RecordingWorkflowsNotifier> _pumpEditor(
  WidgetTester tester,
  Size size,
) async {
  _useViewport(tester, size);
  final notifier = _RecordingWorkflowsNotifier();
  final router = GoRouter(
    routes: [
      GoRoute(path: '/', builder: (_, _) => const WorkflowEditorScreen()),
      GoRoute(
        path: '/workflows',
        builder: (_, _) => const Scaffold(body: Text('workflows')),
      ),
    ],
  );
  await tester.pumpWidget(
    ProviderScope(
      overrides: [workflowsProvider.overrideWith(() => notifier)],
      child: MaterialApp.router(routerConfig: router),
    ),
  );
  await tester.pump();
  return notifier;
}

/// Add a node from the palette, whichever layout is showing.
Future<void> _addFromPalette(WidgetTester tester, String title) async {
  final mobileButton = find.text('Add step');
  await tester.tap(
    mobileButton.evaluate().isEmpty ? find.byTooltip('Add node') : mobileButton,
  );
  await tester.pumpAndSettle();
  await tester.scrollUntilVisible(
    find.text(title),
    200,
    scrollable: find
        .descendant(
          of: find.byType(DraggableScrollableSheet),
          matching: find.byType(Scrollable),
        )
        .first,
  );
  await tester.pumpAndSettle();
  await tester.tap(find.text(title));
  await tester.pumpAndSettle();
}

/// Open the config sheet of the node added last.
Future<void> _editLastNode(WidgetTester tester) async {
  final fit = find.byTooltip('Fit to view');
  if (fit.evaluate().isEmpty) {
    await tester.tap(find.byType(MobileNodeCard).last);
  } else {
    await tester.tap(fit);
    await tester.pumpAndSettle();
    await tester.tap(find.byIcon(Icons.edit).last);
  }
  await tester.pumpAndSettle();
}

Future<void> _apply(WidgetTester tester) async {
  await tester.ensureVisible(find.text('Apply'));
  await tester.tap(find.text('Apply'));
  await tester.pumpAndSettle();
}

Future<void> _createWorkflow(WidgetTester tester) async {
  await tester.tap(find.byTooltip('Automation settings'));
  await tester.pumpAndSettle();
  await tester.enterText(find.widgetWithText(TextField, 'Name'), 'Sum');
  await tester.tap(find.text('Apply Settings'));
  await tester.pumpAndSettle();
  await tester.tap(find.text('Create'));
  await tester.pumpAndSettle();
}

Map<String, dynamic> _codeConfig(Map<String, dynamic> graph) =>
    (graph['nodes'] as List)
        .cast<Map<String, dynamic>>()
        .map((node) => node['config'] as Map<String, dynamic>)
        .singleWhere((config) => config['type'] == 'code');

void main() {
  test('a code node is an action labelled Code', () {
    final node = EditorNode(
      id: 'n1',
      kind: 'action',
      config: {'type': 'code', 'code': ''},
      position: Offset.zero,
    );

    expect(node.label, 'Code');
    expect(node.outcomesLabels, ['success', 'failure']);
  });

  for (final (layout, size) in [('mobile', _mobile), ('desktop', _desktop)]) {
    group('code step on the $layout layout', () {
      testWidgets('is added from the palette, edited and saved', (
        tester,
      ) async {
        final notifier = await _pumpEditor(tester, size);
        await _addFromPalette(tester, 'Code');
        await _editLastNode(tester);

        await tester.enterText(_field, _code);
        await _apply(tester);
        await _createWorkflow(tester);

        expect(_codeConfig(notifier.savedGraph!), {
          'type': 'code',
          'code': _code,
        });
      });

      testWidgets('shows the saved code when opened again', (tester) async {
        await _pumpEditor(tester, size);
        await _addFromPalette(tester, 'Code');
        await _editLastNode(tester);
        await tester.enterText(_field, _code);
        await _apply(tester);

        await _editLastNode(tester);

        expect(tester.widget<TextFormField>(_field).controller!.text, _code);
      });

      testWidgets('with no code is not saved and says what to do', (
        tester,
      ) async {
        final notifier = await _pumpEditor(tester, size);
        await _addFromPalette(tester, 'Code');

        await _createWorkflow(tester);

        expect(
          find.text('A code step has no code. Add code or delete the step.'),
          findsOneWidget,
        );
        expect(notifier.savedGraph, isNull);
      });
    });
  }

  group('code config form', () {
    testWidgets('is a monospace multi-line field that leaves quotes alone', (
      tester,
    ) async {
      await _pumpEditor(tester, _mobile);
      await _addFromPalette(tester, 'Code');
      await _editLastNode(tester);

      final field = tester.widget<TextField>(
        find.descendant(of: _field, matching: find.byType(TextField)),
      );
      expect(field.style!.fontFamily, startsWith('JetBrainsMono'));
      expect(field.minLines, greaterThan(1));
      expect(field.maxLines, greaterThan(field.minLines!));
      expect(field.smartQuotesType, SmartQuotesType.disabled);
      expect(field.smartDashesType, SmartDashesType.disabled);
      expect(field.autocorrect, isFalse);
      expect(field.enableSuggestions, isFalse);
    });

    testWidgets('explains itself while empty, without an error', (
      tester,
    ) async {
      await _pumpEditor(tester, _mobile);
      await _addFromPalette(tester, 'Code');
      await _editLastNode(tester);

      expect(find.textContaining('result = {'), findsOneWidget);
      expect(find.textContaining('Set `result`'), findsOneWidget);
      expect(find.text('Enter the code to run'), findsNothing);
    });

    testWidgets('flags code that was typed and removed', (tester) async {
      await _pumpEditor(tester, _mobile);
      await _addFromPalette(tester, 'Code');
      await _editLastNode(tester);

      await tester.enterText(_field, 'x');
      await tester.enterText(_field, '  ');
      await tester.pump();

      expect(find.text('Enter the code to run'), findsOneWidget);
    });

    testWidgets('names the earlier results the code can read', (tester) async {
      _useViewport(tester, _desktop);
      EditorNode action(String id, String type) => EditorNode(
        id: id,
        kind: 'action',
        config: {'type': type},
        position: Offset.zero,
      );
      final code = action('transform', 'code');

      await tester.pumpWidget(
        MaterialApp(
          home: Scaffold(
            body: NodeConfigSheet(
              node: code,
              nodes: [
                action('fetch', 'http_request'),
                action('ask', 'assistant_turn'),
                code,
              ],
            ),
          ),
        ),
      );

      expect(find.text('steps["fetch"]  (HTTP Request)'), findsOneWidget);
      // An assistant turn records no output, and a step cannot read itself.
      expect(find.textContaining('steps["ask"]'), findsNothing);
      expect(find.textContaining('steps["transform"]'), findsNothing);
    });

    testWidgets('can be applied on a phone with the keyboard open', (
      tester,
    ) async {
      await _pumpEditor(tester, const Size(360, 640));
      await _addFromPalette(tester, 'Code');
      await _editLastNode(tester);

      tester.view.viewInsets = const FakeViewPadding(bottom: 300);
      await tester.enterText(_field, List.filled(40, 'x = 1').join('\n'));
      await tester.pumpAndSettle();
      await _apply(tester);

      expect(tester.takeException(), isNull);
      expect(_field, findsNothing, reason: 'sheet closed');
    });
  });
}

class _RecordingWorkflowsNotifier extends WorkflowsNotifier {
  Map<String, dynamic>? savedGraph;

  @override
  Future<List<WorkflowSummary>> build() async => [];

  @override
  Future<String?> createWorkflow({
    required String name,
    String? description,
    required Map<String, dynamic> graph,
    bool active = false,
  }) async {
    savedGraph = graph;
    return null;
  }
}
