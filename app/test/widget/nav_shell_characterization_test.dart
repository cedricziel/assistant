import 'package:assistant_api/assistant_api.dart' show UserDetail;
import 'package:assistant_app/features/account/account_provider.dart';
import 'package:assistant_app/features/pwa/pwa_provider.dart';
import 'package:assistant_app/shared/nav_shell.dart';
import 'package:assistant_app/shared/platform/adaptive_app.dart';
import 'package:cupertino_sidebar/cupertino_sidebar.dart';
import 'package:cupertino_ui/cupertino_ui.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:go_router/go_router.dart';
import 'package:material_ui/material_ui.dart';

/// Pins NavShell's destination selection, overflow sheets and install prompts
/// across the Material and Apple layouts so the widget can be split without
/// visual or behavioural change.

class _PwaNotifier extends PwaInstallNotifier {
  _PwaNotifier(this._installable);
  final bool _installable;

  @override
  bool build() => _installable;
}

class _Account extends AccountNotifier {
  @override
  Future<AccountState> build() async => AccountState(
    user: UserDetail(
      (b) => b
        ..id = '1'
        ..orgId = 'studio'
        ..name = 'Alex Morgan'
        ..email = 'alex@example.test'
        ..createdAt = '2026-01-01'
        ..updatedAt = '2026-01-01',
    ),
    isOidc: false,
  );
}

const _routes = [
  '/chat',
  '/contexts',
  '/skills',
  '/workflows',
  '/personas',
  '/webhooks',
  '/agents',
  '/integrations',
  '/admin',
  '/settings',
  '/spaces',
  '/login',
];

Widget _app({
  required String location,
  bool installable = false,
  bool safariInstallable = false,
}) {
  final router = GoRouter(
    initialLocation: location,
    routes: [
      ShellRoute(
        builder: (_, _, child) => NavShell(child: child),
        routes: [
          for (final path in _routes)
            GoRoute(
              path: path,
              builder: (_, _) => Scaffold(body: Text('page:$path')),
            ),
        ],
      ),
    ],
  );
  return ProviderScope(
    overrides: [
      accountProvider.overrideWith(_Account.new),
      pwaInstallProvider.overrideWith(() => _PwaNotifier(installable)),
      safariInstallProvider.overrideWithValue(safariInstallable),
    ],
    child: MaterialApp.router(
      routerConfig: router,
      builder: (_, child) => LegacyDesignBridge(child: child!),
    ),
  );
}

Future<void> _pump(
  WidgetTester tester,
  Widget app, {
  required Size size,
  TargetPlatform? platform,
}) async {
  debugDefaultTargetPlatformOverride = platform;
  addTearDown(() => debugDefaultTargetPlatformOverride = null);
  tester.view.physicalSize = size;
  tester.view.devicePixelRatio = 1.0;
  addTearDown(tester.view.reset);
  await tester.pumpWidget(app);
  await tester.pumpAndSettle();
}

const _phone = Size(375, 800);
const _desktop = Size(1280, 900);

void main() {
  Future<void> openMenu(WidgetTester tester) async {
    tester.state<ScaffoldState>(find.byType(Scaffold).first).openDrawer();
    await tester.pumpAndSettle();
    expect(find.text('Alex Morgan'), findsOneWidget);
    await tester.tap(find.byTooltip('User menu'));
    await tester.pumpAndSettle();
  }

  group('Material mobile drawer', () {
    for (final entry in const {
      'Settings': '/settings',
      'Skills': '/skills',
      'Automations': '/workflows',
      'Select space': '/spaces',
      'Contexts': '/contexts',
      'Integrations': '/integrations',
      'Webhooks': '/webhooks',
      'Agents': '/agents',
      'Admin': '/admin',
      'Personas': '/personas',
    }.entries) {
      testWidgets('opens ${entry.key} and dismisses the drawer', (
        tester,
      ) async {
        await _pump(tester, _app(location: '/chat'), size: _phone);
        await openMenu(tester);
        expect(find.text('Log out'), findsOneWidget);
        await tester.ensureVisible(find.text(entry.key));
        await tester.pumpAndSettle();
        await tester.tap(find.text(entry.key));
        await tester.pumpAndSettle();
        expect(find.text('page:${entry.value}'), findsOneWidget);
        expect(find.text('Conversations'), findsNothing);
      });
    }
  });

  group('Material desktop — sidebar selection', () {
    for (final collapsed in [false, true]) {
      testWidgets(
        'space selection is inside the user menu only (collapsed $collapsed)',
        (tester) async {
          await _pump(tester, _app(location: '/chat'), size: _desktop);
          if (collapsed) {
            await tester.tap(find.byTooltip('Collapse sidebar'));
            await tester.pumpAndSettle();
          }
          expect(find.byIcon(Icons.workspaces_outlined), findsNothing);
          await tester.tap(
            find.byTooltip(collapsed ? 'User menu · Alex Morgan' : 'User menu'),
          );
          await tester.pumpAndSettle();
          await tester.tap(find.text('Select space'));
          await tester.pumpAndSettle();
          expect(find.text('page:/spaces'), findsOneWidget);
          expect(find.text('Log out'), findsNothing);
        },
      );
    }

    testWidgets('user menu opens Settings from the bottom of the sidebar', (
      tester,
    ) async {
      await _pump(tester, _app(location: '/chat'), size: _desktop);
      final menu = find.byTooltip('User menu');
      expect(find.text('Alex Morgan'), findsOneWidget);
      expect(tester.getCenter(menu).dy, greaterThan(_desktop.height - 80));
      expect(find.text('Settings'), findsNothing);
      await tester.tap(menu);
      await tester.pumpAndSettle();
      expect(find.text('Log out'), findsOneWidget);
      await tester.tap(find.text('Settings'));
      await tester.pumpAndSettle();
      expect(find.text('page:/settings'), findsOneWidget);
    });

    testWidgets(
      'conversations replace the Chat row and stay available on other pages',
      (tester) async {
        await _pump(tester, _app(location: '/chat'), size: _desktop);
        expect(find.text('Chat'), findsNothing);
        final heading = find.text('Conversations');
        expect(tester.getCenter(heading).dy, lessThan(48));
        await tester.tap(find.byTooltip('User menu'));
        await tester.pumpAndSettle();
        await tester.tap(find.text('Skills'));
        await tester.pumpAndSettle();
        expect(find.text('page:/skills'), findsOneWidget);
        expect(heading, findsOneWidget);
        expect(find.text('New Chat'), findsNothing);
        final pencil = find.byTooltip('New Chat');
        expect(
          find.descendant(
            of: pencil,
            matching: find.byIcon(Icons.edit_outlined),
          ),
          findsOneWidget,
        );
        expect(tester.getCenter(pencil).dy, tester.getCenter(heading).dy);
        expect(
          tester.getCenter(pencil).dx,
          greaterThan(tester.getCenter(find.byTooltip('Collapse sidebar')).dx),
        );
      },
    );

    for (final entry in const {
      '/skills': 'Skills',
      '/workflows': 'Automations',
      '/personas': 'Personas',
      '/webhooks': 'Webhooks',
      '/agents': 'Agents',
      '/integrations': 'Integrations',
      '/admin': 'Admin',
      '/settings': 'Settings',
      '/contexts': 'Contexts',
    }.entries) {
      testWidgets('user menu opens ${entry.value}', (tester) async {
        await _pump(tester, _app(location: '/chat'), size: _desktop);
        expect(find.text(entry.value), findsNothing);
        await tester.tap(find.byTooltip('User menu'));
        await tester.pumpAndSettle();
        await tester.tap(find.text(entry.value));
        await tester.pumpAndSettle();
        expect(find.text('page:${entry.key}'), findsOneWidget);
      });
    }
  });

  group('Install prompts', () {
    testWidgets('mobile offers installation in the account menu', (
      tester,
    ) async {
      await _pump(
        tester,
        _app(location: '/chat', installable: true),
        size: _phone,
      );
      await openMenu(tester);
      expect(find.text('Install App'), findsOneWidget);
    });

    testWidgets('mobile Safari banner opens the add-to-home-screen steps', (
      tester,
    ) async {
      await _pump(
        tester,
        _app(location: '/chat', safariInstallable: true),
        size: _phone,
      );
      await openMenu(tester);
      await tester.tap(find.text('Add to Home Screen'));
      await tester.pumpAndSettle();

      expect(
        find.text('Tap the Share button in the Safari toolbar.'),
        findsOneWidget,
      );
      expect(
        find.text('Scroll down and tap "Add to Home Screen".'),
        findsOneWidget,
      );
      expect(find.text('Tap "Add" to confirm.'), findsOneWidget);
    });

    testWidgets('mobile without prompts shows no install affordance', (
      tester,
    ) async {
      await _pump(tester, _app(location: '/chat'), size: _phone);
      await openMenu(tester);
      expect(find.text('Install App'), findsNothing);
      expect(find.text('Add to Home Screen'), findsNothing);
    });

    testWidgets('desktop offers installation in the user menu', (tester) async {
      await _pump(
        tester,
        _app(location: '/chat', installable: true, safariInstallable: true),
        size: _desktop,
      );
      await tester.tap(find.byTooltip('User menu'));
      await tester.pumpAndSettle();
      expect(find.text('Install App'), findsOneWidget);
      expect(find.text('Add to Home Screen'), findsOneWidget);
    });
  });

  group('Apple compact — tab bar', () {
    const expected = {
      '/chat': 0,
      '/contexts': 1,
      '/skills': 2,
      '/workflows': 3,
      '/personas': 4,
      '/agents': 4,
      '/settings': 4,
    };
    for (final entry in expected.entries) {
      testWidgets('${entry.key} selects tab ${entry.value}', (tester) async {
        await _pump(
          tester,
          _app(location: entry.key),
          size: _phone,
          platform: TargetPlatform.iOS,
        );
        final bar = tester.widget<CupertinoTabBar>(
          find.byType(CupertinoTabBar),
        );
        expect(bar.currentIndex, entry.value);
      });
    }

    testWidgets('More page offers space switch, settings, log out, cancel', (
      tester,
    ) async {
      await _pump(
        tester,
        _app(location: '/chat'),
        size: _phone,
        platform: TargetPlatform.iOS,
      );
      await tester.tap(find.text('More'));
      await tester.pumpAndSettle();

      for (final label in ['Switch space', 'Settings', 'Log out', 'Cancel']) {
        expect(find.text(label), findsOneWidget, reason: label);
      }
      expect(find.byKey(const Key('cupertino-more-logout')), findsOneWidget);

      await tester.tap(find.text('Cancel'));
      await tester.pumpAndSettle();
      expect(find.byType(CupertinoActionSheet), findsNothing);
    });
  });

  group('Apple wide — sidebar', () {
    const expected = {
      '/chat': 0,
      '/contexts': 1,
      '/skills': 2,
      '/workflows': 3,
      '/personas': 4,
      '/webhooks': 5,
      '/agents': 6,
      '/integrations': 7,
      '/admin': 8,
      '/settings': 9,
    };
    for (final entry in expected.entries) {
      testWidgets('${entry.key} selects sidebar row ${entry.value}', (
        tester,
      ) async {
        await _pump(
          tester,
          _app(location: entry.key),
          size: const Size(1024, 768),
          platform: TargetPlatform.iOS,
        );
        final sidebar = tester.widget<CupertinoSidebar>(
          find.byType(CupertinoSidebar),
        );
        expect(sidebar.selectedIndex, entry.value);
      });
    }

    testWidgets('shows the toggle, the logout button and the space title', (
      tester,
    ) async {
      await _pump(
        tester,
        _app(location: '/chat'),
        size: const Size(1024, 768),
        platform: TargetPlatform.iOS,
      );
      expect(find.bySemanticsLabel('Collapse sidebar'), findsOneWidget);
      expect(find.byKey(const Key('cupertino-logout')), findsOneWidget);
      expect(find.text('Spaces'), findsOneWidget);
      await tester.tap(find.bySemanticsLabel('Collapse sidebar'));
      await tester.pumpAndSettle();
      expect(find.byKey(const Key('cupertino-logout')), findsNothing);
    });

    testWidgets('selecting a sidebar row navigates', (tester) async {
      await _pump(
        tester,
        _app(location: '/chat'),
        size: const Size(1024, 768),
        platform: TargetPlatform.iOS,
      );
      await tester.tap(find.text('Agents'));
      await tester.pumpAndSettle();
      expect(find.text('page:/agents'), findsOneWidget);
    });
  });
}
