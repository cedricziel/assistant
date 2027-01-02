import 'package:assistant_app/api/capabilities_provider.dart';
import 'package:assistant_app/api/models/server_capabilities.dart';
import 'package:assistant_app/features/chat/chat_screen.dart';
import 'package:assistant_app/features/connection/connection_provider.dart';
import 'package:assistant_app/features/contexts/providers/context_providers.dart';
import 'package:assistant_app/features/onboarding/onboarding_screen.dart';
import 'package:assistant_app/router/app_router.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:go_router/go_router.dart';
import 'package:material_ui/material_ui.dart';
import 'package:shared_preferences/shared_preferences.dart';

import '../../support/onboarding.dart';

/// Starts the signed-in app and returns its router.
Future<GoRouter> _start(WidgetTester tester, OnboardingServer server) async {
  SharedPreferences.setMockInitialValues({});
  late GoRouter router;
  await tester.pumpWidget(
    ProviderScope(
      overrides: [
        activeContextProvider.overrideWith(() => FixedContext('ctx-1')),
        capabilitiesProvider.overrideWith(
          (ref) async => ServerCapabilities.disabled,
        ),
        apiClientProvider.overrideWithValue(server.client),
      ],
      child: Consumer(
        builder: (context, ref, child) {
          router = ref.watch(routerProvider);
          return MaterialApp.router(routerConfig: router);
        },
      ),
    ),
  );
  await _settle(tester);
  return router;
}

Future<void> _settle(WidgetTester tester) async {
  for (var i = 0; i < 8; i++) {
    await tester.pump(const Duration(milliseconds: 200));
  }
}

void main() {
  testWidgets('a user without a persona starts on the onboarding screen', (
    tester,
  ) async {
    await _start(tester, OnboardingServer(hasPersona: false));

    expect(find.byType(OnboardingScreen), findsOneWidget);
  });

  testWidgets('a user with a persona starts in the chat', (tester) async {
    await _start(tester, OnboardingServer(hasPersona: true));

    expect(find.byType(ChatScreen), findsOneWidget);
    expect(find.byType(OnboardingScreen), findsNothing);
  });

  testWidgets('skipping leads to the chat and does not come back', (
    tester,
  ) async {
    final router = await _start(tester, OnboardingServer(hasPersona: false));

    await tester.tap(find.text('Skip for now'));
    await _settle(tester);
    expect(find.byType(ChatScreen), findsOneWidget);

    router.go(AppRoutes.contexts);
    await _settle(tester);
    router.go(AppRoutes.chat);
    await _settle(tester);
    expect(find.byType(ChatScreen), findsOneWidget);
  });

  testWidgets('other screens stay reachable without a persona', (tester) async {
    final router = await _start(tester, OnboardingServer(hasPersona: false));

    router.go(AppRoutes.contexts);
    await _settle(tester);

    expect(router.state.matchedLocation, AppRoutes.contexts);
  });
}
