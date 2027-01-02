import 'package:material_ui/material_ui.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:go_router/go_router.dart';

import 'package:assistant_app/features/pwa/pwa_provider.dart';
import 'package:assistant_app/shared/nav_shell.dart';
import 'package:assistant_app/shared/platform/adaptive_sliver_nav_bar.dart';

class _FakePwaNotifier extends PwaInstallNotifier {
  @override
  bool build() => false;
}

Widget _buildNavShell({required String initialLocation}) {
  final router = GoRouter(
    initialLocation: initialLocation,
    routes: [
      ShellRoute(
        builder: (ctx, state, child) => NavShell(child: child),
        routes: [
          GoRoute(
            path: '/chat',
            builder: (_, _) => const Scaffold(body: Text('Chat page')),
          ),
          GoRoute(
            path: '/contexts',
            builder: (_, _) => const Scaffold(
              body: CustomScrollView(
                slivers: [AdaptiveSliverNavBar(title: 'Personas content')],
              ),
            ),
          ),
          GoRoute(
            path: '/skills',
            builder: (_, _) => const Scaffold(
              body: CustomScrollView(
                slivers: [AdaptiveSliverNavBar(title: 'Skills content')],
              ),
            ),
          ),
          GoRoute(
            path: '/workflows',
            builder: (_, _) => const Scaffold(body: Text('Workflows content')),
          ),
          GoRoute(
            path: '/webhooks',
            builder: (_, _) => const Scaffold(
              body: CustomScrollView(
                slivers: [AdaptiveSliverNavBar(title: 'Webhooks content')],
              ),
            ),
          ),
          GoRoute(
            path: '/agents',
            builder: (_, _) => const Scaffold(body: Text('Agents content')),
          ),
          GoRoute(
            path: '/settings',
            builder: (_, _) => const Scaffold(body: Text('Settings content')),
          ),
        ],
      ),
    ],
  );
  return ProviderScope(
    overrides: [pwaInstallProvider.overrideWith(_FakePwaNotifier.new)],
    child: MaterialApp.router(routerConfig: router),
  );
}

void main() {
  for (final path in ['/skills', '/webhooks', '/contexts']) {
    testWidgets('mobile drawer opens from $path', (tester) async {
      tester.view.physicalSize = const Size(375, 800);
      tester.view.devicePixelRatio = 1;
      addTearDown(tester.view.reset);
      await tester.pumpWidget(_buildNavShell(initialLocation: path));
      await tester.pumpAndSettle();
      expect(find.byType(NavigationBar), findsNothing);
      await tester.tap(find.byTooltip('Open conversations'));
      await tester.pumpAndSettle();
      expect(find.text('Conversations'), findsOneWidget);
      expect(find.byTooltip('User menu'), findsOneWidget);
    });
  }

  group('NavShell — desktop (>=768px)', () {
    testWidgets('5.4 sidebar shows conversations, account and toggle', (
      tester,
    ) async {
      tester.view.physicalSize = const Size(1280, 900);
      tester.view.devicePixelRatio = 1.0;
      addTearDown(tester.view.reset);

      await tester.pumpWidget(_buildNavShell(initialLocation: '/chat'));
      await tester.pumpAndSettle();

      for (final label in ['Conversations', 'Account']) {
        expect(find.text(label), findsOneWidget);
      }
      expect(find.text('Settings'), findsNothing);
      expect(find.text('Automations'), findsNothing);

      // A toggle button to collapse the sidebar must be present
      expect(
        find.byTooltip('Collapse sidebar'),
        findsOneWidget,
        reason: 'Collapse toggle should be visible when sidebar is expanded',
      );
    });

    testWidgets('5.5 tapping toggle collapses sidebar to icon-only mode', (
      tester,
    ) async {
      tester.view.physicalSize = const Size(1280, 900);
      tester.view.devicePixelRatio = 1.0;
      addTearDown(tester.view.reset);

      await tester.pumpWidget(_buildNavShell(initialLocation: '/chat'));
      await tester.pumpAndSettle();

      // Sidebar starts expanded — labels visible
      expect(find.text('Conversations'), findsOneWidget);
      expect(find.text('Skills'), findsNothing);

      // Collapse
      await tester.tap(find.byTooltip('Collapse sidebar'));
      await tester.pumpAndSettle();

      // After collapse, the expand toggle should appear
      expect(
        find.byTooltip('Expand sidebar'),
        findsOneWidget,
        reason: 'Expand toggle should be visible when sidebar is collapsed',
      );

      // Labels should be hidden in collapsed mode — only tooltips remain
      // (text labels are not rendered, icons are shown with tooltips)
      expect(
        find.text('Conversations'),
        findsNothing,
        reason: 'Destination labels should be hidden when collapsed',
      );
    });

    testWidgets('5.6 navigation works in collapsed sidebar mode', (
      tester,
    ) async {
      tester.view.physicalSize = const Size(1280, 900);
      tester.view.devicePixelRatio = 1.0;
      addTearDown(tester.view.reset);

      await tester.pumpWidget(_buildNavShell(initialLocation: '/chat'));
      await tester.pumpAndSettle();

      // Collapse the sidebar
      await tester.tap(find.byTooltip('Collapse sidebar'));
      await tester.pumpAndSettle();

      await tester.tap(find.byTooltip('User menu'));
      await tester.pumpAndSettle();
      await tester.tap(find.text('Skills'));
      await tester.pumpAndSettle();

      // Should navigate to skills content
      expect(
        find.byWidgetPredicate(
          (w) => w is AdaptiveSliverNavBar && w.title == 'Skills content',
        ),
        findsOneWidget,
      );
    });

    testWidgets('5.7 tapping toggle again expands sidebar back', (
      tester,
    ) async {
      tester.view.physicalSize = const Size(1280, 900);
      tester.view.devicePixelRatio = 1.0;
      addTearDown(tester.view.reset);

      await tester.pumpWidget(_buildNavShell(initialLocation: '/chat'));
      await tester.pumpAndSettle();

      // Collapse
      await tester.tap(find.byTooltip('Collapse sidebar'));
      await tester.pumpAndSettle();

      // Expand
      await tester.tap(find.byTooltip('Expand sidebar'));
      await tester.pumpAndSettle();

      // Labels should be visible again
      expect(find.text('Conversations'), findsOneWidget);
      expect(find.text('Skills'), findsNothing);
      expect(
        find.byTooltip('Collapse sidebar'),
        findsOneWidget,
        reason: 'Collapse toggle should reappear after expanding',
      );
    });

    // 5.8 — every platform: Contexts AND Logout button visible.
    //
    // kIsWeb is a compile-time constant; in tests it is always false (non-web).
    // Pre-#688 the logout button was gated `if (kIsWeb)` and therefore absent
    // on native — that gate is now gone. Both Contexts and Logout coexist.
    testWidgets('5.8 desktop shows both Contexts and Logout button', (
      tester,
    ) async {
      tester.view.physicalSize = const Size(1024, 768);
      tester.view.devicePixelRatio = 1.0;
      addTearDown(tester.view.reset);

      await tester.pumpWidget(_buildNavShell(initialLocation: '/chat'));
      await tester.pumpAndSettle();

      await tester.tap(find.byTooltip('User menu'));
      await tester.pumpAndSettle();
      for (final label in [
        'Contexts',
        'Log out',
        'Settings',
        'Personas',
        'Webhooks',
        'Agents',
      ]) {
        expect(find.text(label), findsOneWidget);
      }
    });
  });
  group('NavShell — Breakpoints.wide boundary', () {
    testWidgets('767 px keeps navigation in the drawer', (tester) async {
      tester.view.physicalSize = const Size(767, 900);
      tester.view.devicePixelRatio = 1.0;
      addTearDown(tester.view.reset);

      await tester.pumpWidget(_buildNavShell(initialLocation: '/chat'));
      await tester.pumpAndSettle();

      expect(find.byType(NavigationBar), findsNothing);
      expect(
        tester.state<ScaffoldState>(find.byType(Scaffold).first).hasDrawer,
        isTrue,
      );
      expect(find.byTooltip('Collapse sidebar'), findsNothing);
    });

    testWidgets('768 px shows the sidebar', (tester) async {
      tester.view.physicalSize = const Size(768, 900);
      tester.view.devicePixelRatio = 1.0;
      addTearDown(tester.view.reset);

      await tester.pumpWidget(_buildNavShell(initialLocation: '/chat'));
      await tester.pumpAndSettle();

      expect(find.byType(NavigationBar), findsNothing);
      expect(find.byTooltip('Collapse sidebar'), findsOneWidget);
    });
  });
}
