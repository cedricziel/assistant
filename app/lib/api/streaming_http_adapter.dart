import 'dart:async';
import 'dart:typed_data';

import 'package:dio/dio.dart';
import 'package:http/http.dart' as http;

/// Sends the requests that read their response as a stream through [client],
/// and every other request through [fallback].
///
/// Dio's browser adapter uses `XMLHttpRequest`, which hands a response over
/// only once it has ended. An event stream then arrives in one piece, long
/// after its events mattered. The browser's [http.Client] uses `fetch` and
/// streams the body.
class StreamingHttpAdapter implements HttpClientAdapter {
  StreamingHttpAdapter(this.client, this.fallback);

  final http.Client client;
  final HttpClientAdapter fallback;

  @override
  Future<ResponseBody> fetch(
    RequestOptions options,
    Stream<Uint8List>? requestStream,
    Future<void>? cancelFuture,
  ) async {
    if (options.responseType != ResponseType.stream) {
      return fallback.fetch(options, requestStream, cancelFuture);
    }

    final abort = Completer<void>();
    unawaited(
      cancelFuture?.whenComplete(() {
        if (!abort.isCompleted) abort.complete();
      }),
    );
    final request = http.AbortableRequest(
      options.method,
      options.uri,
      abortTrigger: abort.future,
    )..followRedirects = options.followRedirects;
    if (requestStream != null) {
      request.bodyBytes = [await for (final chunk in requestStream) ...chunk];
    }
    options.headers.forEach((name, value) {
      if (value == null) return;
      request.headers[name] = value is Iterable ? value.join(', ') : '$value';
    });

    DioException connectionError(Object error) =>
        DioException.connectionError(requestOptions: options, reason: '$error');

    final http.StreamedResponse response;
    try {
      var sending = client.send(request);
      // Only the wait for the headers is timed: a stream may be silent for
      // long, and its reader watches for a dead one.
      final timeout = options.connectTimeout;
      if (timeout != null && timeout > Duration.zero) {
        sending = sending.timeout(
          timeout,
          onTimeout: () {
            if (!abort.isCompleted) abort.complete();
            throw DioException.connectionTimeout(
              timeout: timeout,
              requestOptions: options,
            );
          },
        );
      }
      response = await sending;
    } on http.ClientException catch (e) {
      throw connectionError(e);
    }

    return ResponseBody(
      response.stream
          .handleError(
            (Object e) => throw connectionError(e),
            test: (e) => e is http.ClientException,
          )
          .map(
            (chunk) => chunk is Uint8List ? chunk : Uint8List.fromList(chunk),
          ),
      response.statusCode,
      statusMessage: response.reasonPhrase,
      isRedirect: response.isRedirect,
      headers: {
        for (final header in response.headers.entries)
          header.key: [header.value],
      },
    );
  }

  @override
  void close({bool force = false}) {
    client.close();
    fallback.close(force: force);
  }
}
