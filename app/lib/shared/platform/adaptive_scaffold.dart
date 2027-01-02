import 'package:cupertino_ui/cupertino_ui.dart';
import 'package:material_ui/material_ui.dart';

import '../theme/assistant_spacing.dart';
import 'platform.dart';

class PageColumn extends StatelessWidget {
  const PageColumn({
    super.key,
    required this.child,
    this.maxWidth = AssistantLayout.page,
  });

  const PageColumn.form({super.key, required this.child})
    : maxWidth = AssistantLayout.form;

  final Widget child;
  final double maxWidth;

  @override
  Widget build(BuildContext context) => Align(
    alignment: Alignment.topCenter,
    child: ConstrainedBox(
      constraints: BoxConstraints(maxWidth: maxWidth),
      child: child,
    ),
  );
}

/// Scaffold that renders [CupertinoPageScaffold] on Apple touch platforms
/// and [Scaffold] on Material platforms.
///
/// Pass [navigationBar] for the Cupertino path and [appBar] for the
/// Material path. When using [AdaptiveNavBar], it implements
/// [ObstructingPreferredSizeWidget] and can serve as both.
class AdaptiveScaffold extends StatelessWidget {
  const AdaptiveScaffold({
    super.key,
    this.navigationBar,
    this.appBar,
    required this.body,
    this.floatingActionButton,
  });

  /// Navigation bar for the Cupertino path.
  final ObstructingPreferredSizeWidget? navigationBar;

  /// App bar for the Material path.
  final PreferredSizeWidget? appBar;

  /// The primary content of the scaffold.
  final Widget body;

  /// Floating action button (Material only).
  final Widget? floatingActionButton;

  @override
  Widget build(BuildContext context) {
    final content = PageColumn(child: body);
    if (isAppleTouch) {
      if (navigationBar != null) {
        return CupertinoPageScaffold(
          navigationBar: navigationBar!,
          child: content,
        );
      }
      return CupertinoPageScaffold(child: content);
    }
    return Scaffold(
      appBar: appBar,
      body: content,
      floatingActionButton: floatingActionButton,
    );
  }
}
