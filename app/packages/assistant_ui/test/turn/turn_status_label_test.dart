// Pure unit tests for the `turnStatusLabel` and `stalledTurnStatusLabel`
// helpers. Locks the user-facing copy per `TurnEventKind`, the tool-name
// interpolation, and the stalled elapsed-time format.
//
// Specified by: openspec/changes/chat-stream-progress-ux/specs/...

import 'package:assistant_ui/assistant_ui.dart';
import 'package:assistant_ui/models.dart';
import 'package:flutter_test/flutter_test.dart';

TurnStatusSnapshot _snap(TurnEventKind kind, {String? toolName}) =>
    TurnStatusSnapshot(
      runId: 'run-1',
      lastEventKind: kind,
      lastEventAt: DateTime(2026, 5, 17, 12, 0, 0),
      currentToolName: toolName,
    );

void main() {
  test('turnStatusLabel names what the turn is doing', () {
    const cases = <(TurnEventKind, String?, String)>[
      (TurnEventKind.runStarted, null, 'Starting…'),
      (TurnEventKind.thinking, null, 'Thinking…'),
      (TurnEventKind.token, null, 'Generating response…'),
      (TurnEventKind.status, null, 'Working…'),
      (TurnEventKind.toolResult, 'fetch_url', 'Calling fetch_url…'),
      // The server may omit the tool or task name.
      (TurnEventKind.toolResult, null, 'Running tool…'),
      (
        TurnEventKind.subagentStarted,
        'analyze data',
        'Subagent: analyze data…',
      ),
      (TurnEventKind.subagentStarted, null, 'Running subagent…'),
      (
        TurnEventKind.subagentCompleted,
        null,
        'Subagent finished — generating…',
      ),
      (TurnEventKind.audioReady, null, 'Audio ready'),
    ];
    for (final (kind, toolName, label) in cases) {
      expect(
        turnStatusLabel(_snap(kind, toolName: toolName)),
        label,
        reason: '$kind, tool name $toolName',
      );
    }
  });

  test('stalledTurnStatusLabel shows the elapsed time as M:SS', () {
    const cases = {9: '0:09', 34: '0:34', 95: '1:35', 120: '2:00'};
    cases.forEach((seconds, elapsed) {
      expect(
        stalledTurnStatusLabel(Duration(seconds: seconds)),
        'Server is taking longer than expected — $elapsed',
      );
    });
  });
}
