import 'package:assistant_app/features/notifications/notification_service.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter_local_notifications/flutter_local_notifications.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

class _FakeWindowsNotifications extends FlutterLocalNotificationsWindows {
  WindowsInitializationSettings? settings;
  final shown = <(String?, String?, String?)>[];

  @override
  Future<bool> initialize({
    required WindowsInitializationSettings settings,
    DidReceiveNotificationResponseCallback? onDidReceiveNotificationResponse,
  }) async {
    this.settings = settings;
    return true;
  }

  @override
  Future<void> show({
    required int id,
    String? title,
    String? body,
    String? payload,
    WindowsNotificationDetails? notificationDetails,
  }) async => shown.add((title, body, payload));
}

void main() {
  test('shows a toast on Windows, which has no permission prompt', () async {
    debugDefaultTargetPlatformOverride = TargetPlatform.windows;
    addTearDown(() => debugDefaultTargetPlatformOverride = null);
    final fake = _FakeWindowsNotifications();
    FlutterLocalNotificationsPlatform.instance = fake;
    final container = ProviderContainer();
    addTearDown(container.dispose);

    await container
        .read(notificationServiceProvider)
        .show('Reply ready', 'Done.', conversationId: 'c1');

    expect(fake.shown, [('Reply ready', 'Done.', 'c1')]);
    expect(fake.settings?.appName, 'Assistant');
  });
}
