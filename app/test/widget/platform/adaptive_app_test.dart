import 'package:cupertino_ui/cupertino_ui.dart';
import 'package:flutter/foundation.dart';
import 'package:material_ui/material_ui.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:go_router/go_router.dart';

import 'package:assistant_app/shared/platform/adaptive_app.dart';

GoRouter _makeRouter() => GoRouter(
  initialLocation: '/',
  routes: [
    GoRoute(
      path: '/',
      builder: (_, _) => const Scaffold(body: Text('hi')),
    ),
  ],
);

void main() {
  group('AdaptiveApp', () {
    testWidgets(
      'renders MaterialApp off iOS',
      (tester) async {
        await tester.pumpWidget(AdaptiveApp(routerConfig: _makeRouter()));

        expect(find.byType(MaterialApp), findsOneWidget);
        expect(find.byType(CupertinoApp), findsNothing);
      },
      variant: const TargetPlatformVariant({
        TargetPlatform.android,
        TargetPlatform.macOS,
      }),
    );

    testWidgets('renders CupertinoApp on iOS', (tester) async {
      debugDefaultTargetPlatformOverride = TargetPlatform.iOS;
      await tester.pumpWidget(AdaptiveApp(routerConfig: _makeRouter()));

      expect(find.byType(CupertinoApp), findsOneWidget);
      expect(find.byType(MaterialApp), findsNothing);
      expect(
        ScaffoldMessenger.maybeOf(tester.element(find.text('hi'))),
        isNotNull,
      );
      debugDefaultTargetPlatformOverride = null;
    });
  });
}
