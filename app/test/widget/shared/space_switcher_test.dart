import 'package:material_ui/material_ui.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:go_router/go_router.dart';

import 'package:assistant_app/features/spaces/space_provider.dart';
import 'package:assistant_app/shared/space_switcher.dart';

GoRouter _router() => GoRouter(
  initialLocation: '/home',
  routes: [
    GoRoute(
      path: '/home',
      builder: (ctx, s) => const Scaffold(body: SpaceSwitcher()),
    ),
    GoRoute(
      path: '/spaces',
      builder: (ctx, s) => const Scaffold(body: Text('Space Selector')),
    ),
  ],
);

void main() {
  group('SpaceSwitcher', () {
    testWidgets(
      'fits the space name on one row with the organization in a tooltip',
      (tester) async {
        final container = ProviderContainer(
          overrides: [
            spaceSelectionProvider.overrideWith(
              () => _PreloadedSelectionNotifier(
                const SpaceSelection(
                  orgId: 'org-1',
                  orgName: 'Acme Corp',
                  spaceId: 'space-1',
                  spaceName: 'Engineering',
                ),
              ),
            ),
          ],
        );
        addTearDown(container.dispose);

        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: MaterialApp.router(routerConfig: _router()),
          ),
        );
        await tester.pumpAndSettle();

        expect(
          tester.getSize(find.byType(SpaceSwitcher)).height,
          lessThanOrEqualTo(48),
        );
        expect(find.text('Engineering'), findsOneWidget);
        expect(find.text('Acme Corp'), findsNothing);
        expect(find.byTooltip('Acme Corp / Engineering'), findsOneWidget);
      },
    );

    testWidgets('shows placeholder when no selection', (tester) async {
      await tester.pumpWidget(
        ProviderScope(child: MaterialApp.router(routerConfig: _router())),
      );
      await tester.pumpAndSettle();

      expect(find.text('Select space'), findsOneWidget);
    });

    testWidgets(
      'keeps the organization in the tooltip before space selection',
      (tester) async {
        final container = ProviderContainer(
          overrides: [
            spaceSelectionProvider.overrideWith(
              () => _PreloadedSelectionNotifier(
                const SpaceSelection(orgId: 'org-1', orgName: 'Acme Corp'),
              ),
            ),
          ],
        );
        addTearDown(container.dispose);

        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: MaterialApp.router(routerConfig: _router()),
          ),
        );
        await tester.pumpAndSettle();

        expect(find.byTooltip('Acme Corp / Select space'), findsOneWidget);
        expect(find.text('Select space'), findsOneWidget);
      },
    );

    testWidgets('navigates to /spaces on tap', (tester) async {
      final container = ProviderContainer(
        overrides: [
          spaceSelectionProvider.overrideWith(
            () => _PreloadedSelectionNotifier(
              const SpaceSelection(
                orgId: 'org-1',
                orgName: 'Acme Corp',
                spaceId: 'space-1',
                spaceName: 'Engineering',
              ),
            ),
          ),
        ],
      );
      addTearDown(container.dispose);

      await tester.pumpWidget(
        UncontrolledProviderScope(
          container: container,
          child: MaterialApp.router(routerConfig: _router()),
        ),
      );
      await tester.pumpAndSettle();

      await tester.tap(find.byType(SpaceSwitcher));
      await tester.pumpAndSettle();

      expect(find.text('Space Selector'), findsOneWidget);
    });
  });
}

class _PreloadedSelectionNotifier extends SpaceSelectionNotifier {
  _PreloadedSelectionNotifier(this._initial);
  final SpaceSelection _initial;

  @override
  SpaceSelection build() => _initial;
}
