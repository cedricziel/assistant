// The web transport: a streamed response must reach the app as it arrives.
// Dio's browser adapter hands it over only once the response has ended.

import 'dart:async';
import 'dart:convert';

import 'package:assistant_app/api/native_http_adapter_stub.dart';
import 'package:assistant_app/api/streaming_http_adapter.dart';
import 'package:dio/dio.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:http/testing.dart';

/// The adapter every request used before; records what still reaches it.
class _Fallback implements HttpClientAdapter {
  final requests = <RequestOptions>[];
  bool closed = false;

  @override
  Future<ResponseBody> fetch(
    RequestOptions options,
    Stream<List<int>>? requestStream,
    Future<void>? cancelFuture,
  ) async {
    requests.add(options);
    return ResponseBody.fromString(
      '{}',
      200,
      headers: {
        'content-type': ['application/json'],
      },
    );
  }

  @override
  void close({bool force = false}) => closed = true;
}

({Dio dio, _Fallback fallback}) _dio(http.Client client) {
  final fallback = _Fallback();
  final dio = Dio(BaseOptions(baseUrl: 'http://server'))
    ..httpClientAdapter = StreamingHttpAdapter(client, fallback);
  return (dio: dio, fallback: fallback);
}

Options _streamed({Duration? connectTimeout}) =>
    Options(responseType: ResponseType.stream, connectTimeout: connectTimeout);

void main() {
  test('a streamed response is readable before it ends', () async {
    final body = StreamController<List<int>>();
    final client = MockClient.streaming(
      (request, _) async => http.StreamedResponse(
        body.stream,
        200,
        headers: {'x-run-id': 'run-1'},
      ),
    );

    final response = await _dio(client).dio
        .post<ResponseBody>('/messages', options: _streamed());
    final chunks = StreamIterator(response.data!.stream);
    body.add(utf8.encode('event: token'));

    expect(response.headers.value('X-Run-Id'), 'run-1');
    expect(await chunks.moveNext(), isTrue);
    expect(utf8.decode(chunks.current), 'event: token');
    await chunks.cancel();
  });

  test('the request is sent as Dio built it', () async {
    late http.BaseRequest sent;
    late String sentBody;
    final client = MockClient.streaming((request, body) async {
      sent = request;
      sentBody = await body.bytesToString();
      return http.StreamedResponse(const Stream.empty(), 200);
    });

    await _dio(client).dio.post<ResponseBody>(
      '/messages',
      queryParameters: {'since': 3},
      data: {'message': 'go'},
      options: _streamed()..headers = {'Authorization': 'Bearer t'},
    );

    expect(sent.method, 'POST');
    expect(sent.url.toString(), 'http://server/messages?since=3');
    expect(sent.headers['Authorization'], 'Bearer t');
    expect(sent.headers['content-type'], contains('application/json'));
    expect(jsonDecode(sentBody), {'message': 'go'});
  });

  test('other requests keep the adapter they had', () async {
    final client = MockClient.streaming(
      (request, _) async => fail('streamed a plain request'),
    );
    final it = _dio(client);

    await it.dio.get<Object>('/conversations');

    expect(it.fallback.requests.single.path, '/conversations');
  });

  test('a refused request keeps its status', () async {
    final client = MockClient.streaming(
      (request, _) async => http.StreamedResponse(const Stream.empty(), 404),
    );

    await expectLater(
      _dio(client).dio.get<ResponseBody>('/events', options: _streamed()),
      throwsA(
        isA<DioException>().having(
          (e) => e.response?.statusCode,
          'status',
          404,
        ),
      ),
    );
  });

  test('a network failure is a connection error, also mid-stream', () async {
    final refused = MockClient.streaming(
      (request, _) async => throw http.ClientException('refused'),
    );
    final isConnectionError = throwsA(
      isA<DioException>().having(
        (e) => e.type,
        'type',
        DioExceptionType.connectionError,
      ),
    );

    await expectLater(
      _dio(refused).dio.get<ResponseBody>('/events', options: _streamed()),
      isConnectionError,
    );

    final dropped = MockClient.streaming(
      (request, _) async => http.StreamedResponse(
        Stream.error(http.ClientException('dropped')),
        200,
      ),
    );
    final response = await _dio(dropped).dio
        .get<ResponseBody>('/events', options: _streamed());

    await expectLater(response.data!.stream.drain<void>(), isConnectionError);
  });

  test('cancelling the request aborts it', () async {
    final sent = Completer<void>();
    var aborted = false;
    final client = MockClient.streaming((request, _) async {
      sent.complete();
      await (request as http.Abortable).abortTrigger;
      aborted = true;
      throw http.RequestAbortedException(request.url);
    });
    final cancel = CancelToken();

    final pending = _dio(client).dio.get<ResponseBody>(
      '/events',
      options: _streamed(),
      cancelToken: cancel,
    );
    final result = expectLater(
      pending,
      throwsA(
        isA<DioException>().having(
          (e) => e.type,
          'type',
          DioExceptionType.cancel,
        ),
      ),
    );
    await sent.future;
    cancel.cancel();
    await result;
    await Future<void>.delayed(Duration.zero);

    expect(aborted, isTrue);
  });

  test('a server that never answers times out and is aborted', () async {
    var aborted = false;
    final client = MockClient.streaming((request, _) async {
      await (request as http.Abortable).abortTrigger;
      aborted = true;
      throw http.RequestAbortedException(request.url);
    });

    await expectLater(
      _dio(client).dio.get<ResponseBody>(
        '/events',
        options: _streamed(connectTimeout: const Duration(milliseconds: 10)),
      ),
      throwsA(
        isA<DioException>().having(
          (e) => e.type,
          'type',
          DioExceptionType.connectionTimeout,
        ),
      ),
    );
    await Future<void>.delayed(Duration.zero);

    expect(aborted, isTrue);
  });

  test('the web build installs it over the browser adapter', () {
    final dio = Dio();
    final before = dio.httpClientAdapter;

    installNativeHttpAdapter(dio);

    expect(
      dio.httpClientAdapter,
      isA<StreamingHttpAdapter>().having((a) => a.fallback, 'fallback', before),
    );
  });
}
