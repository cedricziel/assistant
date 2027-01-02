import 'package:cupertino_sidebar/cupertino_sidebar.dart';
import 'package:cupertino_ui/cupertino_ui.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';
import 'package:material_ui/material_ui.dart';

import '../../features/spaces/space_provider.dart';
import '../../router/app_router.dart';
import '../edge_swipe_sidebar_toggle.dart';
import 'nav_destinations.dart';
import 'nav_logout.dart';
import 'apple_more.dart';
import 'shell_content.dart';
import 'sidebar_collapsed_provider.dart';

/// Wide Apple layout: a [CupertinoSidebar] beside the routed page.
class AppleWideLayout extends ConsumerWidget {
  const AppleWideLayout({super.key, required this.child});

  final Widget child;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final collapsed = ref.watch(sidebarCollapsedProvider).value ?? false;
    final appleSelected = appleSidebarSelectedIndex(
      GoRouterState.of(context).uri.toString(),
    );
    final toggle = CupertinoButton(
      padding: EdgeInsets.zero,
      onPressed: () => ref.read(sidebarCollapsedProvider.notifier).toggle(),
      child: Icon(
        CupertinoIcons.sidebar_left,
        semanticLabel: collapsed ? 'Expand sidebar' : 'Collapse sidebar',
      ),
    );
    return Scaffold(
      body: SafeArea(
        child: Row(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            if (collapsed) toggle,
            CupertinoSidebarCollapsible(
              isExpanded: !collapsed,
              child: SizedBox(
                width: 320,
                child: Column(
                  children: [
                    Row(
                      children: [
                        toggle,
                        if (!ref.watch(onlyDefaultSpaceProvider))
                          Expanded(
                            child: CupertinoButton(
                              padding: const EdgeInsets.symmetric(
                                horizontal: 12,
                              ),
                              onPressed: () => context.push<void>(
                                AppRoutes.spaceSelector,
                                extra: true,
                              ),
                              child: Row(
                                children: [
                                  Expanded(
                                    child: Text(
                                      ref
                                              .watch(spaceSelectionProvider)
                                              .spaceName ??
                                          'Spaces',
                                      maxLines: 1,
                                      overflow: TextOverflow.ellipsis,
                                    ),
                                  ),
                                  const Icon(
                                    CupertinoIcons.arrow_2_squarepath,
                                    size: 20,
                                  ),
                                ],
                              ),
                            ),
                          ),
                      ],
                    ),
                    Expanded(
                      child: CupertinoSidebar(
                        selectedIndex: appleSelected,
                        onDestinationSelected: (i) =>
                            context.go(appleSidebarDestinations[i].path),
                        children: [
                          for (final d in iosTabDestinations) _destination(d),
                          SidebarSection(
                            label: const Text('More'),
                            children: [
                              for (final d in overflowDestinations)
                                _destination(d),
                            ],
                          ),
                          _destination(settingsDestination),
                        ],
                      ),
                    ),
                    CupertinoButton(
                      key: const Key('cupertino-logout'),
                      onPressed: () => logoutAndShowLogin(context),
                      child: const Text('Log out'),
                    ),
                  ],
                ),
              ),
            ),
            Expanded(
              child: EdgeSwipeSidebarToggle(child: ShellContent(child: child)),
            ),
          ],
        ),
      ),
    );
  }

  SidebarDestination _destination(NavDest d) => SidebarDestination(
    icon: Icon(d.icon),
    label: Flexible(child: Text(d.label)),
  );
}

/// Compact Apple layout: a [CupertinoTabBar] with a More page.
class AppleCompactLayout extends StatelessWidget {
  const AppleCompactLayout({super.key, required this.child});

  final Widget child;

  @override
  Widget build(BuildContext context) {
    final iconsOnly = MediaQuery.textScalerOf(context).scale(12) > 15;
    Widget tabIcon(IconData icon, String name) =>
        iconsOnly ? Semantics(label: name, child: Icon(icon)) : Icon(icon);
    final selected = iosMobileSelectedIndex(
      GoRouterState.of(context).uri.toString(),
    );
    return Scaffold(
      body: ShellContent(child: child),
      bottomNavigationBar: CupertinoTabBar(
        currentIndex: selected,
        onTap: (i) {
          if (i == iosTabDestinations.length) {
            openAppleMore(context);
          } else {
            context.go(iosTabDestinations[i].path);
          }
        },
        items: [
          for (final d in iosTabDestinations)
            BottomNavigationBarItem(
              icon: tabIcon(d.icon, d.label),
              activeIcon: tabIcon(d.selectedIcon, d.label),
              label: iconsOnly ? null : d.label,
            ),
          BottomNavigationBarItem(
            icon: tabIcon(CupertinoIcons.ellipsis, 'More'),
            label: iconsOnly ? null : 'More',
          ),
        ],
      ),
    );
  }
}
