// What of a tool approval request reaches the card.

import 'package:assistant_app/api/models/stream_event.dart';
import 'package:assistant_app/features/chat/interaction_kinds.dart';
import 'package:assistant_app/features/chat/interaction_mapping.dart';
import 'package:assistant_ui/models.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter_test/flutter_test.dart';

InteractionRecord _map(Map<String, Object?> request, {String id = 'int-1'}) =>
    interactionRecordFromEvent(
      InteractionRequestedEvent(
        interactionId: id,
        kind: 'tool_approval',
        createdAt: DateTime.utc(2026),
        expiresAt: DateTime.utc(2026, 1, 1, 0, 10),
        toolCallId: 'call-1',
        rendersCard: true,
        request: {'tool_name': 'web-fetch', ...request},
      ),
    );

void main() {
  test('the arguments the tool does not declare are carried over', () {
    final record = _map(const {
      'arguments': {'url': 'a', 'urls': <String>[]},
      'unknown_arguments': ['url'],
    });

    expect(record.unknownArguments, ['url']);
    expect(record.argumentsTruncated, isFalse);
  });

  test('arguments that are not an object are shown, never dropped', () {
    // What a server older than this app sends for a very long call.
    final record = _map(const {'arguments': '{"command":"curl'});

    expect(record.arguments, {'arguments': '{"command":"curl'});
    expect(record.argumentsTruncated, isTrue);
  });

  test('a call without arguments has none', () {
    final record = _map(const {});

    expect(record.arguments, isEmpty);
    expect(record.argumentsTruncated, isFalse);
  });

  test('each approval has its own card', () {
    Key? keyOf(String id) => buildInteractionCard(
      _map(const {}, id: id),
      DateTime.utc(2026),
      (_) {},
    )?.key;

    expect(keyOf('int-1'), const ValueKey('approval-int-1'));
    expect(keyOf('int-2'), isNot(keyOf('int-1')));
  });
}
