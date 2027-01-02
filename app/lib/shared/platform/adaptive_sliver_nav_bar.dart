import 'package:cupertino_ui/cupertino_ui.dart';
import 'package:material_ui/material_ui.dart';

import '../../features/chat/conversation_list.dart';
import 'platform.dart';

/// Collapsing Apple large title or a pinned Material toolbar.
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
    return SliverAppBar(
      pinned: true,
      centerTitle: false,
      title: Text(
        title,
        maxLines: 1,
        overflow: TextOverflow.ellipsis,
        style: Theme.of(context).textTheme.titleLarge
            ?.copyWith(fontWeight: FontWeight.w600),
      ),

      leading:
          leading ??
          (ModalRoute.of(context)?.canPop == true
              ? null
              : ConversationSidebarScope.menuButton(context)),
      actions: buttons,
    );
  }
}
