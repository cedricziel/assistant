import 'package:assistant_api/assistant_api.dart' show PersonaSummary;
import 'package:assistant_app/api/models/stream_event.dart'
    show ConversationListEntry;
import 'package:assistant_app/features/chat/chat_provider.dart';
import 'package:assistant_app/features/chat/chat_screen.dart';
import 'package:assistant_app/features/chat/conversation_list.dart';
import 'package:assistant_app/features/personas/personas_provider.dart';
import 'package:assistant_app/features/pwa/pwa_provider.dart';
import 'package:assistant_app/shared/nav_shell.dart';
import 'package:assistant_app/shared/platform/adaptive_app.dart';
import 'package:assistant_ui/assistant_ui.dart';
import 'package:material_ui/material_ui.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:go_router/go_router.dart';
import 'package:shared_preferences/shared_preferences.dart';

class _FakeChatNotifier extends ChatNotifier {
  void showConversation() {
    state = AsyncData(
      ChatState(
        conversationId: 'sample',
        conversationTitle: 'Original title',
        messages: [
          ChatMessage(id: 'q', role: 'user', content: 'Show me an example.'),
          ChatMessage(id: 'a', role: 'assistant', content: 'Here is **one**.'),
        ],
      ),
    );
  }

  @override
  Future<ChatState> build() async => const ChatState();
}

class _FakePersonasNotifier extends PersonasNotifier {
  @override
  Future<PersonasState> build() async => const PersonasState();
  void load(int count) {
    final personas = List.generate(
      count,
      (i) => PersonaSummary(
        (b) => b
          ..id = 'p$i'
          ..name = 'Test persona $i with a long display name'
          ..description = '',
      ),
    );
    state = AsyncData(
      PersonasState(personas: personas, activePersona: personas.firstOrNull),
    );
  }
}

class _FakeConversationListNotifier extends ConversationListNotifier {
  void publishTitle(String title) {
    final at = DateTime.utc(2026);
    state = AsyncData(
      ConversationListState(
        conversations: [
          ConversationListEntry(
            id: 'sample',
            title: title,
            createdAt: at,
            updatedAt: at,
          ),
        ],
      ),
    );
  }

  @override
  Future<ConversationListState> build() async => const ConversationListState();

  @override
  Future<void> refresh() async {}
}

class _FakePwaNotifier extends PwaInstallNotifier {
  @override
  bool build() => false;
}

/// Pumps [ChatScreen] inside the real [NavShell], at [width] logical pixels.
Future<void> _pump(
  WidgetTester tester, {
  required double width,
  bool collapsed = false,
  double height = 900,
  String location = '/chat',
}) async {
  SharedPreferences.setMockInitialValues({
    'assistant.sidebarCollapsed': collapsed,
  });
  tester.view.physicalSize = Size(width, height);
  tester.view.devicePixelRatio = 1.0;
  addTearDown(tester.view.reset);

  final router = GoRouter(
    initialLocation: location,
    routes: [
      ShellRoute(
        builder: (_, _, child) => NavShell(child: child),
        routes: [
          GoRoute(
            path: '/chat',
            builder: (_, _) => const ChatScreen(),
            routes: [
              GoRoute(
                path: ':id',
                builder: (_, state) =>
                    ChatScreen(conversationId: state.pathParameters['id']),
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
        chatProvider.overrideWith(_FakeChatNotifier.new),
        personasProvider.overrideWith(_FakePersonasNotifier.new),
        conversationListProvider.overrideWith(
          _FakeConversationListNotifier.new,
        ),
        pwaInstallProvider.overrideWith(_FakePwaNotifier.new),
      ],
      child: MaterialApp.router(
        routerConfig: router,
        builder: (_, child) => LegacyDesignBridge(child: child!),
      ),
    ),
  );
  await tester.pumpAndSettle();
}

/// The chat's own [Scaffold], which is the one carrying the app bar.
Scaffold _chatScaffold(WidgetTester tester) => tester.widget<Scaffold>(
  find
      .descendant(of: find.byType(ChatScreen), matching: find.byType(Scaffold))
      .first,
);

bool _hasDrawer(WidgetTester tester) => _chatScaffold(tester).drawer != null;

Finder get _menuButton =>
    find.descendant(of: find.byType(AppBar), matching: find.byIcon(Icons.menu));

void main() {
  testWidgets('empty chat groups the prompt, input and actions in the center', (
    tester,
  ) async {
    await _pump(tester, width: 1280);
    final composer = tester.getRect(find.byType(Composer));
    expect(composer.center.dy, closeTo(450, 90));
    expect(
      tester.getBottomLeft(find.byKey(const Key('message_input'))).dy,
      lessThanOrEqualTo(
        tester.getTopLeft(find.byKey(const Key('attach_image_button'))).dy,
      ),
    );
    expect(find.byIcon(Icons.attach_file_rounded), findsOneWidget);
    expect(find.byIcon(Icons.chat_bubble_outline), findsNothing);
  });
  testWidgets(
    'persona is visible in composer and selectable only with choices',
    (tester) async {
      await _pump(tester, width: 320);
      final notifier = ProviderScope.containerOf(
        tester.element(find.byType(ChatScreen)),
        listen: false,
      ).read(personasProvider.notifier) as _FakePersonasNotifier;
      final control = find.byTooltip('Switch persona');
      expect(control, findsNothing);
      notifier.load(1);
      await tester.pumpAndSettle();
      expect(
        find.descendant(
          of: find.byType(Composer),
          matching: find.text('Test persona 0 with a long display name'),
        ),
        findsOneWidget,
      );
      expect(control, findsNothing);
      expect(
        find.text('Test persona 0 with a long display name'),
        findsOneWidget,
      );
      notifier.load(2);
      await tester.pumpAndSettle();
      expect(
        find.descendant(of: find.byType(Composer), matching: control),
        findsOneWidget,
      );
      await tester.tap(control);
      await tester.pumpAndSettle();
      expect(find.text('Choose Persona'), findsOneWidget);
    },
  );

  for (final width in [320.0, 767.0, 768.0, 1920.0]) {
    testWidgets('pencil is the last chat action at $width', (tester) async {
      await _pump(tester, width: width);
      final pencil = find.byTooltip('New Chat');
      expect(
        find.descendant(of: pencil, matching: find.byIcon(Icons.edit_outlined)),
        findsOneWidget,
      );
      expect(tester.getCenter(pencil).dx, greaterThan(width - 56));
      expect(find.byTooltip('Skills'), findsNothing);
      expect(find.byType(NavigationBar), findsNothing);
    });
  }
  testWidgets('short landscape fits the empty thread', (tester) async {
    await _pump(tester, width: 568, height: 320);
    expect(tester.takeException(), isNull);
    expect(
      tester.getBottomLeft(find.text('How can I help today?')).dy,
      lessThan(tester.getTopLeft(find.byType(Composer)).dy),
    );
  });
  for (final width in [390.0, 768.0, 1920.0]) {
    testWidgets('messages line up with the composer at $width', (tester) async {
      await _pump(tester, width: width);
      final screen = find.byType(ChatScreen);
      final chat = ProviderScope.containerOf(
        tester.element(screen),
        listen: false,
      ).read(chatProvider.notifier) as _FakeChatNotifier;
      chat.showConversation();
      await tester.pumpAndSettle();
      final composer = tester.getRect(find.byType(Composer));
      final bubbles = find.byKey(const Key('message_bubble_surface'));
      expect(bubbles, findsNWidgets(2));
      expect(composer.center.dx, tester.getCenter(screen).dx);
      expect(tester.getRect(bubbles.first).right, composer.right);
      expect(tester.getRect(bubbles.last).left, composer.left);
      expect(tester.getRect(bubbles.last).bottom, lessThan(composer.top));
    });
  }
  testWidgets('desktop composer stays centered within the thread', (
    tester,
  ) async {
    await _pump(tester, width: 1920);
    final composer = tester.getRect(find.byType(Composer));
    expect(composer.width, lessThanOrEqualTo(840));
    expect(composer.center.dx, tester.getCenter(find.byType(ChatScreen)).dx);
  });
  testWidgets('send glyph uses the contrasting foreground', (tester) async {
    await _pump(tester, width: 390);
    await tester.enterText(find.byKey(const Key('message_input')), 'Draft');
    await tester.pump(const Duration(milliseconds: 400));
    final icon = find.byIcon(Icons.arrow_upward_rounded);
    final context = tester.element(icon);
    final color =
        tester.widget<Icon>(icon).color ?? IconTheme.of(context).color;
    expect(color, Theme.of(context).colorScheme.onPrimary);
  });
  testWidgets('mobile drawer contains account and a single search underline', (
    tester,
  ) async {
    await _pump(tester, width: 320, height: 568);
    await tester.tap(find.byTooltip('Open conversations'));
    await tester.pumpAndSettle();
    final container = ProviderScope.containerOf(
      tester.element(find.byType(ConversationListPane)),
      listen: false,
    );
    final list = container.read(
      conversationListProvider.notifier,
    ) as _FakeConversationListNotifier;
    list.publishTitle('Phone chat');
    await tester.pumpAndSettle();
    final tile = find.widgetWithText(ListTile, 'Phone chat');
    expect(tester.getSize(tile).height, greaterThanOrEqualTo(48));
    expect(
      tester.getCenter(find.text('Archived')).dy,
      lessThan(tester.getBottomLeft(tile).dy + 40),
    );
    expect(find.byTooltip('User menu'), findsOneWidget);
    final field = tester.element(
      find.byKey(const Key('conversation_search_field')),
    );
    final searchTheme = Theme.of(field).inputDecorationTheme;
    expect(ListTileTheme.of(field).shape, isA<RoundedRectangleBorder>());
    expect(searchTheme.filled, isTrue);
    expect(searchTheme.enabledBorder, isA<OutlineInputBorder>());
    expect(
      find.descendant(
        of: find.byType(ConversationListPane),
        matching: find.byType(Divider),
      ),
      findsNothing,
    );
    expect(find.byIcon(Icons.add), findsNothing);
  });

  for (final width in [320.0, 1280.0]) {
    testWidgets('header follows conversation renames at $width', (
      tester,
    ) async {
      await _pump(tester, width: width, location: '/chat/sample');
      final container = ProviderScope.containerOf(
        tester.element(find.byType(ChatScreen)),
        listen: false,
      );
      final chat = container.read(chatProvider.notifier) as _FakeChatNotifier;
      chat.showConversation();
      await tester.pumpAndSettle();
      expect(find.widgetWithText(AppBar, 'Original title'), findsOneWidget);
      final list = container.read(
        conversationListProvider.notifier,
      ) as _FakeConversationListNotifier;
      for (final title in [
        'Quarterly budget review',
        'Quarterly budget review and planning for the next financial year',
      ]) {
        list.publishTitle(title);
        await tester.pumpAndSettle();
        final header = find.descendant(
          of: find.byType(AppBar),
          matching: find.text(title),
        );
        expect(header, findsOneWidget);
        expect(tester.widget<Text>(header).maxLines, 1);
        expect(find.byTooltip('New Chat'), findsOneWidget);
      }
    });
  }

  group('Chat history placement', () {
    testWidgets(
      'opening a conversation leaves the header free of a back arrow',
      (tester) async {
        await _pump(tester, width: 1280, location: '/chat/sample');
        expect(find.byType(BackButton), findsNothing);
        expect(find.byTooltip('New Chat'), findsOneWidget);
        expect(find.byTooltip('Collapse sidebar'), findsOneWidget);
      },
    );

    testWidgets(
      'collapsed navigation distinguishes history from expansion without a Skills shortcut',
      (tester) async {
        await _pump(tester, width: 820, collapsed: true);
        expect(find.byTooltip('Skills'), findsNothing);
        expect(find.byIcon(Icons.history), findsOneWidget);
        expect(find.byIcon(Icons.menu), findsOneWidget);
      },
    );

    for (final width in [768.0, 820.0, 1280.0]) {
      testWidgets('one sidebar at $width px', (tester) async {
        await _pump(tester, width: width);
        final history = find.byType(ConversationListPane);
        expect(history, findsOneWidget);
        expect(
          tester.getRect(history).right,
          lessThanOrEqualTo(tester.getRect(find.byType(ChatScreen)).left),
        );
        expect(_hasDrawer(tester), isFalse);
        expect(_menuButton, findsNothing);
      });
    }

    for (final width in [400.0, 767.0, 820.0, 1280.0]) {
      testWidgets(
        'history opens in a drawer without an expanded sidebar at $width px',
        (tester) async {
          await _pump(tester, width: width, collapsed: true);
          expect(find.byType(ConversationListPane), findsNothing);
          expect(_hasDrawer(tester), width >= 768 ? isTrue : isFalse);
          await tester.tap(find.byTooltip('Open conversations'));
          await tester.pumpAndSettle();
          expect(find.byType(ConversationListPane), findsOneWidget);
          if (width >= 768) {
            expect(find.byTooltip('Expand sidebar'), findsOneWidget);
          }
        },
      );
    }

    testWidgets('expanding the rail moves history into the sidebar', (
      tester,
    ) async {
      await _pump(tester, width: 900, collapsed: true);
      expect(_hasDrawer(tester), isTrue);
      await tester.tap(find.byTooltip('Expand sidebar'));
      await tester.pumpAndSettle();
      expect(tester.takeException(), isNull);
      expect(find.byType(ConversationListPane), findsOneWidget);
      expect(_hasDrawer(tester), isFalse);
    });
  });

  group('ChatScreen thread density', () {
    testWidgets('is computed from the thread width, not the window', (
      tester,
    ) async {
      await _pump(tester, width: 900);
      final scope = find.descendant(
        of: find.byType(ChatScreen),
        matching: find.byType(ThreadDensityScope),
      );
      expect(
        tester.widget<ThreadDensityScope>(scope.first).density,
        TimelineDensity.normal,
        reason: 'the 280 px sidebar and divider leave 619 px for the thread',
      );
    });
  });
}
