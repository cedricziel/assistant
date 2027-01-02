// A turn the server still runs while this client no longer reads its stream:
// restored by a reload, or brought back after a stall.

import 'dart:async';

import 'package:assistant_api/assistant_api.dart';
import 'package:assistant_app/api/api_client.dart';
import 'package:assistant_app/api/models/interaction_answer.dart';
import 'package:assistant_app/api/models/stream_event.dart';
import 'package:assistant_app/api/models/surface_action.dart';
import 'package:assistant_app/features/chat/chat_provider.dart';
import 'package:assistant_app/features/chat/chat_stream_session.dart';
import 'package:assistant_app/features/connection/connection_provider.dart';
import 'package:built_collection/built_collection.dart';
import 'package:built_value/json_object.dart';
import 'package:dio/dio.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';

final _at = DateTime.utc(2026);

class _Api extends ApiClient {
  _Api() : super(baseUrl: 'http://fake', token: 'fake');

  /// Messages posted, in order.
  final sent = <String>[];
  final posts = <StreamController<StreamEvent>>[];

  @override
  Stream<StreamEvent> streamMessages(
    String conversationId,
    String message, {
    List<String>? attachmentIds,
    SurfaceActionSubmission? surfaceAction,
  }) {
    sent.add(message);
    return posts.isEmpty ? const Stream.empty() : posts.removeAt(0).stream;
  }

  @override
  Stream<StreamEvent> streamEdit(
    String conversationId,
    String messageId,
    String text,
  ) => Stream.fromIterable(const [DoneEvent(role: 'assistant', content: 'ok')]);

  /// Every replay subscription opened, in order.
  final replays =
      <({String runId, int since, StreamController<StreamEvent> events})>[];

  @override
  Stream<StreamEvent> streamEventsFrom(
    String conversationId,
    String runId, {
    int since = 0,
    CancelToken? cancelToken,
  }) {
    final events = StreamController<StreamEvent>();
    replays.add((runId: runId, since: since, events: events));
    return events.stream;
  }

  /// What the server says about a run, after [statuses]; null is a failed
  /// request.
  TurnState? status;
  final statuses = <TurnState?>[];

  @override
  Future<TurnState?> turnStatus(String conversationId, String runId) async =>
      statuses.isEmpty ? status : statuses.removeAt(0);

  final cancels = <String>[];

  /// Results of successive cancel requests, then `running`.
  final cancelResults = <TurnState?>[];

  @override
  Future<TurnState?> cancelTurn(String conversationId, String turnId) async {
    cancels.add(turnId);
    return cancelResults.isEmpty
        ? TurnState.running
        : cancelResults.removeAt(0);
  }

  final answers = <String>[];

  @override
  Future<InteractionDetail> respondToInteraction(
    String conversationId,
    String turnId,
    String interactionId,
    InteractionAnswer answer,
  ) async {
    answers.add(turnId);
    return _approval;
  }

  List<InteractionDetail> pending = [];

  @override
  Future<List<InteractionDetail>> listConversationInteractions(
    String conversationId, {
    InteractionStatusView? status,
  }) async => pending;

  final history = _History();

  @override
  ConversationsApi get conversations => history;

  /// The turn waits on [_approval].
  void waitOnApproval() {
    pending = [_approval];
    history.interactions = [_approval];
    history.messages = _unfinished;
    status = TurnState.awaitingInput;
  }

  /// The turn has replied, and nothing waits.
  void finish() {
    pending = [];
    history.interactions = [];
    history.messages = [..._unfinished, _row('a2', 'assistant', 'done')];
    status = TurnState.completed;
  }
}

class _History extends ConversationsApi {
  _History() : super(Dio(), standardSerializers);

  List<MessageSummary> messages = _unfinished;
  List<InteractionDetail> interactions = [];

  /// Holds back the reply for this conversation id until completed.
  final slow = <String, Completer<void>>{};

  @override
  Future<Response<ConversationDetail>> switchConversationBranch({
    required String id,
    required SwitchBranchRequest switchBranchRequest,
    String? xSpaceId,
    CancelToken? cancelToken,
    Map<String, dynamic>? headers,
    Map<String, dynamic>? extra,
    ValidateStatus? validateStatus,
    ProgressCallback? onSendProgress,
    ProgressCallback? onReceiveProgress,
  }) => getConversation(id: id);

  @override
  Future<Response<ConversationDetail>> getConversation({
    required String id,
    String? xSpaceId,
    CancelToken? cancelToken,
    Map<String, dynamic>? headers,
    Map<String, dynamic>? extra,
    ValidateStatus? validateStatus,
    ProgressCallback? onSendProgress,
    ProgressCallback? onReceiveProgress,
  }) async {
    final detail = ConversationDetail(
      (b) => b
        ..id = id
        ..title = 'Title for $id'
        ..createdAt = _at
        ..updatedAt = _at
        ..interactions.replace(interactions)
        ..messages.replace(messages),
    );
    await slow[id]?.future;
    return Response(
      requestOptions: RequestOptions(path: ''),
      data: detail,
    );
  }
}

MessageSummary _row(String id, String role, String content) => MessageSummary(
  (b) => b
    ..id = id
    ..role = role
    ..content = content
    ..createdAt = _at
    ..turn = 1
    ..ttsAvailable = false,
);

/// The history of a turn whose call has no result yet.
final _unfinished = [
  _row('u1', 'user', 'go'),
  _row('a1', 'assistant', '').rebuild(
    (b) => b
      ..toolCalls = ListBuilder<ToolCallSummary>([
        ToolCallSummary(
          (t) => t
            ..name = 'bash'
            ..status = 'ok'
            ..toolCallId = 'call-1',
        ),
      ]),
  ),
];

final _approval = InteractionDetail(
  (b) => b
    ..conversationId = 'conv-1'
    ..interactionId = 'int-1'
    ..kind = 'tool_approval'
    ..rendersCard = true
    ..runId = 'run-1'
    ..status = InteractionStatusView.pending
    ..toolCallId = 'call-1'
    ..createdAt = _at
    ..expiresAt = _at.add(const Duration(minutes: 10))
    ..request = JsonObject({
      'tool_name': 'bash',
      'arguments': {'command': 'git status'},
      'options': ['allow_once', 'reject_once'],
    }),
);

InteractionRequestedEvent _requested({int sequenceId = 3}) =>
    InteractionRequestedEvent(
      interactionId: 'int-1',
      kind: 'tool_approval',
      createdAt: _at,
      expiresAt: _at.add(const Duration(minutes: 10)),
      toolCallId: 'call-1',
      rendersCard: true,
      request: const {'tool_name': 'bash'},
      sequenceId: sequenceId,
    );

class _Conversations extends ConversationListNotifier {
  @override
  Future<ConversationListState> build() async => const ConversationListState();

  @override
  Future<void> refresh() async {}
}

class _Host extends ConsumerWidget {
  const _Host(this.onBuild);
  final void Function(ChatNotifier) onBuild;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    onBuild(ref.watch(chatProvider.notifier));
    return const MaterialApp(home: Scaffold());
  }
}

Future<ChatNotifier> _pump(WidgetTester tester, _Api api) async {
  late ChatNotifier notifier;
  await tester.pumpWidget(
    ProviderScope(
      overrides: [
        apiClientProvider.overrideWithValue(api),
        conversationListProvider.overrideWith(_Conversations.new),
      ],
      child: _Host((n) => notifier = n),
    ),
  );
  await tester.pump();
  return notifier;
}

/// A page opened on a conversation whose turn waits on an approval.
Future<ChatNotifier> _reload(WidgetTester tester, _Api api) async {
  api.waitOnApproval();
  final notifier = await _pump(tester, api);
  await notifier.loadConversation('conv-1');
  await tester.pump();
  return notifier;
}

/// Send `go` and let its stream go silent, so the watchdog fetches the
/// conversation instead.
Future<void> _stall(
  WidgetTester tester,
  _Api api,
  ChatNotifier notifier, {
  List<String> thenSend = const [],
}) async {
  final live = StreamController<StreamEvent>();
  api.posts.add(live);
  addTearDown(() => unawaited(live.close()));
  notifier.setConversationId('conv-1');
  unawaited(notifier.sendMessage('go'));
  await tester.pump();
  live.add(const RunStartedEvent('run-1'));
  await tester.pump();
  for (final message in thenSend) {
    unawaited(notifier.sendMessage(message));
  }
  await tester.pump(const Duration(seconds: 15));
  await tester.pumpAndSettle();
}

extension on ChatNotifier {
  ChatState get now => state.value!;

  InteractionRecord? get card => now.messages
      .expand((m) => m.toolCalls)
      .map((call) => call.interaction)
      .nonNulls
      .firstOrNull;
}

/// The run ends, and its replay says so.
Future<void> _end(WidgetTester tester, _Api api) async {
  api.finish();
  api.replays.last.events.add(
    const DoneEvent(role: 'assistant', content: 'done'),
  );
  await tester.pumpAndSettle();
}

void main() {
  group('Stop on a restored turn', () {
    testWidgets('cancels the run after a reload', (tester) async {
      final api = _Api();
      final notifier = await _reload(tester, api);

      notifier.stopTurn();
      await tester.pump();

      expect(api.cancels, ['run-1']);

      api.finish();
      api.replays.last.events.add(
        const AgentErrorEvent(
          reason: AgentErrorReason.cancelled,
          message: 'Cancelled',
        ),
      );
      await tester.pumpAndSettle();
      expect(notifier.now.isSending, isFalse);
      expect(notifier.now.isStopping, isFalse);
    });

    testWidgets('can be tried again after the request fails', (tester) async {
      final api = _Api()..cancelResults.addAll([null, null, null]);
      final notifier = await _reload(tester, api);

      notifier.stopTurn();
      await tester.pump(const Duration(seconds: 1));
      await tester.pump(const Duration(seconds: 2));
      await tester.pump();

      expect(notifier.now.isStopping, isFalse);
      expect(notifier.now.error, contains("Couldn't reach the server"));
      expect(notifier.now.isSending, isTrue);
      expect(notifier.card?.status, InteractionStatus.pending);

      notifier.stopTurn();
      await tester.pump();
      expect(api.cancels, hasLength(4));
      expect(notifier.now.error, isNull);
      await _end(tester, api);
    });

    testWidgets('can be tried again when the server never confirms', (
      tester,
    ) async {
      final api = _Api();
      final notifier = await _reload(tester, api);

      notifier.stopTurn();
      await tester.pump(ChatStreamSession.stopGrace);
      await tester.pump();

      expect(notifier.now.isStopping, isFalse);
      expect(notifier.now.error, contains("hasn't confirmed"));
      expect(notifier.now.isSending, isTrue);
      await notifier.respond(
        'int-1',
        const ToolApprovalAnswer(ApprovalDecision.allowOnce),
      );
      expect(api.answers, ['run-1']);
      await _end(tester, api);
    });

    testWidgets('ends a turn the server no longer knows', (tester) async {
      final api = _Api()..cancelResults.add(TurnState.unknown);
      final notifier = await _reload(tester, api);
      api.finish();

      notifier.stopTurn();
      await tester.pumpAndSettle();

      expect(notifier.now.isSending, isFalse);
      expect(notifier.now.messages.last.content, 'done');
    });
  });

  testWidgets('a load that finishes after another one is dropped', (
    tester,
  ) async {
    final api = _Api()..waitOnApproval();
    final held = api.history.slow['conv-1'] = Completer<void>();
    final notifier = await _pump(tester, api);
    unawaited(notifier.loadConversation('conv-1'));
    await tester.pump();

    api.finish();
    await notifier.loadConversation('conv-2');
    held.complete();
    await tester.pumpAndSettle();

    expect(notifier.now.conversationId, 'conv-2');
    expect(notifier.now.conversationTitle, 'Title for conv-2');
    expect(notifier.now.isSending, isFalse);
    expect(api.replays, isEmpty);
  });

  group('a turn still running after a stall', () {
    testWidgets('shows an approval requested after the refresh', (
      tester,
    ) async {
      // The watchdog's probe fails; the one after the refresh reports the run.
      final api = _Api()
        ..statuses.add(null)
        ..status = TurnState.running;
      final notifier = await _pump(tester, api);

      await _stall(tester, api, notifier);

      expect(notifier.now.isSending, isTrue);
      expect(notifier.now.currentTurnStatus?.runId, 'run-1');
      expect(notifier.card, isNull);

      api.replays.single.events.add(_requested());
      await tester.pumpAndSettle();

      expect(notifier.card?.status, InteractionStatus.pending);
      expect(
        notifier.now.currentTurnStatus?.awaitingLabel,
        'Waiting for your approval',
      );
      await notifier.respond(
        'int-1',
        const ToolApprovalAnswer(ApprovalDecision.allowOnce),
      );
      expect(api.answers, ['run-1']);
      await _end(tester, api);
      expect(notifier.now.isSending, isFalse);
    });

    testWidgets('is read again when its replay closes early', (tester) async {
      final api = _Api();
      final notifier = await _reload(tester, api);

      api.replays.single.events.add(_requested(sequenceId: 7));
      await tester.pump();
      unawaited(api.replays.single.events.close());
      await tester.pump();
      await tester.pump(const Duration(seconds: 1));
      await tester.pump();

      expect(api.replays.map((r) => r.since), [0, 8]);
      expect(notifier.now.isSending, isTrue);
      await _end(tester, api);
    });

    testWidgets('ends when a closed replay leaves a finished run', (
      tester,
    ) async {
      final api = _Api();
      final notifier = await _reload(tester, api);

      api.finish();
      unawaited(api.replays.single.events.close());
      await tester.pumpAndSettle();

      expect(notifier.now.isSending, isFalse);
      expect(notifier.now.messages.last.content, 'done');
    });
  });

  group('a message behind a restored turn', () {
    testWidgets('waits when sent after a reload', (tester) async {
      final api = _Api();
      final notifier = await _reload(tester, api);

      unawaited(notifier.sendMessage('next'));
      await tester.pump();

      expect(api.sent, isEmpty);
      expect(notifier.now.pendingQueue.map((m) => m.text), ['next']);
      expect(notifier.card?.status, InteractionStatus.pending);

      await _end(tester, api);
      expect(api.sent, ['next']);
    });

    testWidgets('waits when queued behind a stalled turn', (tester) async {
      final api = _Api()..waitOnApproval();
      api.status = TurnState.unknown;
      final notifier = await _pump(tester, api);

      await _stall(tester, api, notifier, thenSend: ['next']);

      expect(api.sent, ['go']);
      expect(notifier.now.pendingQueue.map((m) => m.text), ['next']);
      expect(notifier.card?.status, InteractionStatus.pending);

      await _end(tester, api);
      expect(api.sent, ['go', 'next']);
    });

    testWidgets('goes out when the refresh finds nothing waiting', (
      tester,
    ) async {
      final api = _Api()..finish();
      final notifier = await _pump(tester, api);

      await _stall(tester, api, notifier, thenSend: ['next']);

      expect(api.sent, ['go', 'next']);
    });

    testWidgets('goes out after an edit replaces the waiting turn', (
      tester,
    ) async {
      final api = _Api();
      final notifier = await _reload(tester, api);
      unawaited(notifier.sendMessage('next'));
      await tester.pump();
      api.finish();

      await notifier.editMessage('u1', 'go again');
      await tester.pumpAndSettle();

      expect(api.sent, ['next']);
    });

    testWidgets('goes out after a switch of versions ends the turn', (
      tester,
    ) async {
      final api = _Api();
      final notifier = await _reload(tester, api);
      unawaited(notifier.sendMessage('next'));
      await tester.pump();
      api.finish();

      await notifier.switchBranch('u1');
      await tester.pumpAndSettle();

      expect(api.sent, ['next']);
    });
  });
}
