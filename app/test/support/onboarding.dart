import 'dart:convert';
import 'dart:typed_data';

import 'package:assistant_app/api/api_client.dart';
import 'package:assistant_app/features/contexts/models/context_model.dart';
import 'package:assistant_app/features/contexts/providers/context_providers.dart';
import 'package:dio/dio.dart';

/// Answers the onboarding status and persona creation; 404 for the rest.
class OnboardingServer implements HttpClientAdapter {
  OnboardingServer({this.hasPersona = false, this.statusCode = 200}) {
    client.dioForTesting.httpClientAdapter = this;
  }

  final bool hasPersona;
  final int statusCode;
  final client = ApiClient(baseUrl: 'http://fake', token: 'tok');

  /// IDs of the personas the app created.
  final createdIds = <String>[];

  @override
  Future<ResponseBody> fetch(
    RequestOptions options,
    Stream<Uint8List>? requestStream,
    Future<void>? cancelFuture,
  ) async {
    if (options.path.endsWith('/onboarding-status')) {
      return _json(statusCode, {'has_persona': hasPersona});
    }
    if (options.path == '/api/personas' && options.method == 'POST') {
      final data = options.data as Map;
      createdIds.add(data['id'] as String);
      return _json(201, {
        'id': data['id'],
        'name': data['name'],
        'can_edit_starter_prompts': true,
        'created_at': '2026-01-01T00:00:00Z',
        'updated_at': '2026-01-01T00:00:00Z',
        'files': <Object>[],
        'starter_prompts': <String>[],
        'skill_access_mode': 'all',
      });
    }
    return _json(404, {'error': 'not found'});
  }

  ResponseBody _json(int status, Object body) => ResponseBody.fromString(
    jsonEncode(body),
    status,
    headers: {
      Headers.contentTypeHeader: [Headers.jsonContentType],
    },
  );

  @override
  void close({bool force = false}) {}
}

/// An active context with the given ID.
class FixedContext extends ActiveContextNotifier {
  FixedContext(this.id);

  final String id;

  @override
  Future<AssistantContext?> build() async => AssistantContext(
    id: id,
    name: 'Work',
    serverUrl: 'http://fake',
    createdAt: DateTime.utc(2024),
  );
}
