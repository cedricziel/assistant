import 'package:material_ui/material_ui.dart';

import 'assistant_colors.dart';
import 'assistant_spacing.dart';
import 'assistant_typography.dart';

/// Build the light `ThemeData` for the assistant app.
///
/// Uses `ColorScheme.fromSeed` with explicit overrides for the secondary
/// and tertiary accent roles, and success-green tertiary containers. Typography is applied via [AssistantTypography].
ThemeData assistantLightTheme() => _build(Brightness.light);

/// Build the dark `ThemeData` for the assistant app.
ThemeData assistantDarkTheme() => _build(Brightness.dark);

ThemeData _build(Brightness brightness) {
  // Without this, the tertiary containers keep the purple derived from `brand`.
  final success = ColorScheme.fromSeed(
    seedColor: AssistantColors.accentTertiary,
    brightness: brightness,
  );
  final dark = brightness == Brightness.dark;
  final scheme =
      ColorScheme.fromSeed(
        seedColor: AssistantColors.brand,
        brightness: brightness,
      ).copyWith(
        surface: dark ? const Color(0xff19191a) : const Color(0xffffffff),
        surfaceContainerLowest: dark
            ? const Color(0xff242425)
            : const Color(0xffffffff),
        surfaceContainerLow: dark
            ? const Color(0xff141415)
            : const Color(0xfff7f7f8),
        surfaceContainer: dark
            ? const Color(0xff252527)
            : const Color(0xfff3f3f4),
        surfaceContainerHigh: dark
            ? const Color(0xff2e2e30)
            : const Color(0xffededee),
        surfaceContainerHighest: dark
            ? const Color(0xff303032)
            : const Color(0xfff4f4f5),
        onSurface: dark ? const Color(0xfff4f4f5) : const Color(0xff1a1a1d),
        onSurfaceVariant: dark
            ? const Color(0xffb5b5bb)
            : const Color(0xff64646c),
        outlineVariant: dark
            ? const Color(0xff404043)
            : const Color(0xffdedee1),
        primary: dark ? const Color(0xffeeeeef) : const Color(0xff242426),
        onPrimary: dark ? const Color(0xff202022) : const Color(0xffffffff),
        secondaryContainer: dark
            ? const Color(0xff303032)
            : const Color(0xffe9e9eb),
        onSecondaryContainer: dark
            ? const Color(0xfffafafa)
            : const Color(0xff19191b),
        surfaceTint: Colors.transparent,
        secondary: AssistantColors.accentSecondary,
        tertiary: AssistantColors.accentTertiary,
        tertiaryContainer: success.primaryContainer,
        onTertiaryContainer: success.onPrimaryContainer,
      );

  final text = AssistantTypography.material(brightness: brightness);
  final icons = IconThemeData(size: 20, color: scheme.onSurfaceVariant);
  return ThemeData(
    useMaterial3: true,
    colorScheme: scheme,
    brightness: brightness,
    textTheme: text,
    splashFactory: NoSplash.splashFactory,
    dividerTheme: DividerThemeData(
      color: scheme.outlineVariant.withValues(alpha: .6),
      thickness: 1,
    ),
    appBarTheme: AppBarThemeData(
      centerTitle: false,
      elevation: 0,
      scrolledUnderElevation: 0,
      backgroundColor: scheme.surface,
      iconTheme: icons,
      actionsIconTheme: icons,
      titleTextStyle: text.titleMedium?.copyWith(
        color: scheme.onSurface,
        letterSpacing: -.3,
        fontWeight: FontWeight.w500,
      ),
    ),
    menuTheme: MenuThemeData(
      style: MenuStyle(
        backgroundColor: WidgetStatePropertyAll(scheme.surfaceContainerLowest),
        elevation: const WidgetStatePropertyAll(4),
        shadowColor: WidgetStatePropertyAll(
          scheme.shadow.withValues(alpha: .25),
        ),
        padding: const WidgetStatePropertyAll(EdgeInsets.all(5)),
        shape: WidgetStatePropertyAll(
          RoundedRectangleBorder(
            borderRadius: BorderRadius.circular(AssistantRadius.md),
            side: BorderSide(color: scheme.outlineVariant),
          ),
        ),
      ),
    ),
    menuButtonTheme: MenuButtonThemeData(
      style: ButtonStyle(
        textStyle: WidgetStatePropertyAll(text.labelLarge),
        minimumSize: const WidgetStatePropertyAll(Size(196, 40)),
        iconSize: const WidgetStatePropertyAll(18),
        iconColor: WidgetStatePropertyAll(scheme.onSurfaceVariant),
        shape: WidgetStatePropertyAll(
          RoundedRectangleBorder(
            borderRadius: BorderRadius.circular(AssistantRadius.sm),
          ),
        ),
      ),
    ),
  );
}

InputDecorationThemeData searchDecorationTheme(ThemeData base) {
  final colors = base.colorScheme;
  final searchBorder = OutlineInputBorder(
    borderRadius: BorderRadius.circular(AssistantRadius.sm),
    borderSide: BorderSide(color: colors.outlineVariant.withValues(alpha: .75)),
  );
  return InputDecorationThemeData(
    isDense: true,
    filled: true,
    fillColor: colors.surfaceContainerLowest,
    hintStyle: base.textTheme.labelLarge?.copyWith(
      fontWeight: FontWeight.w400,
      color: colors.onSurfaceVariant,
      letterSpacing: 0,
    ),
    enabledBorder: searchBorder,
    focusedBorder: searchBorder.copyWith(
      borderSide: BorderSide(color: colors.outline),
    ),
    contentPadding: const EdgeInsets.symmetric(vertical: 10, horizontal: 12),
    prefixIconConstraints: const BoxConstraints(minWidth: 36, minHeight: 36),
  );
}

ThemeData conversationSidebarTheme(ThemeData base) {
  final colors = base.colorScheme;
  return base.copyWith(
    iconButtonTheme: IconButtonThemeData(
      style: IconButton.styleFrom(
        foregroundColor: colors.onSurfaceVariant,
        iconSize: 19,
      ),
    ),
    inputDecorationTheme: searchDecorationTheme(base),
    textTheme: base.textTheme.copyWith(
      titleMedium: base.textTheme.titleMedium?.copyWith(
        fontSize: 14,
        letterSpacing: -.2,
      ),
    ),
    listTileTheme: ListTileThemeData(
      dense: true,
      minTileHeight: 40,
      shape: RoundedRectangleBorder(
        borderRadius: BorderRadius.circular(AssistantRadius.sm),
      ),
      contentPadding: const EdgeInsets.symmetric(horizontal: 10),
      titleTextStyle: base.textTheme.labelLarge?.copyWith(
        fontWeight: FontWeight.w400,
        color: colors.onSurface,
        letterSpacing: -.1,
      ),
      subtitleTextStyle: base.textTheme.bodySmall?.copyWith(
        color: colors.onSurfaceVariant,
        letterSpacing: 0,
      ),
      visualDensity: const VisualDensity(vertical: -2),
      minVerticalPadding: 6,
    ),
  );
}
