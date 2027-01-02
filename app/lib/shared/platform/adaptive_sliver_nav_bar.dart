import 'package:cupertino_ui/cupertino_ui.dart';
import 'package:material_ui/material_ui.dart';

import '../../features/chat/conversation_list.dart';
import 'platform.dart';

/// Sliver navigation bar that renders [CupertinoSliverNavigationBar] (with
/// large title) on Apple touch platforms and [SliverAppBar] on Material /
/// macOS targets.
///
/// Use this widget inside a [CustomScrollView] for list-style screens that
/// want the iOS large-title-collapses-on-scroll pattern. On Material the
/// equivalent is a [SliverAppBar.large] which provides similar behaviour.
///
/// On iOS 26 the underlying Cupertino sliver will be swapped for an
/// `adaptive_platform_ui` UIKit-embedded native nav bar in a later phase;
/// the wrapper API stays unchanged.
class AdaptiveSliverNavBar extends StatelessWidget {
  const AdaptiveSliverNavBar({
    super.key,
    required this.title,
    this.actions,
    this.create,
    this.leading,
    this.previousPageTitle,
  });

  final String title;
  final List<Widget>? actions;
  final ({String label, VoidCallback onPressed})? create;
  final Widget? leading;
  final String? previousPageTitle;

  @override
  Widget build(BuildContext context) {
    final buttons = [
      ...?actions,
      if (create case final action?)
        Tooltip(
          message: action.label,
          child: isAppleTouch
              ? CupertinoButton(
                  padding: EdgeInsets.zero,
                  onPressed: action.onPressed,
                  child: const Icon(CupertinoIcons.add),
                )
              : IconButton(
                  icon: const Icon(Icons.add),
                  onPressed: action.onPressed,
                ),
        ),
    ];
    if (isAppleTouch) {
      return CupertinoSliverNavigationBar(
        largeTitle: Text(title),
        leading: leading,
        previousPageTitle: previousPageTitle,
        trailing: buttons.isNotEmpty
            ? Row(mainAxisSize: MainAxisSize.min, children: buttons)
            : null,
      );
    }
    return SliverAppBar.large(
      title: Text(title),
      leading:
          leading ??
          (ModalRoute.of(context)?.canPop == true
              ? null
              : ConversationSidebarScope.menuButton(context)),
      actions: buttons,
    );
  }
}
