import 'package:assistant_ui/models.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  group('ChatMessage', () {
    test('defaults match the pre-move model', () {
      final m = ChatMessage(id: 'a', role: 'assistant', content: 'hi');
      expect(m.isStreaming, isFalse);
      expect(m.isStale, isFalse);
      expect(m.status, MessageStatus.ok);
      expect(m.timelineType, TimelineEntryType.message);
      expect(m.toolCalls, isEmpty);
      expect(m.attachments, isEmpty);
      expect(m.isAssistant, isTrue);
      expect(m.isUser, isFalse);
    });

    test('copyWith overrides given fields and keeps the rest', () {
      final tool = ToolCallRecord(toolName: 't', status: ToolCallStatus.ok);
      final m = ChatMessage(
        id: 'a',
        role: 'assistant',
        content: 'one',
        toolCalls: [tool],
      );
      final c = m.copyWith(content: 'two', status: MessageStatus.failed);
      expect(c.id, 'a');
      expect(c.content, 'two');
      expect(c.status, MessageStatus.failed);
      expect(c.toolCalls, [tool]);
    });

    test('copyWith clearTokenStream drops the stream', () {
      final m = ChatMessage(
        id: 'a',
        role: 'assistant',
        content: '',
        tokenStream: const Stream<String>.empty(),
      );
      expect(m.copyWith(clearTokenStream: true).tokenStream, isNull);
      expect(m.copyWith().tokenStream, isNotNull);
    });
  });

  group('commands and density', () {
    test('CommandEntry.hasArgs follows args', () {
      const none = CommandEntry(name: 'a', description: 'd', category: 'c');
      const some = CommandEntry(
        name: 'a',
        description: 'd',
        category: 'c',
        args: [CommandArg(name: 'x', required: true)],
      );
      expect(none.hasArgs, isFalse);
      expect(some.hasArgs, isTrue);
    });

    test('TimelineDensity.fromWidth uses the 400 and 700 breakpoints', () {
      expect(TimelineDensity.fromWidth(399), TimelineDensity.compact);
      expect(TimelineDensity.fromWidth(400), TimelineDensity.normal);
      expect(TimelineDensity.fromWidth(700), TimelineDensity.normal);
      expect(TimelineDensity.fromWidth(701), TimelineDensity.expanded);
    });
  });

  group('TurnStatusSnapshot and PendingMessage', () {
    test('copyWith clearToolName clears the tool name', () {
      final s = TurnStatusSnapshot(
        runId: 'r',
        lastEventKind: TurnEventKind.status,
        lastEventAt: DateTime(2026),
        currentToolName: 'web',
      );
      expect(s.copyWith(clearToolName: true).currentToolName, isNull);
      expect(s.copyWith(runId: 'r2').currentToolName, 'web');
    });

    test('PendingMessage defaults to no attachments', () {
      const p = PendingMessage(text: 't', conversationId: 'c');
      expect(p.attachmentIds, isEmpty);
      expect(p.attachments, isEmpty);
    });

    test('streamingPlaceholderId is stable', () {
      expect(streamingPlaceholderId, 'assistant-streaming');
    });
  });
}
