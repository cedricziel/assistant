import 'package:assistant_app/features/chat/chat_provider.dart';
import 'package:assistant_app/features/chat/chat_screen.dart';
import 'package:assistant_app/features/notifications/notification_service.dart';
import 'package:assistant_app/features/personas/personas_provider.dart';
import 'package:assistant_app/features/pwa/pwa_provider.dart';
import 'package:assistant_app/features/settings/settings_screen.dart';
import 'package:assistant_app/features/settings/tool_permission_rules_provider.dart';
import 'package:assistant_app/features/skills/skill_detail_provider.dart';
import 'package:assistant_app/features/skills/skill_detail_screen.dart';
import 'package:assistant_app/shared/nav_shell.dart';
import 'package:assistant_app/shared/platform/adaptive_app.dart';
import 'package:assistant_api/assistant_api.dart'
    show ToolPermissionRuleSummary;
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:go_router/go_router.dart';
import 'package:material_ui/material_ui.dart';
import 'package:shared_preferences/shared_preferences.dart';

/// The navigation toggle of the Material wide layout must leave the page's
/// back arrow and title visible and tappable.

class _Chat extends ChatNotifier {
  @override
  Future<ChatState> build() async => const ChatState();
}

class _Conversations extends ConversationListNotifier {
  @override
  Future<ConversationListState> build() async => const ConversationListState();

  @override
  Future<void> refresh() async {}
}

class _Personas extends PersonasNotifier {
  @override
  Future<PersonasState> build() async => const PersonasState();
}

class _NoRules extends ToolPermissionRulesNotifier {
  @override
  Future<List<ToolPermissionRuleSummary>> build() async => const [];
}

class _SkillDetail extends SkillDetailNotifier {
  _SkillDetail(super.skillName);

  @override
  Future<SkillDetailState> build() async => const SkillDetailState();
}

class _Notifications extends NotificationService {
  _Notifications({required super.ref});

  @override
  Future<void> initialize() async {}
}

class _NotInstallable extends PwaInstallNotifier {
  @override
  bool build() => false;
}

const _wideSizes = {
  'desktop': Size(1280, 900),
  'tablet': Size(768, 1024),
  'iPad landscape': Size(1180, 820),
};

Future<void> _pump(
  WidgetTester tester, {
  required String location,
  required Size size,
  bool collapsed = false,
}) async {
  SharedPreferences.setMockInitialValues({
    'assistant.sidebarCollapsed': collapsed,
  });
  tester.view.physicalSize = size;
  tester.view.devicePixelRatio = 1.0;
  addTearDown(tester.view.reset);

  final router = GoRouter(
    initialLocation: location,
    routes: [
      ShellRoute(
        builder: (_, _, child) => NavShell(child: child),
        routes: [
          GoRoute(path: '/chat', builder: (_, _) => const ChatScreen()),
          GoRoute(path: '/settings', builder: (_, _) => const SettingsScreen()),
          GoRoute(
            path: '/skills',
            builder: (_, _) => const Scaffold(body: Text('skills list')),
            routes: [
              GoRoute(
                path: ':name',
                builder: (_, state) =>
                    SkillDetailScreen(skillName: state.pathParameters['name']!),
              ),
            ],
          ),
        ],
      ),
    ],
  );
  await tester.pumpWidget(
    ProviderScope(
      overrides: [
        chatProvider.overrideWith(_Chat.new),
        conversationListProvider.overrideWith(_Conversations.new),
        personasProvider.overrideWith(_Personas.new),
        notificationServiceProvider.overrideWith(
          (ref) => _Notifications(ref: ref),
        ),
        toolPermissionRulesProvider.overrideWith(_NoRules.new),
        skillDetailProvider.overrideWith2(_SkillDetail.new),
        pwaInstallProvider.overrideWith(_NotInstallable.new),
      ],
      child: MaterialApp.router(
        routerConfig: router,
        builder: (_, child) => LegacyDesignBridge(child: child!),
      ),
    ),
  );
  await tester.pumpAndSettle();
}

Finder _inAppBar(Finder matching) =>
    find.descendant(of: find.byType(AppBar), matching: matching);

/// The on-screen rect of [element]. A large app bar holds its title twice and
/// clips the expanded one away while scrolled.
Rect _visibleRect(Element element) {
  Rect rectOf(RenderBox box) => box.localToGlobal(Offset.zero) & box.size;
  var rect = rectOf(element.renderObject! as RenderBox);
  element.visitAncestorElements((ancestor) {
    if (ancestor.widget is ClipRect) {
      rect = rect.intersect(rectOf(ancestor.renderObject! as RenderBox));
    }
    return ancestor.widget is! AppBar;
  });
  return rect;
}

void _expectClearOfToggle(
  WidgetTester tester,
  Finder target, {
  required bool collapsed,
}) {
  final toggle = tester.getRect(
    find.byTooltip(collapsed ? 'Show navigation' : 'Hide navigation'),
  );
  expect(target, findsWidgets);
  for (final element in target.evaluate()) {
    final rect = _visibleRect(element);
    expect(
      rect.overlaps(toggle),
      isFalse,
      reason: '${element.widget} at $rect is covered by the toggle at $toggle',
    );
  }
}

void main() {
  for (final MapEntry(key: name, value: size) in _wideSizes.entries) {
    for (final collapsed in [false, true]) {
      final state = collapsed ? 'hidden' : 'shown';

      group('$name, navigation $state', () {
        testWidgets('the back arrow is clear of the toggle and works', (
          tester,
        ) async {
          await _pump(
            tester,
            location: '/skills/demo',
            size: size,
            collapsed: collapsed,
          );

          final back = find.widgetWithIcon(IconButton, Icons.arrow_back);
          _expectClearOfToggle(tester, back, collapsed: collapsed);
          _expectClearOfToggle(
            tester,
            _inAppBar(find.text('demo')),
            collapsed: collapsed,
          );

          await tester.tap(back);
          await tester.pumpAndSettle();
          expect(find.text('skills list'), findsOneWidget);
        });

        testWidgets('the toggle works beside a back arrow', (tester) async {
          await _pump(
            tester,
            location: '/skills/demo',
            size: size,
            collapsed: collapsed,
          );

          await tester.tap(
            find.byTooltip(collapsed ? 'Show navigation' : 'Hide navigation'),
          );
          await tester.pumpAndSettle();

          expect(find.byType(SkillDetailScreen), findsOneWidget);
          _expectClearOfToggle(
            tester,
            find.widgetWithIcon(IconButton, Icons.arrow_back),
            collapsed: !collapsed,
          );
        });

        testWidgets('the chat header is clear of the toggle', (tester) async {
          await _pump(
            tester,
            location: '/chat',
            size: size,
            collapsed: collapsed,
          );

          _expectClearOfToggle(
            tester,
            _inAppBar(find.byType(Text)),
            collapsed: collapsed,
          );
          // The conversations button in front of the title, and the actions.
          _expectClearOfToggle(
            tester,
            _inAppBar(find.byType(IconButton)),
            collapsed: collapsed,
          );
        });

        testWidgets('the Settings title is clear of the toggle', (
          tester,
        ) async {
          await _pump(
            tester,
            location: '/settings',
            size: size,
            collapsed: collapsed,
          );
          final title = _inAppBar(find.text('Settings'));
          _expectClearOfToggle(tester, title, collapsed: collapsed);

          await tester.drag(
            find.byType(CustomScrollView),
            const Offset(0, -300),
          );
          await tester.pumpAndSettle();
          _expectClearOfToggle(tester, title, collapsed: collapsed);
        });
      });
    }
  }

  testWidgets('phone headers reserve no room for the toggle', (tester) async {
    await _pump(tester, location: '/skills/demo', size: const Size(375, 800));

    expect(find.byTooltip('Hide navigation'), findsNothing);
    final back = find.widgetWithIcon(IconButton, Icons.arrow_back);
    expect(tester.getTopLeft(back).dx, lessThan(8));
  });
}
