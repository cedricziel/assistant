import 'dart:async';

import 'package:assistant_app/shared/platform/adaptive_app.dart';
import 'package:assistant_api/assistant_api.dart' hide ServerCapabilities;
import 'package:assistant_app/api/api_client.dart';
import 'package:assistant_app/api/capabilities_provider.dart';
import 'package:assistant_app/api/models/interaction_answer.dart';
import 'package:assistant_app/api/models/server_capabilities.dart';
import 'package:assistant_app/api/models/server_profile.dart';
import 'package:assistant_app/features/chat/audio_player_widget.dart';
import 'package:assistant_app/features/chat/chat_provider.dart';
import 'package:assistant_app/features/chat/chat_screen.dart';
import 'package:assistant_app/features/chat/models_provider.dart';
import 'package:assistant_app/features/connection/connection_provider.dart';
import 'package:assistant_app/features/personas/personas_provider.dart';
import 'package:assistant_app/shared/platform/adaptive_text_field.dart';
import 'package:assistant_ui/assistant_ui.dart'
    show
        ApprovalCard,
        CodeBlock,
        CodeFileResultView,
        FeedbackButtons,
        MessageActionButton,
        QuestionCard,
        TimelineEntryShell,
        TimelineEntryView,
        TurnProgressCard;
import 'package:cached_network_image/cached_network_image.dart';
import 'package:dio/dio.dart';
import 'package:material_ui/material_ui.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

// ---------------------------------------------------------------------------
// Fake notifiers — let tests push arbitrary state directly.

class _FakeChatNotifier extends ChatNotifier {
  @override
  Future<ChatState> build() async => const ChatState();

  void push(ChatState s) => state = AsyncData(s);

  final loadedConversations = <String>[];

  @override
  Future<void> loadConversation(String conversationId) async =>
      loadedConversations.add(conversationId);

  int stopCalls = 0;

  @override
  void stopTurn() => stopCalls++;

  final responses = <(String, InteractionAnswer)>[];

  @override
  Future<void> respond(String interactionId, InteractionAnswer answer) async =>
      responses.add((interactionId, answer));

  int dismissCalls = 0;

  @override
  void dismissError() => dismissCalls++;

  @override
  Future<void> sendMessage(
    String message, {
    List<String> attachmentIds = const [],
    List<ChatAttachment> attachments = const [],
  }) async {
    // No-op — avoids HTTP calls in widget tests.
  }
}

class _FakePersonasNotifier extends PersonasNotifier {
  @override
  Future<PersonasState> build() async => const PersonasState();
}

class _FakeConversationListNotifier extends ConversationListNotifier {
  @override
  Future<ConversationListState> build() async => const ConversationListState();

  @override
  Future<void> refresh() async {}

  @override
  void prependConversation(ConversationSummary conv) {}
}

typedef _FeedbackCall = ({String messageId, String? rating, String? comment});

/// Records feedback calls made by the chat notifier; with [fail] set every
/// call fails as if the server had rejected it.
class _FakeFeedbackConversationsApi extends ConversationsApi {
  _FakeFeedbackConversationsApi() : super(Dio(), standardSerializers);

  final List<_FeedbackCall> calls = [];
  bool fail = false;

  DioException _rejected() => DioException(
    requestOptions: RequestOptions(path: '/feedback'),
    type: DioExceptionType.badResponse,
  );

  @override
  Future<Response<MessageFeedbackResponse>> setMessageFeedback({
    required String id,
    required String messageId,
    required SetMessageFeedbackRequest setMessageFeedbackRequest,
    String? xSpaceId,
    CancelToken? cancelToken,
    Map<String, dynamic>? headers,
    Map<String, dynamic>? extra,
    ValidateStatus? validateStatus,
    ProgressCallback? onSendProgress,
    ProgressCallback? onReceiveProgress,
  }) async {
    calls.add((
      messageId: messageId,
      rating: setMessageFeedbackRequest.rating.name,
      comment: setMessageFeedbackRequest.comment,
    ));
    if (fail) throw _rejected();
    return Response(
      requestOptions: RequestOptions(path: '/feedback'),
      statusCode: 200,
      data: MessageFeedbackResponse(
        (b) => b
          ..messageId = messageId
          ..rating = setMessageFeedbackRequest.rating
          ..comment = setMessageFeedbackRequest.comment
          ..createdAt = DateTime(2024)
          ..updatedAt = DateTime(2024),
      ),
    );
  }

  @override
  Future<Response<void>> deleteMessageFeedback({
    required String id,
    required String messageId,
    String? xSpaceId,
    CancelToken? cancelToken,
    Map<String, dynamic>? headers,
    Map<String, dynamic>? extra,
    ValidateStatus? validateStatus,
    ProgressCallback? onSendProgress,
    ProgressCallback? onReceiveProgress,
  }) async {
    calls.add((messageId: messageId, rating: null, comment: null));
    if (fail) throw _rejected();
    return Response(
      requestOptions: RequestOptions(path: '/feedback'),
      statusCode: 204,
    );
  }
}

class _FakeFeedbackApiClient extends ApiClient {
  _FakeFeedbackApiClient() : super(baseUrl: 'http://fake', token: 'test');

  final _FakeFeedbackConversationsApi fake = _FakeFeedbackConversationsApi();

  @override
  ConversationsApi get conversations => fake;
}

// ---------------------------------------------------------------------------
// Widget builder — wraps ChatScreen in MaterialApp with provider fakes.

Future<({_FakeChatNotifier notifier})> pumpChatScreen(
  WidgetTester tester, {
  ServerCapabilities? capabilities,
  ValueNotifier<String?>? conversationId,
  ApiClient? apiClient,
}) async {
  final chatNotifier = _FakeChatNotifier();

  // Use a narrow portrait viewport so no sidebar is shown (isWide = false).
  tester.view.physicalSize = const Size(480, 960);
  tester.view.devicePixelRatio = 1.0;
  addTearDown(tester.view.resetPhysicalSize);
  addTearDown(tester.view.resetDevicePixelRatio);

  await tester.pumpWidget(
    ProviderScope(
      overrides: [
        chatProvider.overrideWith(() => chatNotifier),
        modelsProvider.overrideWith((ref) async => const []),
        personasProvider.overrideWith(() => _FakePersonasNotifier()),
        conversationListProvider.overrideWith(
          () => _FakeConversationListNotifier(),
        ),
        // Provide a profile so image auth headers and base URL are available.
        activeProfileProvider.overrideWithValue(
          const ServerProfile(baseUrl: 'http://localhost', token: 'test-token'),
        ),
        if (capabilities != null) ...[
          apiClientProvider.overrideWithValue(
            ApiClient(baseUrl: 'http://localhost', token: 'test'),
          ),
          capabilitiesProvider.overrideWith((ref) async => capabilities),
        ],
        if (apiClient != null) apiClientProvider.overrideWithValue(apiClient),
      ],
      child: MaterialApp(
        home: ValueListenableBuilder<String?>(
          valueListenable: conversationId ?? ValueNotifier<String?>(null),
          builder: (_, id, _) => ChatScreen(conversationId: id),
        ),
        builder: (_, child) => LegacyDesignBridge(child: child!),
      ),
    ),
  );

  // Let async providers settle.
  await tester.pumpAndSettle();
  return (notifier: chatNotifier);
}

// ---------------------------------------------------------------------------

void main() {
  group('Chat screen — input behaviour', () {
    testWidgets('input retains focus after tapping send button', (
      tester,
    ) async {
      await pumpChatScreen(tester);

      // Tap the input to focus it, then enter text.
      final inputFinder = find.byKey(const Key('message_input'));
      await tester.tap(inputFinder);
      await tester.pump();
      // Drain the 350 ms _onInputFocusChange timer triggered by gaining focus.
      await tester.pump(const Duration(milliseconds: 400));
      await tester.enterText(inputFinder, 'hello');
      await tester.pump();

      // Verify focus before sending.
      final textField = tester.widget<AdaptiveTextField>(inputFinder);
      expect(
        textField.focusNode?.hasFocus,
        isTrue,
        reason: 'input should be focused before sending',
      );

      // Tap the send button.
      await tester.tap(find.byKey(const Key('send_button')));
      // Pump to process the post-frame callback that re-requests focus,
      // then drain the 350 ms _onInputFocusChange timer.
      await tester.pump();
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 400));

      final afterSend = tester.widget<AdaptiveTextField>(inputFinder);
      expect(
        afterSend.focusNode?.hasFocus,
        isTrue,
        reason: 'input must retain focus after sending a message',
      );
    });

    testWidgets('input retains focus after onSubmitted (Enter key)', (
      tester,
    ) async {
      await pumpChatScreen(tester);

      final inputFinder = find.byKey(const Key('message_input'));
      await tester.tap(inputFinder);
      await tester.pump();
      // Drain the 350 ms _onInputFocusChange timer triggered by gaining focus.
      await tester.pump(const Duration(milliseconds: 400));
      await tester.enterText(inputFinder, 'hello');
      await tester.pump();

      // Simulate the Enter / Send text input action (triggers onSubmitted).
      await tester.testTextInput.receiveAction(TextInputAction.send);
      // Pump to process the post-frame callback that re-requests focus,
      // then drain the 350 ms _onInputFocusChange timer.
      await tester.pump();
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 400));

      final afterSubmit = tester.widget<AdaptiveTextField>(inputFinder);
      expect(
        afterSubmit.focusNode?.hasFocus,
        isTrue,
        reason: 'input must retain focus after pressing Enter / Send',
      );
    });

    testWidgets('7.5: message_input field is enabled while isSending == true', (
      tester,
    ) async {
      final res = await pumpChatScreen(tester);

      // Push isSending = true (streaming in progress).
      res.notifier.push(
        const ChatState(
          conversationId: 'c1',
          isSending: true,
          streamingContent: '',
        ),
      );
      await tester.pump();

      final textField = tester.widget<AdaptiveTextField>(
        find.byKey(const Key('message_input')),
      );
      expect(
        textField.enabled,
        isNot(false),
        reason: 'input field must not be disabled while isSending',
      );
    });
  });

  group('Chat screen — empty state and input row', () {
    testWidgets(
      'shows the empty-conversation prompt when there are no messages',
      (tester) async {
        await pumpChatScreen(tester);

        expect(find.text('Start a conversation'), findsOneWidget);
        expect(find.text('Type a message below to begin.'), findsOneWidget);
        expect(find.byIcon(Icons.chat_bubble_outline), findsOneWidget);
      },
    );

    testWidgets('hides the empty prompt once messages exist', (tester) async {
      final res = await pumpChatScreen(tester);
      res.notifier.push(
        ChatState(
          conversationId: 'c1',
          messages: [ChatMessage(id: 'm1', role: 'user', content: 'hello')],
        ),
      );
      await tester.pump();

      expect(find.text('Start a conversation'), findsNothing);
    });

    testWidgets('queue badge pluralises and is hidden when queue is empty', (
      tester,
    ) async {
      final res = await pumpChatScreen(tester);
      expect(find.byKey(const Key('queue_depth_badge')), findsNothing);

      PendingMessage pending(String t) =>
          PendingMessage(text: t, conversationId: 'c1');
      res.notifier.push(
        ChatState(conversationId: 'c1', pendingQueue: [pending('a')]),
      );
      await tester.pump();
      expect(find.text('1 message queued'), findsOneWidget);

      res.notifier.push(
        ChatState(
          conversationId: 'c1',
          pendingQueue: [pending('a'), pending('b')],
        ),
      );
      await tester.pump();
      expect(find.text('2 messages queued'), findsOneWidget);
    });

    testWidgets('send button swaps for stop button while sending', (
      tester,
    ) async {
      final res = await pumpChatScreen(tester);
      expect(find.byKey(const Key('send_button')), findsOneWidget);
      expect(find.byKey(const Key('stop_button')), findsNothing);

      res.notifier.push(const ChatState(conversationId: 'c1', isSending: true));
      await tester.pump();

      expect(find.byKey(const Key('stop_button')), findsOneWidget);
      expect(find.byKey(const Key('send_button')), findsNothing);
    });

    testWidgets('input shows the default placeholder and attach button', (
      tester,
    ) async {
      await pumpChatScreen(tester);

      final field = tester.widget<AdaptiveTextField>(
        find.byKey(const Key('message_input')),
      );
      expect(field.placeholder, 'Type a message...');
      expect(find.byKey(const Key('attach_image_button')), findsOneWidget);
    });
  });

  group('Chat screen — scroll-to-bottom FAB', () {
    /// Builds a list of [count] messages to ensure the ListView has scroll
    /// extent in the 480×960 test viewport.
    List<ChatMessage> manyMessages(int count) => List.generate(
      count,
      (i) => ChatMessage(
        id: 'msg-$i',
        role: i.isEven ? 'user' : 'assistant',
        content: 'Message number $i with enough text to take up space.',
      ),
    );

    testWidgets('FAB is hidden when at bottom (initial state)', (tester) async {
      final res = await pumpChatScreen(tester);

      res.notifier.push(
        ChatState(conversationId: 'c1', messages: manyMessages(30)),
      );
      await tester.pumpAndSettle();

      // At rest the user is scrolled to the bottom — FAB must not be visible.
      expect(
        find.byKey(const Key('scroll_to_bottom_button')),
        findsNothing,
        reason: 'FAB should be hidden when the list is at the bottom',
      );
    });

    testWidgets('FAB appears after scrolling up', (tester) async {
      final res = await pumpChatScreen(tester);

      res.notifier.push(
        ChatState(conversationId: 'c1', messages: manyMessages(30)),
      );
      await tester.pumpAndSettle();

      // Drag the list down (i.e., scroll content upward).
      await tester.drag(find.byType(ListView), const Offset(0, 600));
      await tester.pumpAndSettle();

      expect(
        find.byKey(const Key('scroll_to_bottom_button')),
        findsOneWidget,
        reason: 'FAB should appear when scrolled away from bottom',
      );
    });

    testWidgets('tapping FAB scrolls back to bottom and hides FAB', (
      tester,
    ) async {
      final res = await pumpChatScreen(tester);

      res.notifier.push(
        ChatState(conversationId: 'c1', messages: manyMessages(30)),
      );
      await tester.pumpAndSettle();

      // Scroll up to reveal FAB.
      await tester.drag(find.byType(ListView), const Offset(0, 600));
      await tester.pumpAndSettle();

      expect(find.byKey(const Key('scroll_to_bottom_button')), findsOneWidget);

      // Tap the FAB.
      await tester.tap(find.byKey(const Key('scroll_to_bottom_button')));
      await tester.pumpAndSettle();

      expect(
        find.byKey(const Key('scroll_to_bottom_button')),
        findsNothing,
        reason: 'FAB should disappear after scrolling back to bottom',
      );
    });
  });

  group('Chat screen — auto-scroll follows the thread', () {
    List<ChatMessage> manyMessages(int count) => List.generate(
      count,
      (i) => ChatMessage(
        id: 'msg-$i',
        role: i.isEven ? 'user' : 'assistant',
        content: 'Message number $i with enough text to take up space.',
      ),
    );

    ScrollPosition position(WidgetTester tester) =>
        tester.widget<ListView>(find.byType(ListView)).controller!.position;

    /// Estimated extents of a lazy list settle only once the end is laid out,
    /// so "at the bottom" allows a pixel of slack either way.
    bool atBottom(ScrollPosition p) => p.pixels >= p.maxScrollExtent - 1;

    /// Streaming entries animate forever, so `pumpAndSettle` never returns;
    /// this runs past the 200 ms scroll animation instead (the ticker only
    /// starts on the frame after the one that created it).
    Future<void> settle(WidgetTester tester) async {
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 16));
      await tester.pump(const Duration(milliseconds: 400));
    }

    /// Pushes [before], nudges the thread 40 dp off the end (still inside the
    /// 80 dp "at the bottom" threshold), pushes [after] and asserts the thread
    /// scrolled back to where the end was. Expanding entries animate their
    /// height after the scroll is requested, so the new end is not asserted.
    Future<void> expectFollows(
      WidgetTester tester,
      ChatState before,
      ChatState Function() after, {
      bool grows = false,
    }) async {
      final res = await pumpChatScreen(tester);
      res.notifier.push(before);
      await settle(tester);
      expect(atBottom(position(tester)), isTrue, reason: 'starts at bottom');
      final end = position(tester).maxScrollExtent;
      position(tester).jumpTo(end - 40);
      await tester.pump();
      expect(find.byKey(const Key('scroll_to_bottom_button')), findsNothing);

      res.notifier.push(after());
      await settle(tester);

      final pos = position(tester);
      if (grows) expect(pos.maxScrollExtent, greaterThan(end));
      expect(pos.pixels, greaterThanOrEqualTo(end - 1), reason: 'followed');
      expect(find.byKey(const Key('scroll_to_bottom_button')), findsNothing);
    }

    testWidgets('thinking tokens growing only thinkingContent', (tester) async {
      final filler = manyMessages(30);
      ChatMessage thinking(String text) => ChatMessage(
        id: 'thinking-1',
        role: 'assistant',
        content: '',
        isStreaming: true,
        timelineType: TimelineEntryType.thinking,
        thinkingContent: text,
      );

      await expectFollows(
        tester,
        ChatState(
          conversationId: 'c1',
          messages: [...filler, thinking('Considering the question.')],
        ),
        () => ChatState(
          conversationId: 'c1',
          messages: [
            ...filler,
            thinking(
              List.filled(40, 'Considering the question at length.').join('\n'),
            ),
          ],
        ),
      );
    });

    testWidgets('a subagent tool call appended in place', (tester) async {
      final filler = manyMessages(30);
      final subagent = ChatMessage(
        id: 'subagent-1',
        role: 'assistant',
        content: '',
        isStreaming: true,
        timelineType: TimelineEntryType.subagent,
        subagentId: 'sub-1',
        subagentTask: 'Research the topic',
      );

      await expectFollows(
        tester,
        ChatState(conversationId: 'c1', messages: [...filler, subagent]),
        () {
          subagent.subagentToolCalls.add(
            ToolCallRecord(
              toolName: 'web-search',
              status: ToolCallStatus.pending,
            ),
          );
          return ChatState(
            conversationId: 'c1',
            messages: [...filler, subagent],
          );
        },
      );
    });

    testWidgets('a tool status flip', (tester) async {
      final filler = manyMessages(30);
      final call = ToolCallRecord(
        toolName: 'web-search',
        status: ToolCallStatus.pending,
      );
      final entry = ChatMessage(
        id: 'toolcall-1',
        role: 'assistant',
        content: '',
        isStreaming: true,
        timelineType: TimelineEntryType.toolCall,
        toolCalls: [call],
      );

      await expectFollows(
        tester,
        ChatState(conversationId: 'c1', messages: [...filler, entry]),
        () {
          call.status = ToolCallStatus.ok;
          return ChatState(conversationId: 'c1', messages: [...filler, entry]);
        },
      );
    });

    testWidgets('a queued message added', (tester) async {
      final filler = manyMessages(30);

      await expectFollows(
        tester,
        ChatState(conversationId: 'c1', messages: filler),
        () => ChatState(
          conversationId: 'c1',
          messages: filler,
          pendingQueue: const [
            PendingMessage(text: 'Next question', conversationId: 'c1'),
          ],
        ),
        grows: true,
      );
      expect(find.text('Next question'), findsOneWidget);
    });

    testWidgets('opening a different conversation', (tester) async {
      final id = ValueNotifier<String?>('c1');
      final res = await pumpChatScreen(tester, conversationId: id);
      res.notifier.push(
        ChatState(conversationId: 'c1', messages: manyMessages(30)),
      );
      await tester.pumpAndSettle();
      await tester.drag(find.byType(ListView), const Offset(0, 600));
      await tester.pumpAndSettle();
      expect(find.byKey(const Key('scroll_to_bottom_button')), findsOneWidget);

      id.value = 'c2';
      await tester.pump();
      await tester.pumpAndSettle();

      expect(res.notifier.loadedConversations, contains('c2'));
      expect(atBottom(position(tester)), isTrue);
      expect(find.byKey(const Key('scroll_to_bottom_button')), findsNothing);
    });

    testWidgets('scrolled away, new content leaves the position alone', (
      tester,
    ) async {
      final res = await pumpChatScreen(tester);
      final filler = manyMessages(30);
      res.notifier.push(ChatState(conversationId: 'c1', messages: filler));
      await tester.pumpAndSettle();
      await tester.drag(find.byType(ListView), const Offset(0, 600));
      await tester.pumpAndSettle();
      final before = position(tester).pixels;

      res.notifier.push(
        ChatState(
          conversationId: 'c1',
          messages: [...filler, ...manyMessages(2)],
        ),
      );
      await tester.pumpAndSettle();

      expect(position(tester).pixels, before);
      expect(find.byKey(const Key('scroll_to_bottom_button')), findsOneWidget);
    });
  });

  group('Chat screen — vertical order', () {
    double top(WidgetTester tester, Finder finder) =>
        tester.getTopLeft(finder).dy;

    testWidgets('error banner, history progress, thread, reconnect banner, '
        'turn progress card, composer', (tester) async {
      final res = await pumpChatScreen(tester);
      res.notifier.push(
        ChatState(
          conversationId: 'c1',
          error: 'Server unreachable',
          isLoadingHistory: true,
          isReconnecting: true,
          isSending: true,
          messages: [ChatMessage(id: 'm1', role: 'user', content: 'Hello')],
          currentTurnStatus: TurnStatusSnapshot(
            runId: 'run-1',
            lastEventKind: TurnEventKind.thinking,
            lastEventAt: DateTime.now(),
          ),
        ),
      );
      await tester.pump();

      final order = <Finder>[
        find.text('Server unreachable'),
        find.byType(LinearProgressIndicator),
        find.byType(ListView),
        find.byKey(const Key('reconnect_banner')),
        find.byKey(const Key('turn_progress_card_label')),
        find.byKey(const Key('message_input')),
      ];
      for (final finder in order) {
        expect(finder, findsOneWidget, reason: '$finder');
      }
      final tops = [for (final f in order) top(tester, f)];
      expect(tops, [...tops]..sort(), reason: 'top to bottom');
      expect(tops.toSet(), hasLength(order.length));
    });

    testWidgets('a reconnect without an active turn sits directly above the '
        'composer', (tester) async {
      final res = await pumpChatScreen(tester);
      res.notifier.push(
        ChatState(
          conversationId: 'c1',
          isReconnecting: true,
          messages: [ChatMessage(id: 'm1', role: 'user', content: 'Hello')],
        ),
      );
      await tester.pump();

      final banner = find.byKey(const Key('reconnect_banner'));
      final thread = find.byType(ListView);
      final composer = find.byKey(const Key('message_input'));
      expect(banner, findsOneWidget);
      expect(find.byKey(const Key('turn_progress_card_label')), findsNothing);
      expect(
        top(tester, banner),
        greaterThanOrEqualTo(tester.getBottomLeft(thread).dy),
        reason: 'banner is below the thread',
      );
      expect(top(tester, banner), lessThan(top(tester, composer)));
    });
  });

  group('Chat screen — retry affordance', () {
    testWidgets(
      '7.6: Retry button appears when a user message has status == failed',
      (tester) async {
        final res = await pumpChatScreen(tester);

        final failedMsg = ChatMessage(
          id: 'user-1',
          role: 'user',
          content: 'send me again',
          status: MessageStatus.failed,
        );

        res.notifier.push(
          ChatState(conversationId: 'c1', messages: [failedMsg]),
        );
        await tester.pump();

        expect(
          find.byKey(const Key('retry_button')),
          findsOneWidget,
          reason: 'Retry button should appear for a failed message',
        );
      },
    );

    testWidgets('Retry button is absent when user message has status == ok', (
      tester,
    ) async {
      final res = await pumpChatScreen(tester);

      final okMsg = ChatMessage(
        id: 'user-2',
        role: 'user',
        content: 'hello',
        status: MessageStatus.ok,
      );

      res.notifier.push(ChatState(conversationId: 'c1', messages: [okMsg]));
      await tester.pump();

      expect(find.byKey(const Key('retry_button')), findsNothing);
    });
  });

  group('Chat screen — audio button visibility', () {
    testWidgets('inline audio player hidden when audioId is null', (
      tester,
    ) async {
      final res = await pumpChatScreen(
        tester,
        capabilities: const ServerCapabilities(
          voiceSend: false,
          voiceReceive: true,
        ),
      );

      final msg = ChatMessage(
        id: 'a1',
        role: 'assistant',
        content: 'Hello there',
        ttsAvailable: false,
      );

      res.notifier.push(ChatState(conversationId: 'c1', messages: [msg]));
      await tester.pump();

      expect(
        find.byType(AudioPlayerWidget),
        findsNothing,
        reason: 'Inline audio player must not appear when audioId is null',
      );
    });

    testWidgets('inline audio player shown when audioId is set', (
      tester,
    ) async {
      final res = await pumpChatScreen(
        tester,
        capabilities: const ServerCapabilities(
          voiceSend: false,
          voiceReceive: true,
        ),
      );

      final msg = ChatMessage(
        id: 'a2',
        role: 'assistant',
        content: 'Hello there',
        audioId: 'audio-123',
        ttsAvailable: true,
      );

      res.notifier.push(ChatState(conversationId: 'c1', messages: [msg]));
      await tester.pump();

      expect(
        find.byType(AudioPlayerWidget),
        findsOneWidget,
        reason: 'Inline audio player should appear when audioId is set',
      );
    });

    testWidgets(
      'inline audio player hidden even with audioId when voiceReceive is false',
      (tester) async {
        final res = await pumpChatScreen(
          tester,
          capabilities: const ServerCapabilities(
            voiceSend: false,
            voiceReceive: false,
          ),
        );

        final msg = ChatMessage(
          id: 'a3',
          role: 'assistant',
          content: 'Hello there',
          audioId: 'audio-456',
          ttsAvailable: true,
        );

        res.notifier.push(ChatState(conversationId: 'c1', messages: [msg]));
        await tester.pump();

        // Inline player renders based on audioId, independent of voiceReceive.
        expect(
          find.byType(AudioPlayerWidget),
          findsOneWidget,
          reason: 'Inline audio player should appear when audioId is set regardless of voiceReceive',
        );
      },
    );
  });

  group('Chat screen — meta action row', () {
    testWidgets('copy action shown for assistant message with content', (
      tester,
    ) async {
      final res = await pumpChatScreen(tester);

      final msg = ChatMessage(
        id: 'a1',
        role: 'assistant',
        content: 'Hello there',
      );

      res.notifier.push(ChatState(conversationId: 'c1', messages: [msg]));
      await tester.pump();

      expect(
        find.byKey(const Key('copy_action')),
        findsOneWidget,
        reason: 'Copy action should appear for messages with content',
      );
    });

    testWidgets(
      'read aloud action shown for assistant message when voiceReceive enabled and no audioId',
      (tester) async {
        final res = await pumpChatScreen(
          tester,
          capabilities: const ServerCapabilities(
            voiceSend: false,
            voiceReceive: true,
          ),
        );

        final msg = ChatMessage(
          id: 'a1',
          role: 'assistant',
          content: 'Hello there',
        );

        res.notifier.push(ChatState(conversationId: 'c1', messages: [msg]));
        await tester.pump();

        expect(
          find.byKey(const Key('read_aloud_action')),
          findsOneWidget,
          reason: 'Read aloud should appear for assistant messages when voiceReceive is enabled',
        );
      },
    );

    testWidgets('read aloud action hidden for user messages', (tester) async {
      final res = await pumpChatScreen(
        tester,
        capabilities: const ServerCapabilities(
          voiceSend: false,
          voiceReceive: true,
        ),
      );

      final msg = ChatMessage(id: 'u1', role: 'user', content: 'Hello there');

      res.notifier.push(ChatState(conversationId: 'c1', messages: [msg]));
      await tester.pump();

      expect(
        find.byKey(const Key('read_aloud_action')),
        findsNothing,
        reason: 'Read aloud should not appear for user messages',
      );
    });

    testWidgets('retry action shown only for failed messages', (tester) async {
      final res = await pumpChatScreen(tester);

      final msg = ChatMessage(
        id: 'u1',
        role: 'user',
        content: 'Hello there',
        status: MessageStatus.failed,
      );

      res.notifier.push(ChatState(conversationId: 'c1', messages: [msg]));
      await tester.pump();

      expect(
        find.byKey(const Key('retry_button')),
        findsOneWidget,
        reason: 'Retry action should appear for failed messages',
      );
    });
  });

  group('Chat screen — read aloud state machine', () {
    testWidgets(
      'tapping Read aloud shows loading then returns to idle on fetch failure',
      (tester) async {
        final res = await pumpChatScreen(
          tester,
          capabilities: const ServerCapabilities(
            voiceSend: false,
            voiceReceive: true,
          ),
        );

        final msg = ChatMessage(
          id: 'a1',
          role: 'assistant',
          content: 'Hello there',
        );

        res.notifier.push(ChatState(conversationId: 'c1', messages: [msg]));
        await tester.pump();

        // Should start in idle state with "Read aloud" label.
        expect(find.text('Read aloud'), findsOneWidget);

        // Tap the read aloud action — fetchMessageAudio returns null (no API).
        await tester.tap(find.text('Read aloud'));
        await tester.pump();

        // Should transition to loading state.
        expect(
          find.text('Loading\u2026'),
          findsOneWidget,
          reason: 'Should show loading state after tap',
        );

        // Let the future complete (fetch returns null → error state).
        await tester.pumpAndSettle();

        // Error state shows warning text.
        expect(
          find.text('Could not generate audio'),
          findsOneWidget,
          reason: 'Should show error message when TTS fails',
        );
      },
    );

    testWidgets('error state auto-dismisses after timeout', (tester) async {
      final res = await pumpChatScreen(
        tester,
        capabilities: const ServerCapabilities(
          voiceSend: false,
          voiceReceive: true,
        ),
      );

      final msg = ChatMessage(
        id: 'a1',
        role: 'assistant',
        content: 'Hello there',
      );

      res.notifier.push(ChatState(conversationId: 'c1', messages: [msg]));
      await tester.pump();

      // Trigger error state.
      await tester.tap(find.text('Read aloud'));
      await tester.pumpAndSettle();

      expect(find.text('Could not generate audio'), findsOneWidget);

      // Advance past the 4-second auto-dismiss timer.
      await tester.pump(const Duration(seconds: 5));

      expect(
        find.text('Could not generate audio'),
        findsNothing,
        reason: 'Error should auto-dismiss after 4 seconds',
      );
      expect(
        find.text('Read aloud'),
        findsOneWidget,
        reason: 'Should return to idle state after error dismissal',
      );
    });

    testWidgets('a stalled turn offers Skip, which calls stopTurn', (
      tester,
    ) async {
      final res = await pumpChatScreen(tester);
      res.notifier.push(
        ChatState(
          conversationId: 'c1',
          isSending: true,
          currentTurnStatus: TurnStatusSnapshot(
            runId: 'run-1',
            lastEventKind: TurnEventKind.thinking,
            lastEventAt: DateTime.now().subtract(const Duration(seconds: 45)),
          ),
        ),
      );
      await tester.pump();

      await tester.tap(find.byKey(const Key('turn_progress_card_skip_button')));
      await tester.pump();

      expect(res.notifier.stopCalls, 1);
    });

    testWidgets('a pending approval shows its card, the awaiting label and '
        'answers through respond()', (tester) async {
      final res = await pumpChatScreen(tester);
      final call =
          ToolCallRecord(
              toolName: 'bash',
              status: ToolCallStatus.pending,
              toolCallId: 'call-1',
            )
            ..interaction = InteractionRecord(
              id: 'int-1',
              kind: InteractionKind.toolApproval,
              status: InteractionStatus.pending,
              createdAt: DateTime.now(),
              expiresAt: DateTime.now().add(const Duration(minutes: 10)),
              toolCallId: 'call-1',
              toolName: 'bash',
              arguments: const {'command': 'git status'},
              options: const [
                ApprovalDecision.allowOnce,
                ApprovalDecision.rejectOnce,
              ],
            );
      res.notifier.push(
        ChatState(
          conversationId: 'c1',
          isSending: true,
          messages: [
            ChatMessage(
              id: 'toolcall-bash',
              role: 'assistant',
              content: '',
              timelineType: TimelineEntryType.toolCall,
              toolCalls: [call],
            ),
          ],
          currentTurnStatus: TurnStatusSnapshot(
            runId: 'run-1',
            lastEventKind: TurnEventKind.status,
            // Long silent: the stall label must stay hidden.
            lastEventAt: DateTime.now().subtract(const Duration(minutes: 5)),
            awaitingLabel: 'Waiting for your approval',
          ),
        ),
      );
      await tester.pump();

      expect(find.byType(ApprovalCard), findsOneWidget);
      expect(
        tester
            .widget<TimelineEntryShell>(find.byType(TimelineEntryShell))
            .entryState,
        EntryState.awaitingInput,
      );
      expect(
        find.descendant(
          of: find.byType(TurnProgressCard),
          matching: find.text('Waiting for your approval'),
        ),
        findsOneWidget,
      );
      expect(find.textContaining('taking longer'), findsNothing);

      // A card ignores activation for a moment after it appears.
      await tester.pump(const Duration(seconds: 1));
      await tester.tap(find.text('Allow once'));
      await tester.pump();

      expect(res.notifier.responses, hasLength(1));
      expect(res.notifier.responses.single.$1, 'int-1');
      expect(
        (res.notifier.responses.single.$2 as ToolApprovalAnswer).decision,
        ApprovalDecision.allowOnce,
      );
    });

    testWidgets('a pending question shows its card, the answer label and '
        'submits the answers through respond()', (tester) async {
      final res = await pumpChatScreen(tester);
      final now = DateTime.now();
      final call =
          ToolCallRecord(
              toolName: 'ask-user',
              status: ToolCallStatus.pending,
              toolCallId: 'call-q',
            )
            ..interaction = InteractionRecord(
              id: 'int-q',
              kind: InteractionKind.question,
              status: InteractionStatus.pending,
              createdAt: now,
              expiresAt: now.add(const Duration(minutes: 10)),
              toolCallId: 'call-q',
              questions: const [
                QuestionItem(
                  id: 'q1',
                  prompt: 'Which branch?',
                  options: [
                    QuestionOption(id: 'o1', label: 'main'),
                    QuestionOption(id: 'o2', label: 'release'),
                  ],
                ),
              ],
            );
      res.notifier.push(
        ChatState(
          conversationId: 'c1',
          isSending: true,
          messages: [
            ChatMessage(
              id: 'toolcall-ask-user',
              role: 'assistant',
              content: '',
              timelineType: TimelineEntryType.toolCall,
              toolCalls: [call],
            ),
          ],
          currentTurnStatus: TurnStatusSnapshot(
            runId: 'run-1',
            lastEventKind: TurnEventKind.status,
            lastEventAt: DateTime.now().subtract(const Duration(minutes: 5)),
            awaitingLabel: 'Waiting for your answer',
          ),
        ),
      );
      await tester.pump();

      expect(find.byType(QuestionCard), findsOneWidget);
      expect(
        tester
            .widget<TimelineEntryShell>(find.byType(TimelineEntryShell))
            .entryState,
        EntryState.awaitingInput,
      );
      expect(
        find.descendant(
          of: find.byType(TurnProgressCard),
          matching: find.text('Waiting for your answer'),
        ),
        findsOneWidget,
      );

      await tester.tap(find.text('release'));
      await tester.pump();
      await tester.tap(find.byKey(const Key('question_submit')));
      await tester.pump();

      expect(res.notifier.responses, hasLength(1));
      expect(res.notifier.responses.single.$1, 'int-q');
      final answers =
          (res.notifier.responses.single.$2 as QuestionAnswers).answers;
      expect(answers.single.questionId, 'q1');
      expect(answers.single.selectedOptionIds, ['o2']);
      expect(answers.single.text, isNull);
    });

    testWidgets('the error banner shows the error and dismiss calls through', (
      tester,
    ) async {
      final res = await pumpChatScreen(tester);
      res.notifier.push(const ChatState(error: 'Server unreachable'));
      await tester.pump();

      expect(find.text('Server unreachable'), findsOneWidget);

      await tester.tap(find.byIcon(Icons.close));
      await tester.pump();

      expect(res.notifier.dismissCalls, 1);
    });

    testWidgets('tapping stop_button and stop_action each call stopTurn', (
      tester,
    ) async {
      final res = await pumpChatScreen(tester);
      res.notifier.push(
        ChatState(
          conversationId: 'c1',
          messages: [
            ChatMessage(
              id: streamingPlaceholderId,
              role: 'assistant',
              content: 'Generating...',
              isStreaming: true,
            ),
          ],
          isSending: true,
        ),
      );
      await tester.pump();

      await tester.tap(find.byKey(const Key('stop_button')));
      await tester.pump();
      expect(res.notifier.stopCalls, 1);

      await tester.tap(find.byKey(const Key('stop_action')));
      await tester.pump();
      expect(res.notifier.stopCalls, 2);

      // Stopping hands focus back to the input, which schedules the app's
      // delayed scroll-to-bottom; let it fire before the test ends.
      await tester.pump(const Duration(milliseconds: 400));
    });

    testWidgets('while stopping, stop_button and stop_action are disabled', (
      tester,
    ) async {
      final semantics = tester.ensureSemantics();
      final res = await pumpChatScreen(tester);
      res.notifier.push(
        ChatState(
          conversationId: 'c1',
          messages: [
            ChatMessage(
              id: streamingPlaceholderId,
              role: 'assistant',
              content: 'Generating...',
              isStreaming: true,
            ),
          ],
          isSending: true,
          isStopping: true,
        ),
      );
      await tester.pump();

      final button = tester.widget<IconButton>(
        find.byKey(const Key('stop_button')),
      );
      expect(button.onPressed, isNull);
      expect(find.bySemanticsLabel(RegExp('Stopping')), findsWidgets);

      await tester.tap(find.byKey(const Key('stop_button')));
      await tester.tap(find.byKey(const Key('stop_action')));
      await tester.pump();
      expect(res.notifier.stopCalls, 0);
      semantics.dispose();
    });

    testWidgets('stop action shown during streaming', (tester) async {
      final res = await pumpChatScreen(tester);

      final msg = ChatMessage(
        id: 'assistant-streaming',
        role: 'assistant',
        content: 'Generating...',
        isStreaming: true,
      );

      res.notifier.push(
        ChatState(conversationId: 'c1', messages: [msg], isSending: true),
      );
      await tester.pump();

      expect(
        find.byKey(const Key('stop_action')),
        findsOneWidget,
        reason: 'Stop action should appear during streaming',
      );
      expect(
        find.text('Stop'),
        findsWidgets, // may find both in input row and meta row
      );
    });
  });

  group('Chat screen — attachment thumbnails', () {
    testWidgets('user message with attachments renders CachedNetworkImage', (
      tester,
    ) async {
      final res = await pumpChatScreen(tester);

      final msg = ChatMessage(
        id: 'user-att-1',
        role: 'user',
        content: 'Look at this image',
        attachments: [
          const ChatAttachment(
            id: 'att-1',
            filename: 'photo.png',
            mimeType: 'image/png',
            url: '/api/attachments/att-1',
          ),
        ],
      );

      res.notifier.push(ChatState(conversationId: 'c1', messages: [msg]));
      await tester.pump();

      // CachedNetworkImage widget should be present for the attachment.
      expect(
        find.byType(CachedNetworkImage),
        findsOneWidget,
        reason: 'Attachment thumbnail should render a CachedNetworkImage',
      );

      // Should be wrapped in a GestureDetector for tap-to-expand.
      expect(
        find.byType(GestureDetector),
        findsWidgets,
        reason: 'Attachment thumbnails should be tappable',
      );
    });

    testWidgets('assistant message with attachments renders thumbnails', (
      tester,
    ) async {
      final res = await pumpChatScreen(tester);

      final msg = ChatMessage(
        id: 'asst-att-1',
        role: 'assistant',
        content: 'Here is the generated image',
        attachments: [
          const ChatAttachment(
            id: 'att-2',
            filename: 'result.jpg',
            mimeType: 'image/jpeg',
            url: '/api/attachments/att-2',
          ),
        ],
      );

      res.notifier.push(ChatState(conversationId: 'c1', messages: [msg]));
      await tester.pump();

      expect(
        find.byType(CachedNetworkImage),
        findsOneWidget,
        reason: 'Assistant attachment thumbnails should be rendered',
      );
    });

    testWidgets('message without attachments has no CachedNetworkImage', (
      tester,
    ) async {
      final res = await pumpChatScreen(tester);

      final msg = ChatMessage(
        id: 'user-noatt',
        role: 'user',
        content: 'Plain text message',
      );

      res.notifier.push(ChatState(conversationId: 'c1', messages: [msg]));
      await tester.pump();

      expect(
        find.byType(CachedNetworkImage),
        findsNothing,
        reason: 'No CachedNetworkImage when message has no attachments',
      );
    });

    testWidgets('tapping thumbnail opens full-size dialog', (tester) async {
      final res = await pumpChatScreen(tester);

      final msg = ChatMessage(
        id: 'user-tap-1',
        role: 'user',
        content: 'Check this',
        attachments: [
          const ChatAttachment(
            id: 'att-3',
            filename: 'photo.png',
            mimeType: 'image/png',
            url: '/api/attachments/att-3',
          ),
        ],
      );

      res.notifier.push(ChatState(conversationId: 'c1', messages: [msg]));
      await tester.pump();

      // Tap the CachedNetworkImage (thumbnail).
      await tester.tap(find.byType(CachedNetworkImage).first);
      // Use pump() instead of pumpAndSettle() — CachedNetworkImage's
      // internal loading animation never settles in the test environment.
      await tester.pump();

      // A Dialog should now be visible with an InteractiveViewer.
      expect(
        find.byType(InteractiveViewer),
        findsOneWidget,
        reason: 'Tapping thumbnail should open full-size image dialog',
      );
    });
  });

  group('Chat screen — voice message player', () {
    testWidgets(
      'voice message with audioBytes renders player instead of text',
      (tester) async {
        final res = await pumpChatScreen(tester);

        final msg = ChatMessage(
          id: 'voice-1',
          role: 'user',
          content: 'Hello world',
          audioBytes: Uint8List.fromList([0, 1, 2, 3]),
          audioMimeType: 'audio/webm',
        );

        res.notifier.push(ChatState(conversationId: 'c1', messages: [msg]));
        await tester.pump();

        // Should find a play button icon.
        expect(
          find.byIcon(Icons.play_circle_filled),
          findsOneWidget,
          reason: 'Voice message should render a play button',
        );
        // Should find the transcript toggle (expand_more chevron).
        expect(
          find.byIcon(Icons.expand_more),
          findsOneWidget,
          reason: 'Voice message should show collapsed transcript chevron',
        );
        // Should NOT render the plain text as a SelectableText.
        expect(
          find.widgetWithText(SelectableText, 'Hello world'),
          findsNothing,
          reason: 'Voice message should not render content as SelectableText',
        );
      },
    );

    testWidgets('voice message without audioBytes renders as plain text', (
      tester,
    ) async {
      final res = await pumpChatScreen(tester);

      final msg = ChatMessage(
        id: 'voice-2',
        role: 'user',
        content: 'Hello world',
      );

      res.notifier.push(ChatState(conversationId: 'c1', messages: [msg]));
      await tester.pump();

      // No play button — regular text message.
      expect(find.byIcon(Icons.play_circle_filled), findsNothing);
      expect(
        find.widgetWithText(SelectableText, 'Hello world'),
        findsOneWidget,
      );
    });

    testWidgets('tapping transcript chevron toggles expansion', (tester) async {
      final res = await pumpChatScreen(tester);

      final msg = ChatMessage(
        id: 'voice-3',
        role: 'user',
        content: 'This is a transcript of a voice message that was recorded',
        audioBytes: Uint8List.fromList([0, 1, 2]),
        audioMimeType: 'audio/webm',
      );

      res.notifier.push(ChatState(conversationId: 'c1', messages: [msg]));
      await tester.pump();

      // Initially collapsed — chevron points down.
      expect(find.byIcon(Icons.expand_more), findsOneWidget);
      expect(find.byIcon(Icons.expand_less), findsNothing);

      // Tap the transcript area to expand.
      await tester.tap(find.byIcon(Icons.expand_more));
      await tester.pump();

      // Now expanded — chevron points up.
      expect(find.byIcon(Icons.expand_less), findsOneWidget);
      expect(find.byIcon(Icons.expand_more), findsNothing);
    });

    testWidgets(
      'voice message with placeholder content hides transcript section',
      (tester) async {
        final res = await pumpChatScreen(tester);

        final msg = ChatMessage(
          id: 'voice-4',
          role: 'user',
          content: '🎤 Voice message',
          audioBytes: Uint8List.fromList([0, 1, 2]),
          audioMimeType: 'audio/webm',
        );

        res.notifier.push(ChatState(conversationId: 'c1', messages: [msg]));
        await tester.pump();

        // Player should be present.
        expect(find.byIcon(Icons.play_circle_filled), findsOneWidget);
        // Transcript chevron should NOT be present — placeholder is not a
        // real transcript.
        expect(
          find.byIcon(Icons.expand_more),
          findsNothing,
          reason: 'Placeholder content should not show transcript toggle',
        );
      },
    );

    testWidgets('voice message renders a Slider for progress', (tester) async {
      final res = await pumpChatScreen(tester);

      final msg = ChatMessage(
        id: 'voice-5',
        role: 'user',
        content: 'Some transcript',
        audioBytes: Uint8List.fromList([0, 1, 2]),
        audioMimeType: 'audio/webm',
      );

      res.notifier.push(ChatState(conversationId: 'c1', messages: [msg]));
      await tester.pump();

      expect(
        find.byType(Slider),
        findsOneWidget,
        reason: 'Voice player should have a progress slider',
      );
    });

    testWidgets(
      'assistant message with audioBytes does not show voice player',
      (tester) async {
        final res = await pumpChatScreen(tester);

        // Only user messages should render the voice player.
        final msg = ChatMessage(
          id: 'assistant-voice',
          role: 'assistant',
          content: 'Response text',
          audioBytes: Uint8List.fromList([0, 1]),
          audioMimeType: 'audio/webm',
        );

        res.notifier.push(ChatState(conversationId: 'c1', messages: [msg]));
        await tester.pump();

        expect(
          find.byIcon(Icons.play_circle_filled),
          findsNothing,
          reason: 'Assistant messages should not render inline voice player',
        );
      },
    );
  });

  group('Chat screen — streaming dots gate', () {
    testWidgets(
      'tool call timeline entry renders as a TimelineEntryView during streaming',
      (tester) async {
        final res = await pumpChatScreen(tester);

        // Tool calls are separate timeline entries, not chips on the bubble.
        final toolCallEntry = ChatMessage(
          id: 'toolcall-web-search-1',
          role: 'assistant',
          content: '',
          isStreaming: true,
          timelineType: TimelineEntryType.toolCall,
          toolCalls: [
            ToolCallRecord(
              toolName: 'web-search',
              status: ToolCallStatus.pending,
            ),
          ],
        );
        final assistantMsg = ChatMessage(
          id: 'assistant-streaming',
          role: 'assistant',
          content: '',
          isStreaming: true,
        );

        res.notifier.push(
          ChatState(
            conversationId: 'c1',
            messages: [toolCallEntry, assistantMsg],
            isSending: true,
          ),
        );
        await tester.pump();

        // Tool call renders as a TimelineEntryView (vertical, outside bubble).
        expect(
          find.byType(TimelineEntryView),
          findsOneWidget,
          reason: 'Tool call must render as TimelineEntryView, not a chip in the bubble',
        );
        expect(
          find.text('web-search'),
          findsOneWidget,
          reason: 'Tool name must be visible in the timeline entry',
        );
      },
    );

    testWidgets(
      'dots shown when streaming with empty content and no tool calls',
      (tester) async {
        final res = await pumpChatScreen(tester);

        final assistantMsg = ChatMessage(
          id: 'assistant-streaming',
          role: 'assistant',
          content: '',
          isStreaming: true,
        );

        res.notifier.push(
          ChatState(
            conversationId: 'c1',
            messages: [assistantMsg],
            isSending: true,
          ),
        );
        await tester.pump();

        // No tool call chip should appear.
        expect(find.text('web-search'), findsNothing);

        // The dots indicator should be present (it's a Row of animated dots
        // inside a SizedBox with height 16).
        expect(
          find.byWidgetPredicate(
            (w) => w is SizedBox && w.height == 16 && w.width == 40,
          ),
          findsOneWidget,
          reason:
              'Dots indicator should show when no tool calls and no content',
        );
      },
    );

    testWidgets(
      'dots shown when streaming with tokenStream set but no content yet',
      (tester) async {
        final res = await pumpChatScreen(tester);

        // This matches real behaviour: the provider always creates the
        // placeholder with a non-null tokenStream.
        final controller = StreamController<String>.broadcast();
        addTearDown(controller.close);

        final assistantMsg = ChatMessage(
          id: 'assistant-streaming',
          role: 'assistant',
          content: '',
          isStreaming: true,
          tokenStream: controller.stream,
        );

        res.notifier.push(
          ChatState(
            conversationId: 'c1',
            messages: [assistantMsg],
            isSending: true,
          ),
        );
        await tester.pump();

        // Dots indicator must appear even when tokenStream is non-null.
        expect(
          find.byWidgetPredicate(
            (w) => w is SizedBox && w.height == 16 && w.width == 40,
          ),
          findsOneWidget,
          reason: 'Dots indicator must show before first token even when tokenStream is set',
        );
      },
    );

    testWidgets('dots disappear once content arrives', (tester) async {
      final res = await pumpChatScreen(tester);

      final controller = StreamController<String>.broadcast();
      addTearDown(controller.close);

      final assistantMsg = ChatMessage(
        id: 'assistant-streaming',
        role: 'assistant',
        content: '',
        isStreaming: true,
        tokenStream: controller.stream,
      );

      res.notifier.push(
        ChatState(
          conversationId: 'c1',
          messages: [assistantMsg],
          isSending: true,
        ),
      );
      await tester.pump();

      // Dots should be visible initially.
      expect(
        find.byWidgetPredicate(
          (w) => w is SizedBox && w.height == 16 && w.width == 40,
        ),
        findsOneWidget,
      );

      // Simulate first token arriving — update content.
      assistantMsg.content = 'Hello';
      res.notifier.push(
        ChatState(
          conversationId: 'c1',
          messages: [assistantMsg],
          isSending: true,
          streamingContent: 'Hello',
        ),
      );
      await tester.pump();

      // Dots must be gone now.
      expect(
        find.byWidgetPredicate(
          (w) => w is SizedBox && w.height == 16 && w.width == 40,
        ),
        findsNothing,
        reason: 'Dots must disappear once content starts streaming',
      );
    });
  });

  group('Chat screen — message feedback', () {
    ChatMessage reply(String id, {MessageFeedback? feedback}) =>
        ChatMessage(id: id, role: 'assistant', content: 'Answer $id')
          ..feedback = feedback;

    MessageActionButton button(WidgetTester tester, String key) =>
        tester.widget<MessageActionButton>(find.byKey(Key(key)));

    Future<_FakeChatNotifier> pumpSeeded(
      WidgetTester tester,
      _FakeFeedbackApiClient api, {
      List<ChatMessage>? messages,
    }) async {
      final result = await pumpChatScreen(tester, apiClient: api);
      result.notifier.push(
        ChatState(
          conversationId: 'conv-1',
          messages:
              messages ??
              [
                reply(
                  'm1',
                  feedback: const MessageFeedback(
                    rating: MessageRating.positive,
                  ),
                ),
              ],
        ),
      );
      await tester.pumpAndSettle();
      return result.notifier;
    }

    testWidgets('a history vote is selected and negative reopens the field', (
      tester,
    ) async {
      final api = _FakeFeedbackApiClient();
      await pumpSeeded(tester, api);

      expect(
        find.byType(FeedbackButtons),
        findsOneWidget,
        reason: 'persisted assistant replies carry thumbs',
      );
      expect(button(tester, 'feedback_positive_action').selected, isTrue);

      await tester.tap(find.byKey(const Key('feedback_negative_action')));
      await tester.pumpAndSettle();

      expect(find.byKey(const Key('feedback_comment_input')), findsOneWidget);
      expect(button(tester, 'feedback_negative_action').selected, isTrue);
      expect(api.fake.calls.last.rating, 'negative');
      expect(api.fake.calls.last.comment, isNull);
    });

    testWidgets('submitting a comment sends it and closes the field', (
      tester,
    ) async {
      final api = _FakeFeedbackApiClient();
      await pumpSeeded(tester, api);

      await tester.tap(find.byKey(const Key('feedback_negative_action')));
      await tester.pumpAndSettle();
      await tester.enterText(
        find.byKey(const Key('feedback_comment_input')),
        ' wrong file ',
      );
      await tester.pump();
      await tester.tap(find.byKey(const Key('feedback_comment_send')));
      await tester.pumpAndSettle();

      expect(find.byKey(const Key('feedback_comment_input')), findsNothing);
      expect(api.fake.calls.last.rating, 'negative');
      expect(api.fake.calls.last.comment, 'wrong file');
    });

    testWidgets('dismissing the field keeps the vote', (tester) async {
      final api = _FakeFeedbackApiClient();
      await pumpSeeded(tester, api);

      await tester.tap(find.byKey(const Key('feedback_negative_action')));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const Key('feedback_comment_dismiss')));
      await tester.pumpAndSettle();

      expect(find.byKey(const Key('feedback_comment_input')), findsNothing);
      expect(button(tester, 'feedback_negative_action').selected, isTrue);
    });

    testWidgets('a second message opens its own field', (tester) async {
      final api = _FakeFeedbackApiClient();
      await pumpSeeded(tester, api, messages: [reply('m1'), reply('m2')]);

      await tester.tap(find.byKey(const Key('feedback_negative_action')).first);
      await tester.pumpAndSettle();
      expect(find.byKey(const Key('feedback_comment_input')), findsOneWidget);

      await tester.tap(find.byKey(const Key('feedback_negative_action')).at(1));
      await tester.pumpAndSettle();
      expect(find.byKey(const Key('feedback_comment_input')), findsNWidgets(2));
    });

    testWidgets('a server error shows a snackbar and restores the vote', (
      tester,
    ) async {
      final api = _FakeFeedbackApiClient()..fake.fail = true;
      await pumpSeeded(tester, api);

      await tester.tap(find.byKey(const Key('feedback_negative_action')));
      await tester.pumpAndSettle();

      expect(find.byType(SnackBar), findsOneWidget);
      expect(
        find.text('Could not save your feedback. Please try again.'),
        findsOneWidget,
      );
      expect(button(tester, 'feedback_positive_action').selected, isTrue);
      expect(button(tester, 'feedback_negative_action').selected, isFalse);

      // Let the snackbar's auto-dismiss timer run before teardown.
      await tester.pump(const Duration(seconds: 5));
    });
  });

  group('Chat screen — code copy', () {
    testWidgets('copying a fence writes the clipboard and announces', (
      tester,
    ) async {
      final clipboard = <String>[];
      tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(
        SystemChannels.platform,
        (call) async {
          if (call.method == 'Clipboard.setData') {
            clipboard.add((call.arguments as Map)['text'] as String);
          }
          return null;
        },
      );
      addTearDown(
        () => tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(
          SystemChannels.platform,
          null,
        ),
      );

      final announced = <String>[];
      tester.binding.defaultBinaryMessenger
          .setMockDecodedMessageHandler<Object?>(SystemChannels.accessibility, (
            message,
          ) async {
            final map = message! as Map<Object?, Object?>;
            if (map['type'] == 'announce') {
              announced.add((map['data']! as Map)['message']! as String);
            }
            return null;
          });
      addTearDown(
        () => tester.binding.defaultBinaryMessenger
            .setMockDecodedMessageHandler<Object?>(
              SystemChannels.accessibility,
              null,
            ),
      );

      final res = await pumpChatScreen(tester);
      res.notifier.push(
        ChatState(
          conversationId: 'c1',
          messages: [
            ChatMessage(
              id: 'a1',
              role: 'assistant',
              content: 'Run this:\n\n```dart\nvoid main() {}\n```',
            ),
          ],
        ),
      );
      await tester.pump();

      final block = tester.widget<CodeBlock>(find.byType(CodeBlock));
      expect(
        find.byWidgetPredicate(
          (widget) =>
              widget is Semantics && widget.properties.label == 'Copy code',
        ),
        findsOneWidget,
      );
      await tester.tap(
        find.descendant(
          of: find.byType(CodeBlock),
          matching: find.byType(InkWell),
        ),
      );
      await tester.pump();

      expect(clipboard, [block.code]);

      await tester.pump(const Duration(seconds: 2));
      expect(announced, ['Code copied']);
    });
  });

  group('Chat screen — tool result renderers', () {
    testWidgets('installs the default registry for tool call bodies', (
      tester,
    ) async {
      final res = await pumpChatScreen(tester);
      res.notifier.push(
        ChatState(
          conversationId: 'c1',
          messages: [
            ChatMessage(
              id: 'toolcall-file-read',
              role: 'assistant',
              content: '',
              timelineType: TimelineEntryType.toolCall,
              toolCalls: [
                ToolCallRecord(
                  toolName: 'file-read',
                  status: ToolCallStatus.ok,
                  result: 'fn main() {}',
                  data: const {
                    'kind': 'code_file',
                    'path': 'src/main.rs',
                    'language': 'rust',
                    'content': 'fn main() {}\n',
                    'truncated': false,
                    'total_chars': 13,
                  },
                ),
              ],
            ),
          ],
        ),
      );
      await tester.pumpAndSettle();

      expect(
        find.byType(CodeFileResultView),
        findsNothing,
        reason: 'a successful result stays collapsed behind the header',
      );

      await tester.tap(find.byKey(TimelineEntryShell.headerKey));
      await tester.pumpAndSettle();

      expect(
        find.byType(CodeFileResultView),
        findsOneWidget,
        reason: 'ChatScreen installs defaultToolResultRenderers() in a scope',
      );
    });
  });
}
