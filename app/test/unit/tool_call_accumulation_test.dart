import 'package:flutter_test/flutter_test.dart';

import 'package:assistant_app/features/chat/chat_provider.dart';
import 'package:assistant_app/features/chat/chat_timeline_reducers.dart';

void main() {
  test('extractToolName strips the "Calling tool:" prefix', () {
    const cases = {
      'Calling tool: web-search': 'web-search',
      'Calling tool:  bash ': 'bash',
      'Thinking...': 'Thinking...',
    };
    cases.forEach((message, name) {
      expect(extractToolName(message), name, reason: '"$message"');
    });
  });

  test('parseToolStatus falls back to ok for an unknown status', () {
    const cases = {
      'ok': ToolCallStatus.ok,
      'error': ToolCallStatus.error,
      'denied': ToolCallStatus.denied,
      'pending': ToolCallStatus.pending,
      'unknown': ToolCallStatus.ok,
    };
    cases.forEach((wire, status) {
      expect(parseToolStatus(wire), status, reason: wire);
    });
  });

  test('toolCalls preserved on ChatMessage.copyWith', () {
    final record = ToolCallRecord(toolName: 'bash', status: ToolCallStatus.ok);
    final msg = ChatMessage(
      id: 'a',
      role: 'assistant',
      content: 'hello',
      toolCalls: [record],
    );

    final copied = msg.copyWith(content: 'world');
    expect(copied.toolCalls, same(msg.toolCalls));
    expect(copied.toolCalls.first.toolName, 'bash');
  });
}
