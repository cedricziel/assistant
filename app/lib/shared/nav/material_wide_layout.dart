import 'package:flutter/foundation.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';
import 'package:material_ui/material_ui.dart';

import '../../features/account/account_provider.dart';
import '../../features/chat/conversation_list.dart';
import '../../features/pwa/pwa_provider.dart';
import '../edge_swipe_sidebar_toggle.dart';
import '../space_switcher.dart';
import '../theme/assistant_spacing.dart';
import '../theme/assistant_theme.dart';
import 'install_prompts.dart';
import 'nav_destinations.dart';
import 'nav_logout.dart';
import 'shell_content.dart';
import 'sidebar_collapsed_provider.dart';

const Duration _kSidebarAnimDuration = Duration(milliseconds: 200);

/// Wide-screen Material layout: a collapsible sidebar beside the routed page.
class MaterialWideLayout extends ConsumerWidget {
  const MaterialWideLayout({super.key, required this.child});

  final Widget child;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final collapsed = ref.watch(sidebarCollapsedProvider).value ?? false;
    final toggle = IconButton(
      icon: Icon(collapsed ? Icons.menu : Icons.menu_open),
      tooltip: collapsed ? 'Expand sidebar' : 'Collapse sidebar',
      onPressed: () => ref.read(sidebarCollapsedProvider.notifier).toggle(),
    );

    return Scaffold(
      body: SafeArea(
        child: Row(
          children: [
            AnimatedContainer(
              duration: _kSidebarAnimDuration,
              curve: Curves.easeInOut,
              width: collapsed ? AssistantLayout.rail : AssistantLayout.sidebar,
              clipBehavior: Clip.hardEdge,
              decoration: const BoxDecoration(),
              // OverflowBox bypasses parent constraints so ListTile
              // always receives the target width, not an intermediate
              // animation value. The AnimatedContainer clips the overflow.
              child: OverflowBox(
                maxWidth: collapsed
                    ? AssistantLayout.rail
                    : AssistantLayout.sidebar,
                minWidth: collapsed
                    ? AssistantLayout.rail
                    : AssistantLayout.sidebar,
                alignment: Alignment.topCenter,
                child: MaterialConversationSidebar(
                  collapsed: collapsed,
                  toggle: toggle,
                ),
              ),
            ),
            const VerticalDivider(width: 1, thickness: 1),
            Expanded(
              child: EdgeSwipeSidebarToggle(
                child: ConversationSidebarScope(
                  visible: !collapsed,
                  child: ShellContent(child: child),
                ),
              ),
            ),
          ],
        ),
      ),
    );
  }
}

class MaterialConversationSidebar extends StatelessWidget {
  const MaterialConversationSidebar({
    super.key,
    this.collapsed = false,
    this.toggle,
    this.closeDrawer,
  });
  final bool collapsed;
  final Widget? toggle;
  final VoidCallback? closeDrawer;

  @override
  Widget build(BuildContext context) {
    final route = GoRouterState.of(context);
    final location = route.uri.path;
    final chat = route.uri.pathSegments.firstOrNull == 'chat';
    final selectedId = chat ? route.pathParameters['id'] : null;
    final theme = conversationSidebarTheme(Theme.of(context));
    return Theme(
      data: theme,
      child: ListTileTheme(
        data: closeDrawer == null
            ? theme.listTileTheme
            : theme.listTileTheme.copyWith(minTileHeight: 48),
        child: Material(
          color: theme.colorScheme.surfaceContainerLow,
          child: Column(
            children: [
              if (collapsed) ...[
                ?toggle,
                const Spacer(),
              ] else
                Expanded(
                  child: LayoutBuilder(
                    builder: (context, constraints) => SingleChildScrollView(
                      child: SizedBox(
                        height: constraints.maxHeight.clamp(
                          280.0,
                          double.infinity,
                        ),
                        child: Padding(
                          padding: const EdgeInsets.symmetric(horizontal: 8),
                          child: ConversationListPane(
                            selectedId: selectedId,
                            onConversationSelected: closeDrawer,
                            headerAction: chat
                                ? toggle
                                : Row(
                                    mainAxisSize: MainAxisSize.min,
                                    children: [
                                      ?toggle,
                                      NewChatButton(onCreated: closeDrawer),
                                    ],
                                  ),
                          ),
                        ),
                      ),
                    ),
                  ),
                ),
              const Divider(height: 1, indent: 12, endIndent: 12),
              _UserMenu(
                collapsed: collapsed,
                location: location,
                closeDrawer: closeDrawer,
              ),
            ],
          ),
        ),
      ),
    );
  }
}

class _UserMenu extends ConsumerWidget {
  const _UserMenu({
    required this.collapsed,
    required this.location,
    this.closeDrawer,
  });
  final VoidCallback? closeDrawer;

  final bool collapsed;
  final String location;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final theme = Theme.of(context);
    final user = ref.watch(accountProvider).asData?.value.user;
    final name = user?.name.trim() ?? '';
    final label = name.isEmpty ? 'Account' : name;
    final isInstallable = ref.watch(pwaInstallProvider);
    final isSafariInstallable = ref.watch(safariInstallProvider);
    return Padding(
      padding: const EdgeInsets.all(8),
      child: MenuAnchor(
        menuChildren: [
          SpaceSwitcher(onSelected: closeDrawer),
          for (final dest in [
            ...primaryDestinations.skip(1),
            ...overflowDestinations,
            if (!kIsWeb) contextsDestination,
            settingsDestination,
          ])
            MenuItemButton(
              leadingIcon: Icon(
                location.startsWith(dest.path) ? dest.selectedIcon : dest.icon,
              ),
              onPressed: () {
                closeDrawer?.call();
                context.go(dest.path);
              },
              child: Text(dest.label),
            ),
          if (isInstallable)
            MenuItemButton(
              leadingIcon: const Icon(Icons.install_mobile),
              onPressed: () => ref.read(pwaInstallProvider.notifier).install(),
              child: const Text('Install App'),
            ),
          if (isSafariInstallable)
            MenuItemButton(
              leadingIcon: const Icon(Icons.ios_share),
              onPressed: () => showSafariInstructions(context),
              child: const Text('Add to Home Screen'),
            ),
          const Divider(height: 1),
          MenuItemButton(
            leadingIcon: const Icon(Icons.logout),
            onPressed: () => logoutAndShowLogin(context),
            child: const Text('Log out'),
          ),
        ],
        builder: (context, controller, child) {
          void toggle() =>
              controller.isOpen ? controller.close() : controller.open();
          if (collapsed) {
            return IconButton(
              tooltip: name.isEmpty ? 'User menu' : 'User menu · $name',
              onPressed: toggle,
              icon: const Icon(Icons.account_circle_outlined),
            );
          }
          return Tooltip(
            message: 'User menu',
            child: ListTile(
              leading: name.isEmpty
                  ? const Icon(Icons.account_circle_outlined)
                  : CircleAvatar(
                      radius: 14,
                      backgroundColor: theme.colorScheme.primary,
                      foregroundColor: theme.colorScheme.onPrimary,
                      child: Text(
                        name
                            .split(RegExp(r'\s+'))
                            .take(2)
                            .map((part) => part.characters.first.toUpperCase())
                            .join(),
                        style: const TextStyle(
                          fontSize: 11,
                          fontWeight: FontWeight.w600,
                        ),
                      ),
                    ),
              title: Text(label, maxLines: 1, overflow: TextOverflow.ellipsis),
              trailing: const Icon(Icons.unfold_more, size: 18),
              onTap: toggle,
              dense: true,
              shape: RoundedRectangleBorder(
                borderRadius: BorderRadius.circular(8),
              ),
            ),
          );
        },
      ),
    );
  }
}
