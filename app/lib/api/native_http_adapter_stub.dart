import 'package:dio/dio.dart';
import 'package:http/http.dart' as http;

import 'streaming_http_adapter.dart';

/// The web build's variant, which the conditional import in `api_client.dart`
/// selects when `dart.library.io` is unavailable. Streamed responses go
/// through the browser's `fetch`, so that events arrive as they are sent.
void installNativeHttpAdapter(Dio dio) {
  dio.httpClientAdapter = StreamingHttpAdapter(
    http.Client(),
    dio.httpClientAdapter,
  );
}
