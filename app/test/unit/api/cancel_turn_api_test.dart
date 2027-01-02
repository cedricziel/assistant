// What the ApiClient makes of the answers to a cancel request.

import 'dart:typed_data';

import 'package:dio/dio.dart';
import 'package:flutter_test/flutter_test.dart';

import 'package:assistant_app/api/api_client.dart';

class _StatusAdapter implements HttpClientAdapter {
  _StatusAdapter(this.status);

  final int status;

  @override
  Future<ResponseBody> fetch(
    RequestOptions options,
    Stream<Uint8List>? requestStream,
    Future<dynamic>? cancelFuture,
  ) async => ResponseBody.fromString(
    '{"error":"no"}',
    status,
    headers: {
      'content-type': ['application/json'],
    },
  );

  @override
  void close({bool force = false}) {}
}

ApiClient _answering(int status) {
  final client = ApiClient(baseUrl: 'http://fake', token: 'tok');
  client.dioForTesting.httpClientAdapter = _StatusAdapter(status);
  return client;
}

void main() {
  test('503 says the stop was not recorded', () async {
    await expectLater(
      _answering(503).cancelTurn('c-1', 'run-1'),
      throwsA(isA<StopNotRecordedException>()),
    );
  });

  test('another failure is an unanswered request', () async {
    expect(await _answering(500).cancelTurn('c-1', 'run-1'), isNull);
  });
}
