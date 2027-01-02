import 'package:material_ui/material_ui.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:go_router/go_router.dart';
import 'package:shared_preferences/shared_preferences.dart';

import 'package:assistant_app/features/pwa/pwa_provider.dart';
import 'package:assistant_app/shared/nav_shell.dart';

class _FakePwaNotifier extends PwaInstallNotifier {
  @override
  bool build() => false;
}

Widget _buildShell({required String initialLocation}) {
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
            path: '/skills',
            builder: (_, _) => const Scaffold(body: Text('Skills content')),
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
  TestWidgetsFlutterBinding.ensureInitialized();

  setUp(() {
    SharedPreferences.setMockInitialValues({});
  });

  testWidgets('wide navigation keeps its only toggle inside the sidebar', (
    tester,
  ) async {
    tester.view.physicalSize = const Size(1180, 820);
    tester.view.devicePixelRatio = 1.0;
    addTearDown(tester.view.reset);

    await tester.pumpWidget(_buildShell(initialLocation: '/chat'));
    await tester.pumpAndSettle();

    final page = find.byType(Scaffold).last;
    for (final action in ['Collapse sidebar', 'Expand sidebar']) {
      final toggle = find.byTooltip(action);
      expect(
        find.byType(IconButton).evaluate().where((element) {
          final icon = (element.widget as IconButton).icon;
          return icon is Icon &&
              (icon.icon == Icons.menu || icon.icon == Icons.menu_open);
        }),
        hasLength(1),
      );
      expect(
        tester.getRect(toggle).right,
        lessThanOrEqualTo(tester.getRect(page).left),
      );
      await tester.tap(toggle);
      await tester.pumpAndSettle();
    }
  });
}
