import 'package:material_ui/material_ui.dart';
import 'package:flutter_smooth_markdown/flutter_smooth_markdown.dart';
import 'package:flutter_test/flutter_test.dart';

import 'package:assistant_app/features/chat/theme_aware_mermaid.dart';

void main() {
  group('mermaidStyleFromColorScheme', () {
    for (final brightness in Brightness.values) {
      test('takes every colour from a ${brightness.name} scheme', () {
        final cs = ColorScheme.fromSeed(
          seedColor: const Color(0xFF1A73E8),
          brightness: brightness,
        );

        final style = mermaidStyleFromColorScheme(cs);

        expect(
          style.themeMode,
          brightness == Brightness.dark
              ? MermaidThemeMode.dark
              : MermaidThemeMode.light,
        );
        final colors = {
          'background': (
            style.backgroundColor,
            cs.surfaceContainerHighest.toARGB32(),
          ),
          'node fill': (
            style.defaultNodeStyle.fillColor,
            cs.primaryContainer.toARGB32(),
          ),
          'node stroke': (
            style.defaultNodeStyle.strokeColor,
            cs.primary.toARGB32(),
          ),
          'node text': (
            style.defaultNodeStyle.textColor,
            cs.onPrimaryContainer.toARGB32(),
          ),
          'edge stroke': (
            style.defaultEdgeStyle.strokeColor,
            cs.outline.toARGB32(),
          ),
          'edge label color': (
            style.defaultEdgeStyle.labelColor,
            cs.onSurfaceVariant.toARGB32(),
          ),
          'edge label background': (
            style.defaultEdgeStyle.labelBackgroundColor,
            cs.surfaceContainerHighest.toARGB32(),
          ),
        };
        colors.forEach((name, color) {
          final (actual, expected) = color;
          expect(actual, expected, reason: name);
        });
      });
    }
  });

  group('ThemeAwareMermaidBuilder', () {
    test('canBuild returns true for MermaidDiagramNode', () {
      final style = mermaidStyleFromColorScheme(
        ColorScheme.fromSeed(seedColor: const Color(0xFF1A73E8)),
      );
      final builder = ThemeAwareMermaidBuilder(style: style);

      expect(
        builder.canBuild(const MermaidDiagramNode(code: 'graph TD\nA-->B')),
        isTrue,
      );
    });

    test('canBuild returns false for non-Mermaid nodes', () {
      final style = mermaidStyleFromColorScheme(
        ColorScheme.fromSeed(seedColor: const Color(0xFF1A73E8)),
      );
      final builder = ThemeAwareMermaidBuilder(style: style);

      // Use a generic MarkdownNode subtype that isn't MermaidDiagramNode.
      expect(builder.canBuild(const _FakeNode()), isFalse);
    });

    testWidgets('build produces a MermaidDiagram with the given style', (
      tester,
    ) async {
      final cs = ColorScheme.fromSeed(
        seedColor: const Color(0xFF1A73E8),
        brightness: Brightness.dark,
      );
      final style = mermaidStyleFromColorScheme(cs);
      final builder = ThemeAwareMermaidBuilder(style: style);
      const node = MermaidDiagramNode(code: 'graph TD\n  A-->B');

      final widget = builder.build(
        node,
        MarkdownStyleSheet.dark(),
        const MarkdownRenderContext(),
      );

      // Pump the widget inside a constrained box so LayoutBuilder resolves.
      await tester.pumpWidget(
        MaterialApp(
          theme: ThemeData(colorScheme: cs),
          home: Scaffold(
            body: SizedBox(width: 600, height: 400, child: widget),
          ),
        ),
      );

      // The tree should contain a MermaidDiagram somewhere.
      expect(find.byType(MermaidDiagram), findsOneWidget);
    });
  });
}

/// Minimal fake node for testing canBuild rejects non-Mermaid nodes.
class _FakeNode extends MarkdownNode {
  const _FakeNode();

  @override
  String get type => 'fake';

  @override
  Map<String, dynamic> toJson() => {'type': type};

  @override
  MarkdownNode copyWith() => this;
}
