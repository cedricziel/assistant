import 'package:material_ui/material_ui.dart';

/// Announces to the page headers below it that the shell draws a control
/// over their first [width] logical pixels.
class HeaderInsetScope extends InheritedWidget {
  const HeaderInsetScope({
    super.key,
    required this.width,
    required super.child,
  });

  final double width;

  @override
  bool updateShouldNotify(HeaderInsetScope oldWidget) =>
      width != oldWidget.width;
}

/// Keeps the content of the app bar in [child] clear of the control announced
/// by the enclosing [HeaderInsetScope]; without one, [child] is unchanged.
///
/// An app bar insets its content, not its background, by the ambient left
/// padding. Only headers get the padding: list tiles and safe areas in the
/// page body would apply it too.
class HeaderInset extends StatelessWidget {
  const HeaderInset({super.key, required this.child});

  final Widget child;

  @override
  Widget build(BuildContext context) {
    final inset =
        context.dependOnInheritedWidgetOfExactType<HeaderInsetScope>()?.width ??
        0;
    final media = MediaQuery.of(context);
    return MediaQuery(
      data: media.copyWith(
        padding: media.padding.copyWith(left: media.padding.left + inset),
      ),
      child: child,
    );
  }
}
