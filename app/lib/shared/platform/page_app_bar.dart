import 'package:material_ui/material_ui.dart';

import '../nav/header_inset.dart';

/// The [AppBar] of a routed page. Use it instead of a plain [AppBar], which
/// the navigation toggle of the wide layout would cover.
class PageAppBar extends StatelessWidget implements PreferredSizeWidget {
  const PageAppBar({
    super.key,
    required this.title,
    this.leading,
    this.actions,
    this.bottom,
  });

  final Widget title;
  final Widget? leading;
  final List<Widget>? actions;
  final PreferredSizeWidget? bottom;

  @override
  Size get preferredSize =>
      Size.fromHeight(kToolbarHeight + (bottom?.preferredSize.height ?? 0));

  @override
  Widget build(BuildContext context) => HeaderInset(
    child: AppBar(
      title: title,
      leading: leading,
      actions: actions,
      bottom: bottom,
    ),
  );
}
