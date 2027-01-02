import 'package:material_ui/material_ui.dart';
import 'package:flutter_test/flutter_test.dart';

import 'package:assistant_app/shared/theme/assistant_colors.dart';
import 'package:assistant_app/shared/theme/assistant_spacing.dart';
import 'package:assistant_app/shared/theme/assistant_theme.dart';
import 'package:assistant_app/shared/theme/assistant_typography.dart';

void main() {
  for (final theme in [assistantLightTheme(), assistantDarkTheme()]) {
    test('neutral chat surfaces and controls in ${theme.brightness}', () {
      final colors = theme.colorScheme;
      for (final color in [
        colors.surface,
        colors.surfaceContainerLow,
        colors.primary,
        colors.secondaryContainer,
      ]) {
        expect((color.r - color.b).abs(), lessThan(.025));
      }
      expect(colors.surfaceContainerLow, isNot(colors.surface));
      expect(theme.splashFactory, NoSplash.splashFactory);
    });
  }

  group('assistantLightTheme()', () {
    final theme = assistantLightTheme();

    test('uses Material 3', () {
      expect(theme.useMaterial3, isTrue);
    });

    test('UI uses the bundled Geist type scale', () {
      final text = theme.textTheme;
      expect(text.bodyLarge?.fontFamily, 'Geist');
      expect(text.bodyLarge?.fontSize, 15);
      expect(text.bodyMedium?.fontSize, 14);
      expect(text.labelLarge?.fontSize, 13);
      expect(text.headlineMedium?.fontSize, 30);
      expect(text.headlineSmall?.fontSize, 24);
      expect(
        conversationSidebarTheme(theme).listTileTheme.titleTextStyle?.fontSize,
        13,
      );
    });

    test('color scheme tertiary equals AssistantColors.accentTertiary', () {
      expect(theme.colorScheme.tertiary, AssistantColors.accentTertiary);
    });

    test('color scheme secondary equals AssistantColors.accentSecondary', () {
      expect(theme.colorScheme.secondary, AssistantColors.accentSecondary);
    });
  });

  group('assistantDarkTheme()', () {
    final theme = assistantDarkTheme();

    test('uses Material 3', () {
      expect(theme.useMaterial3, isTrue);
    });

    test('color scheme brightness is dark', () {
      expect(theme.colorScheme.brightness, Brightness.dark);
    });

    test('color scheme tertiary equals AssistantColors.accentTertiary', () {
      expect(theme.colorScheme.tertiary, AssistantColors.accentTertiary);
    });
  });

  group('AssistantTypography', () {
    test('mono style uses JetBrainsMono', () {
      expect(AssistantTypography.mono.fontFamily, startsWith('JetBrainsMono'));
    });
  });

  group('AssistantSpacing', () {
    test('defines the documented scale', () {
      expect(AssistantSpacing.xs, 4);
      expect(AssistantSpacing.sm, 8);
      expect(AssistantSpacing.md, 12);
      expect(AssistantSpacing.lg, 16);
      expect(AssistantSpacing.xl, 24);
      expect(AssistantSpacing.xxl, 32);
    });
  });

  group('AssistantRadius', () {
    test('defines small/medium/large radii', () {
      expect(AssistantRadius.sm, 8);
      expect(AssistantRadius.md, 12);
      expect(AssistantRadius.lg, 16);
    });
  });
}
