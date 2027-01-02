import 'dart:async';

import 'package:connectivity_plus/connectivity_plus.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

import 'package:assistant_app/api/connectivity_provider.dart';

void main() {
  group('isOnlineProvider', () {
    test('is online unless every connection is gone', () async {
      const cases = <(List<ConnectivityResult>, bool)>[
        ([ConnectivityResult.wifi], true),
        ([ConnectivityResult.mobile], true),
        ([ConnectivityResult.wifi, ConnectivityResult.ethernet], true),
        ([ConnectivityResult.none], false),
        ([], false),
      ];
      for (final (results, online) in cases) {
        final container = ProviderContainer(
          overrides: [
            connectivityProvider.overrideWith((ref) => Stream.value(results)),
          ],
        );
        addTearDown(container.dispose);

        // Keep a listener alive so autoDispose doesn't kick in.
        container.listen(isOnlineProvider, (_, _) {});
        await container.read(connectivityProvider.future);

        expect(container.read(isOnlineProvider), online, reason: '$results');
      }
    });

    test('returns true when loading (optimistic)', () {
      final container = ProviderContainer(
        overrides: [
          connectivityProvider.overrideWith((ref) => const Stream.empty()),
        ],
      );
      addTearDown(container.dispose);

      final sub = container.listen(isOnlineProvider, (_, _) {});

      // Stream hasn't emitted yet — loading state.
      expect(container.read(isOnlineProvider), isTrue);
      sub.close();
    });

    test('transitions from online to offline', () async {
      final controller = StreamController<List<ConnectivityResult>>();
      addTearDown(controller.close);

      final container = ProviderContainer(
        overrides: [
          connectivityProvider.overrideWith((ref) => controller.stream),
        ],
      );
      addTearDown(container.dispose);

      final values = <bool>[];
      final sub = container.listen(isOnlineProvider, (_, next) {
        values.add(next);
      });

      controller.add([ConnectivityResult.wifi]);
      await Future.microtask(() {});
      expect(container.read(isOnlineProvider), isTrue);

      controller.add([ConnectivityResult.none]);
      await Future.microtask(() {});
      expect(container.read(isOnlineProvider), isFalse);

      sub.close();
    });
  });
}
