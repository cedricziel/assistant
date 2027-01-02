import 'package:flutter_test/flutter_test.dart';

import 'package:assistant_app/api/models/stream_event.dart';
import 'package:assistant_app/features/chat/chat_timeline_reducers.dart';
import 'package:assistant_ui/models.dart';

void main() {
  test('a persona spawned again updates its latest entry', () {
    final msgs = <ChatMessage>[];
    void run(String task, String text) {
      applySubagentStartedEvent(
        msgs,
        SubagentStartedEvent(agentId: 'marketing', task: task),
      );
      applySubagentTokenEvent(
        msgs,
        SubagentTokenEvent(agentId: 'marketing', content: text),
      );
      applySubagentCompletedEvent(
        msgs,
        SubagentCompletedEvent(
          agentId: 'marketing',
          status: 'ok',
          summary: '$text summary',
        ),
      );
    }

    run('first', 'one');
    run('second', 'two');

    expect(msgs.map((m) => m.subagentTask), ['first', 'second']);
    expect(msgs.map((m) => m.subagentContent), ['one', 'two']);
    expect(msgs.map((m) => m.subagentSummary), ['one summary', 'two summary']);
    expect(msgs.map((m) => m.id).toSet(), hasLength(2));
  });

  test('parallel subagents stay active until each one completes', () {
    final msgs = <ChatMessage>[];
    for (final id in ['a', 'b']) {
      applySubagentStartedEvent(
        msgs,
        SubagentStartedEvent(agentId: id, task: id),
      );
    }
    expect(msgs.map((m) => m.isStreaming), [true, true]);

    applySubagentCompletedEvent(
      msgs,
      const SubagentCompletedEvent(agentId: 'a', status: 'ok', summary: 's'),
    );
    expect(msgs.map((m) => m.isStreaming), [false, true]);
  });
}
