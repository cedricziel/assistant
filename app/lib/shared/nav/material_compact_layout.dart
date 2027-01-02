import 'package:material_ui/material_ui.dart';

import '../../features/chat/conversation_list.dart';
import '../theme/assistant_spacing.dart';
import 'material_wide_layout.dart';
import 'shell_content.dart';

class MaterialCompactLayout extends StatelessWidget {
  const MaterialCompactLayout({super.key, required this.child});

  final Widget child;

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      drawer: Drawer(
        width: AssistantLayout.sidebar,
        child: SafeArea(
          child: Builder(
            builder: (context) => MaterialConversationSidebar(
              closeDrawer: Scaffold.of(context).closeDrawer,
            ),
          ),
        ),
      ),
      body: Builder(
        builder: (context) => ConversationSidebarScope(
          visible: false,
          openDrawer: Scaffold.of(context).openDrawer,
          child: ShellContent(child: child),
        ),
      ),
    );
  }
}
