// A tool that code calls asks for approval with the id of the `run-code` call:
// its card renders under that row, and so does each later one.

import 'package:assistant_app/api/models/interaction_answer.dart';
import 'package:assistant_app/api/models/stream_event.dart';
import 'package:assistant_app/features/chat/chat_provider.dart';
import 'package:assistant_app/features/chat/chat_timeline_entry.dart';
import 'package:assistant_app/features/chat/chat_timeline_reducers.dart';
import 'package:assistant_ui/assistant_ui.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';

ChatMessage _row(String tool, String callId) => ChatMessage(
  id: 'toolcall-$tool',
  role: 'assistant',
  content: '',
  isStreaming: true,
  timelineType: TimelineEntryType.toolCall,
  toolCalls: [
    ToolCallRecord(
      toolName: tool,
      status: ToolCallStatus.pending,
      toolCallId: callId,
    ),
  ],
);

InteractionRequestedEvent _asks(String id, String tool, String url) =>
    InteractionRequestedEvent(
      interactionId: id,
      kind: 'tool_approval',
      toolCallId: 'call-code',
      createdAt: DateTime.now(),
      expiresAt: DateTime.now().add(const Duration(minutes: 10)),
      request: {
        'tool_name': tool,
        'arguments': {'url': url},
        'options': ['allow_once', 'reject_once'],
      },
    );

InteractionResolvedEvent _answered(String id, String decision) =>
    InteractionResolvedEvent(
      interactionId: id,
      kind: 'tool_approval',
      outcome: InteractionOutcome.resolved,
      resolvedAt: DateTime.now(),
      response: {'decision': decision},
    );

void main() {
  testWidgets('nested approvals show one after another under run-code', (
    tester,
  ) async {
    final messages = [
      _row('bash', 'call-shell'),
      _row('run-code', 'call-code'),
    ];
    final answers = <(String, ApprovalDecision)>[];
    late StateSetter rebuild;
    await tester.pumpWidget(
      ProviderScope(
        child: MaterialApp(
          home: Scaffold(
            body: ThreadDensityScope(
              density: TimelineDensity.normal,
              child: StatefulBuilder(
                builder: (context, setState) {
                  rebuild = setState;
                  return ListView(
                    children: [
                      for (final message in messages)
                        ChatTimelineEntry(
                          key: ValueKey(message.id),
                          message: message,
                          entryState: timelineEntryState(message),
                          onInteractionAnswer: (id, answer) => answers.add((
                            id,
                            (answer as ToolApprovalAnswer).decision,
                          )),
                        ),
                    ],
                  );
                },
              ),
            ),
          ),
        ),
      ),
    );
    Future<void> apply(void Function() change) async {
      rebuild(change);
      await tester.pump();
    }

    final underRunCode = find.descendant(
      of: find.byKey(const ValueKey('toolcall-run-code')),
      matching: find.byType(ApprovalCard),
    );

    for (final (id, tool, url, button) in [
      ('int-1', 'web-fetch', 'https://one.example', 'Allow once'),
      ('int-2', 'web-fetch', 'https://two.example', 'Reject once'),
      ('int-3', 'file-write', 'https://three.example', 'Allow once'),
    ]) {
      await apply(
        () => applyInteractionRequested(messages, _asks(id, tool, url)),
      );

      expect(messages, hasLength(2), reason: 'no entry of its own');
      expect(find.byType(ApprovalCard), findsOneWidget);
      expect(underRunCode, findsOneWidget);
      expect(find.text(tool), findsOneWidget);
      expect(find.textContaining(url), findsOneWidget);
      expect(
        timelineEntryState(messages.last),
        EntryState.awaitingInput,
        reason: id,
      );

      // A card that has just appeared ignores input for 700 ms.
      await tester.pump(const Duration(milliseconds: 800));
      await tester.tap(find.text(button));
      await tester.pump();
      expect(answers.last.$1, id);
      await apply(
        () => applyInteractionResolved(
          messages,
          _answered(id, answers.last.$2.wire),
        ),
      );
      expect(find.text(button), findsNothing, reason: 'answered: $id');
    }

    expect(answers.map((a) => a.$2), [
      ApprovalDecision.allowOnce,
      ApprovalDecision.rejectOnce,
      ApprovalDecision.allowOnce,
    ]);
  });
}
