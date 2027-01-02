import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:shared_preferences/shared_preferences.dart';

import 'package:assistant_app/features/connection/connection_provider.dart';
import 'package:assistant_app/features/contexts/providers/context_providers.dart';
import 'package:assistant_app/features/onboarding/onboarding_provider.dart';

import '../../support/onboarding.dart';

ProviderContainer _container(OnboardingServer server, {String id = 'ctx-1'}) {
  final container = ProviderContainer(
    overrides: [
      activeContextProvider.overrideWith(() => FixedContext(id)),
      apiClientProvider.overrideWithValue(server.client),
    ],
  );
  addTearDown(container.dispose);
  container.listen(needsOnboardingProvider, (_, _) {});
  return container;
}

void main() {
  setUp(() => SharedPreferences.setMockInitialValues({}));

  for (final hasPersona in [true, false]) {
    test(
      'hasPersona $hasPersona decides whether onboarding is needed',
      () async {
        final container = _container(OnboardingServer(hasPersona: hasPersona));

        expect(
          container.read(needsOnboardingProvider),
          isFalse,
          reason: 'loading',
        );
        await container.read(onboardingStatusProvider.future);

        expect(container.read(needsOnboardingProvider), !hasPersona);
      },
    );
  }

  test('a failed status request needs no onboarding', () async {
    final container = _container(OnboardingServer(statusCode: 500));

    await container.read(onboardingStatusProvider.future);

    expect(container.read(needsOnboardingProvider), isFalse);
  });

  test('finish is remembered for this context only', () async {
    final server = OnboardingServer(hasPersona: false);
    final first = _container(server);
    await first.read(activeContextProvider.future);
    await first.read(onboardingStatusProvider.future);

    await first.read(onboardingStatusProvider.notifier).finish();
    expect(first.read(needsOnboardingProvider), isFalse);

    for (final (id, needed) in [('ctx-1', false), ('ctx-2', true)]) {
      final later = _container(server, id: id);
      await later.read(activeContextProvider.future);
      await later.read(onboardingStatusProvider.future);
      expect(later.read(needsOnboardingProvider), needed, reason: id);
    }
  });
}
