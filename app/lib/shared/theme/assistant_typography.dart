import 'package:material_ui/material_ui.dart';
import 'package:google_fonts/google_fonts.dart';

abstract class AssistantTypography {
  /// Default UI family name applied to the `TextTheme`.
  static const String fontFamily = 'Geist';

  /// Monospace family name applied to inline code, attribute keys, log lines.
  static const String monoFontFamily = 'JetBrainsMono';

  /// Build a `TextTheme` rooted in the [fontFamily] family.
  static TextTheme material({Brightness brightness = Brightness.light}) {
    final base = ThemeData(brightness: brightness).textTheme;
    final text = base.apply(fontFamily: fontFamily);
    return text.copyWith(
      headlineMedium: text.headlineMedium?.copyWith(
        fontSize: 30,
        height: 1.2,
        fontWeight: FontWeight.w500,
        letterSpacing: -1,
      ),
      headlineSmall: text.headlineSmall?.copyWith(
        fontSize: 24,
        height: 1.25,
        fontWeight: FontWeight.w500,
        letterSpacing: -.7,
      ),
      titleMedium: text.titleMedium?.copyWith(
        fontSize: 15,
        height: 1.4,
        fontWeight: FontWeight.w600,
        letterSpacing: -.25,
      ),
      bodyLarge: text.bodyLarge?.copyWith(
        fontSize: 15,
        height: 1.5,
        letterSpacing: -.1,
      ),
      bodyMedium: text.bodyMedium?.copyWith(
        fontSize: 14,
        height: 1.45,
        letterSpacing: -.1,
      ),
      bodySmall: text.bodySmall?.copyWith(
        fontSize: 12,
        height: 1.4,
        letterSpacing: 0,
      ),
      labelLarge: text.labelLarge?.copyWith(
        fontSize: 13,
        height: 1.4,
        fontWeight: FontWeight.w500,
        letterSpacing: -.1,
      ),
    );
  }

  /// Monospace style for code surfaces.
  static TextStyle get mono =>
      const TextStyle(fontFamily: monoFontFamily, fontSize: 12);

  /// Monospace style for editing code. It loads the font itself, because the
  /// web renderer has no system monospace to fall back on.
  static TextStyle get codeEditor => GoogleFonts.jetBrainsMono(fontSize: 13);

  static Future<void> preloadFonts() async {
    await GoogleFonts.pendingFonts([GoogleFonts.jetBrainsMono()]);
  }
}
