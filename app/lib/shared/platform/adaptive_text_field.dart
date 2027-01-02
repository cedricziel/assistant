import 'package:cupertino_ui/cupertino_ui.dart';
import 'package:material_ui/material_ui.dart';

import '../theme/assistant_theme.dart';
import 'platform.dart';

/// Single-line text input that renders [CupertinoTextField] on Apple touch
/// platforms and Material [TextField] on Material / macOS targets.
///
/// API exposes the common subset of both: [controller], [placeholder],
/// [onChanged], [onSubmitted], [keyboardType], [obscureText], [autofocus],
/// and [textInputAction]. The Material path maps [placeholder] to
/// `InputDecoration.hintText`.
class AdaptiveTextField extends StatelessWidget {
  const AdaptiveTextField({
    super.key,
    this.controller,
    this.focusNode,
    this.placeholder,
    this.onChanged,
    this.onSubmitted,
    this.keyboardType,
    this.obscureText = false,
    this.autofocus = false,
    this.textInputAction,
    this.prefix,
    this.suffix,
    this.minLines,
    this.maxLines = 1,
    this.cursorColor,
    this.contentPadding,
    this.enabled,
    this.borderless = false,
    this.searchStyle = false,
  });

  final TextEditingController? controller;
  final FocusNode? focusNode;
  final String? placeholder;
  final ValueChanged<String>? onChanged;
  final ValueChanged<String>? onSubmitted;
  final TextInputType? keyboardType;
  final bool obscureText;
  final bool autofocus;
  final TextInputAction? textInputAction;

  /// Optional leading widget rendered inside the field. Maps to
  /// `CupertinoTextField.prefix` on iOS and `InputDecoration.prefixIcon`
  /// on Material. Commonly an [Icon] used for search affordances.
  final Widget? prefix;

  /// Optional trailing widget rendered inside the field. Maps to
  /// `CupertinoTextField.suffix` on iOS and `InputDecoration.suffixIcon` on
  /// Material. Commonly a clear button.
  final Widget? suffix;

  /// Multi-line support. `maxLines = 1` (the default) renders a single
  /// line; pass `null` for unbounded growth.
  final int? minLines;
  final int? maxLines;

  /// Caret colour. Maps directly on both platforms.
  final Color? cursorColor;

  /// Inner padding. Maps to `CupertinoTextField.padding` on iOS and to
  /// `InputDecoration.contentPadding` on Material.
  final EdgeInsetsGeometry? contentPadding;

  /// Whether the field accepts input. `null` (the default) means enabled.
  final bool? enabled;
  final bool borderless;
  final bool searchStyle;

  @override
  Widget build(BuildContext context) {
    if (isAppleTouch) {
      final field = borderless
          ? CupertinoTextField.borderless
          : CupertinoTextField.new;
      return field(
        controller: controller,
        focusNode: focusNode,
        placeholder: placeholder,
        onChanged: onChanged,
        onSubmitted: onSubmitted,
        keyboardType: keyboardType,
        obscureText: obscureText,
        autofocus: autofocus,
        textInputAction: textInputAction,
        prefix: prefix,
        suffix: suffix,
        minLines: minLines,
        maxLines: maxLines,
        cursorColor: cursorColor,
        enabled: enabled ?? true,
        padding:
            contentPadding ??
            const EdgeInsets.symmetric(horizontal: 6, vertical: 7),
      );
    }
    final input = TextField(
      controller: controller,
      focusNode: focusNode,
      decoration:
          (placeholder != null ||
              prefix != null ||
              suffix != null ||
              contentPadding != null)
          ? InputDecoration(
              border: borderless ? InputBorder.none : null,
              hintText: placeholder,
              prefixIcon: prefix,
              suffixIcon: suffix,
              contentPadding: contentPadding,
            )
          : null,
      onChanged: onChanged,
      onSubmitted: onSubmitted,
      keyboardType: keyboardType,
      obscureText: obscureText,
      autofocus: autofocus,
      textInputAction: textInputAction,
      minLines: minLines,
      maxLines: maxLines,
      cursorColor: cursorColor,
      enabled: enabled,
    );
    if (!searchStyle) return input;
    final theme = Theme.of(context);
    return Theme(
      data: theme.copyWith(inputDecorationTheme: searchDecorationTheme(theme)),
      child: input,
    );
  }
}
