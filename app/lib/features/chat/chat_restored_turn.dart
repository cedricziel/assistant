import 'package:assistant_api/assistant_api.dart' show TurnState;
import 'package:assistant_ui/models.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../api/api_client.dart';
import '../../api/models/stream_event.dart';
import 'chat_stream_session.dart';
import 'chat_timeline_reducers.dart';
import 'interaction_actions.dart';

/// A turn the server still runs while this client no longer reads its stream:
/// restored by a reload, or brought back after a stall. It is the turn in
/// flight, so messages sent meanwhile wait for it.
mixin ChatRestoredTurn on ChatInteractions {
  ChatStreamSession get session;

  int? _heldTurn;

  /// Whether the turn in flight is one this client only follows.
  bool get holdsRestoredTurn => _heldTurn == session.turnSeq;

  /// Make the queue wait for the turn in flight, whose stream is given up on.
  void holdRestoredTurn() => _heldTurn = session.turnSeq;

  void releaseRestoredTurn() => _heldTurn = null;

  @override
  void conversationChanged() {
    releaseRestoredTurn();
    super.conversationChanged();
  }

  /// How often a run may be reported unknown before it counts as gone.
  static const _unknownLimit = 3;

  static const _maxReadDelay = Duration(seconds: 15);

  /// Apply [runId]'s interaction events until the run ends, then call
  /// [onEnded]. Returns early once another turn or conversation takes over.
  ///
  /// The replay stream may close before the run ends. The run's status then
  /// decides between ending it and reading on from where the stream stopped.
  Future<void> followRun(
    ApiClient api,
    String conversationId,
    String runId, {
    required Future<void> Function() onEnded,
  }) async {
    final epoch = conversationEpoch;
    final turn = session.turnSeq;
    bool followed() =>
        ref.mounted && conversationEpoch == epoch && session.turnSeq == turn;

    var since = 0;
    var unknown = 0;
    var delay = const Duration(seconds: 1);
    while (true) {
      try {
        await for (final event in api.streamEventsFrom(
          conversationId,
          runId,
          since: since,
        )) {
          if (!followed()) return;
          final sequence = event.sequenceId;
          if (sequence != null) since = sequence + 1;
          if (event is DoneEvent ||
              event is AgentErrorEvent ||
              event is ErrorEvent) {
            return await onEnded();
          }
          _applyInteraction(event);
        }
      } catch (_) {
        // Read again below.
      }
      if (!followed()) return;
      final status = await api.turnStatus(conversationId, runId);
      if (!followed()) return;
      if (status == TurnState.unknown) unknown++;
      if (status == TurnState.completed ||
          status == TurnState.errored ||
          unknown > _unknownLimit) {
        return onEnded();
      }
      await Future<void>.delayed(delay);
      if (!followed()) return;
      delay = delay * 2 < _maxReadDelay ? delay * 2 : _maxReadDelay;
    }
  }

  /// History already carries the tool calls and text, so replaying them would
  /// duplicate entries. Only interactions are applied.
  void _applyInteraction(StreamEvent event) {
    final current = state.value;
    if (current == null) return;
    final msgs = List<ChatMessage>.from(current.messages);
    switch (event) {
      case InteractionRequestedEvent():
        applyInteractionRequested(msgs, event);
      case InteractionResolvedEvent():
        applyInteractionResolved(msgs, event);
      default:
        return;
    }
    state = AsyncData(withInteractionMessages(current, msgs));
  }
}
