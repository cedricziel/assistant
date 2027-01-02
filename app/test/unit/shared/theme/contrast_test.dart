import 'package:material_ui/material_ui.dart';
import 'package:flutter_test/flutter_test.dart';

import 'package:assistant_app/shared/theme/assistant_theme.dart';

import '../../../support/contrast.dart';

void main() {
  for (final theme in [assistantLightTheme(), assistantDarkTheme()]) {
    test('chat and sidebar text meet AA in ${theme.brightness}', () {
      final colors = theme.colorScheme;
      for (final (foreground, background) in [
        (colors.onSurface, colors.surfaceContainerLow),
        (colors.onSurfaceVariant, colors.surfaceContainerLow),
        (colors.onSurfaceVariant, colors.surfaceContainerLowest),
        (colors.onSecondaryContainer, colors.secondaryContainer),
        (colors.onPrimary, colors.primary),
      ]) {
        expect(
          contrastRatio(foreground, background),
          greaterThanOrEqualTo(4.5),
          reason: '$foreground on $background',
        );
      }
    });
  }

  group('Theme contrast — body text (AA: 4.5:1)', () {
    test('light theme: onSurface vs surface passes AA', () {
      final scheme = assistantLightTheme().colorScheme;
      expect(
        contrastRatio(scheme.onSurface, scheme.surface),
        greaterThanOrEqualTo(4.5),
      );
    });

    test('dark theme: onSurface vs surface passes AA', () {
      final scheme = assistantDarkTheme().colorScheme;
      expect(
        contrastRatio(scheme.onSurface, scheme.surface),
        greaterThanOrEqualTo(4.5),
      );
    });

    test('light theme: onSurface vs surfaceContainerLowest passes AA', () {
      final scheme = assistantLightTheme().colorScheme;
      expect(
        contrastRatio(scheme.onSurface, scheme.surfaceContainerLowest),
        greaterThanOrEqualTo(4.5),
      );
    });

    test('dark theme: onSurface vs surfaceContainerLowest passes AA', () {
      final scheme = assistantDarkTheme().colorScheme;
      expect(
        contrastRatio(scheme.onSurface, scheme.surfaceContainerLowest),
        greaterThanOrEqualTo(4.5),
      );
    });
  });

  for (final (name, theme) in [
    ('light', assistantLightTheme()),
    ('dark', assistantDarkTheme()),
  ]) {
    final scheme = theme.colorScheme;

    test('$name theme: text on accent containers passes AA', () {
      for (final (role, text, fill) in [
        ('tertiary', scheme.onTertiaryContainer, scheme.tertiaryContainer),
        ('secondary', scheme.onSecondaryContainer, scheme.secondaryContainer),
      ]) {
        expect(
          contrastRatio(text, fill),
          greaterThanOrEqualTo(4.5),
          reason: '$role container',
        );
      }
    });

    test(
      '$name theme: success container is green like the tertiary accent',
      () {
        final accentHue = HSLColor.fromColor(scheme.tertiary).hue;
        for (final color in [
          scheme.tertiaryContainer,
          scheme.onTertiaryContainer,
        ]) {
          expect(HSLColor.fromColor(color).hue, closeTo(accentHue, 20));
        }
      },
    );
  }

  group('Theme contrast — pills / large text (AA: 3:1)', () {
    test('light theme: onPrimary vs primary passes large-text AA', () {
      final scheme = assistantLightTheme().colorScheme;
      expect(
        contrastRatio(scheme.onPrimary, scheme.primary),
        greaterThanOrEqualTo(3),
      );
    });

    test('dark theme: onPrimary vs primary passes large-text AA', () {
      final scheme = assistantDarkTheme().colorScheme;
      expect(
        contrastRatio(scheme.onPrimary, scheme.primary),
        greaterThanOrEqualTo(3),
      );
    });

    test('light theme: error text vs surface passes large-text AA', () {
      final scheme = assistantLightTheme().colorScheme;
      expect(
        contrastRatio(scheme.error, scheme.surface),
        greaterThanOrEqualTo(3),
      );
    });

    test('dark theme: tertiary text vs surface passes large-text AA', () {
      final scheme = assistantDarkTheme().colorScheme;
      expect(
        contrastRatio(scheme.tertiary, scheme.surface),
        greaterThanOrEqualTo(3),
      );
    });
  });
}
