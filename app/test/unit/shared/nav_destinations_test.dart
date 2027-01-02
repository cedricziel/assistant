import 'package:assistant_app/shared/nav/nav_destinations.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  group('destination tables', () {
    test('primary destinations are Chat, Skills, Automations', () {
      expect(primaryDestinations.map((d) => d.path), [
        '/chat',
        '/skills',
        '/workflows',
      ]);
    });

    test('overflow destinations keep their order', () {
      expect(overflowDestinations.map((d) => d.label), [
        'Personas',
        'Webhooks',
        'Agents',
        'Integrations',
        'Admin',
      ]);
    });

    test('iOS tabs promote Contexts to second place', () {
      expect(iosTabDestinations.map((d) => d.label), [
        'Chat',
        'Contexts',
        'Skills',
        'Automations',
      ]);
    });

    test('Apple sidebar lists tabs, overflow, then settings', () {
      expect(appleSidebarDestinations.map((d) => d.label), [
        'Chat',
        'Contexts',
        'Skills',
        'Automations',
        'Personas',
        'Webhooks',
        'Agents',
        'Integrations',
        'Admin',
        'Settings',
      ]);
    });
  });

  group('isOverflowRoute', () {
    test('matches overflow destinations and their sub-paths', () {
      expect(isOverflowRoute('/webhooks'), isTrue);
      expect(isOverflowRoute('/webhooks/abc'), isTrue);
      expect(isOverflowRoute('/integrations'), isTrue);
      expect(isOverflowRoute('/admin/users'), isTrue);
    });

    test('rejects primary, settings and unknown routes', () {
      expect(isOverflowRoute('/chat'), isFalse);
      expect(isOverflowRoute('/settings'), isFalse);
      expect(isOverflowRoute('/nope'), isFalse);
    });
  });

  group('iosMobileSelectedIndex', () {
    test('maps tab routes in tab order', () {
      expect(iosMobileSelectedIndex('/chat'), 0);
      expect(iosMobileSelectedIndex('/contexts'), 1);
      expect(iosMobileSelectedIndex('/skills'), 2);
      expect(iosMobileSelectedIndex('/workflows'), 3);
    });

    test('maps settings and overflow routes to More', () {
      expect(iosMobileSelectedIndex('/settings'), 4);
      expect(iosMobileSelectedIndex('/agents'), 4);
    });

    test('falls back to the first tab', () {
      expect(iosMobileSelectedIndex('/unknown'), 0);
    });
  });

  group('appleSidebarSelectedIndex', () {
    test('indexes into the flat Apple sidebar list', () {
      expect(appleSidebarSelectedIndex('/chat'), 0);
      expect(appleSidebarSelectedIndex('/contexts'), 1);
      expect(appleSidebarSelectedIndex('/integrations'), 7);
      expect(appleSidebarSelectedIndex('/admin'), 8);
      expect(appleSidebarSelectedIndex('/settings'), 9);
    });

    test('falls back to the first row', () {
      expect(appleSidebarSelectedIndex('/unknown'), 0);
    });
  });
}
