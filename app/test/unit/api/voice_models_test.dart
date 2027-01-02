import 'dart:convert';

import 'package:flutter_test/flutter_test.dart';

import 'package:assistant_app/api/api_client.dart';
import 'package:assistant_app/api/models/server_capabilities.dart';
import 'package:assistant_app/api/models/stream_event.dart';

void main() {
  group('ServerCapabilities', () {
    test('fromJson parses both flags as true', () {
      final caps = ServerCapabilities.fromJson({
        'voice_send': true,
        'voice_receive': true,
      });
      expect(caps.voiceSend, isTrue);
      expect(caps.voiceReceive, isTrue);
    });

    test('fromJson parses both flags as false', () {
      final caps = ServerCapabilities.fromJson({
        'voice_send': false,
        'voice_receive': false,
      });
      expect(caps.voiceSend, isFalse);
      expect(caps.voiceReceive, isFalse);
    });

    test('fromJson defaults missing flags to false', () {
      final caps = ServerCapabilities.fromJson({});
      expect(caps.voiceSend, isFalse);
      expect(caps.voiceReceive, isFalse);
    });

    test('fromJson handles partial flags', () {
      final caps = ServerCapabilities.fromJson({'voice_send': true});
      expect(caps.voiceSend, isTrue);
      expect(caps.voiceReceive, isFalse);
    });

    test('disabled constant has both flags false', () {
      expect(ServerCapabilities.disabled.voiceSend, isFalse);
      expect(ServerCapabilities.disabled.voiceReceive, isFalse);
    });
  });

  group('voice frames', () {
    Future<StreamEvent> parse(String type, String data) => parseSseByteStream(
      Stream.value(utf8.encode('event: $type\ndata: $data\n\n')),
    ).single;

    test('a transcript frame carries the spoken text', () async {
      final event = await parse(
        'transcript',
        '{"role":"user","content":"Hello from voice"}',
      );
      expect((event as TranscriptEvent).transcript, 'Hello from voice');
    });

    test('a transcript frame without content is empty', () async {
      final event = await parse('transcript', '{}');
      expect((event as TranscriptEvent).transcript, '');
    });

    test('an audio_ready frame carries the audio id', () async {
      final event = await parse('audio_ready', '{"audio_id":"my-uuid"}');
      expect((event as AudioReadyEvent).audioId, 'my-uuid');
    });

    test('an audio_ready frame without an id is empty', () async {
      final event = await parse('audio_ready', '{}');
      expect((event as AudioReadyEvent).audioId, '');
    });
  });
}
