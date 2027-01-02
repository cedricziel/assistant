//
// AUTO-GENERATED FILE, DO NOT MODIFY!
//

import 'dart:async';

import 'package:built_value/json_object.dart';
import 'package:built_value/serializer.dart';
import 'package:dio/dio.dart';

import 'package:assistant_api/src/api_util.dart';
import 'package:assistant_api/src/model/client_info_schema.dart';
import 'package:assistant_api/src/model/client_registration_schema.dart';
import 'package:assistant_api/src/model/complete_response.dart';
import 'package:assistant_api/src/model/device_code_response_schema.dart';
import 'package:assistant_api/src/model/o_auth_error_response.dart';
import 'package:assistant_api/src/model/protected_resource_metadata.dart';
import 'package:assistant_api/src/model/server_metadata.dart';
import 'package:assistant_api/src/model/token_response.dart';

class OauthApi {
  final Dio _dio;

  final Serializers _serializers;

  const OauthApi(this._dio, this._serializers);

  /// GET /oauth/authorize — render the email step, the password form, or redirect to the org&#39;s IdP.
  ///
  ///
  /// Parameters:
  /// * [responseType]
  /// * [clientId]
  /// * [redirectUri]
  /// * [state]
  /// * [codeChallenge]
  /// * [codeChallengeMethod] - Must be `S256`; `plain` and an omitted value (which RFC 7636 §4.3 defaults to `plain`) are rejected.
  /// * [scope]
  /// * [resource] - RFC 8707 resource the token is for. Only the MCP endpoint URL (`<public base URL>/mcp`) is accepted; any other value is rejected as `invalid_target`. Omit it for a token for the web API.
  /// * [org] - Slug of the org to sign in to. An org in OIDC mode redirects to its own identity provider; a password org shows the password form. Without this parameter a sole OIDC org redirects directly. Otherwise the page asks for email.
  /// * [loginHint] - Email the user already entered. Prefills the password form and is passed on to the org's identity provider as `login_hint`.
  /// * [cancelToken] - A [CancelToken] that can be used to cancel the operation
  /// * [headers] - Can be used to add additional headers to the request
  /// * [extras] - Can be used to add flags to the request
  /// * [validateStatus] - A [ValidateStatus] callback that can be used to determine request success based on the HTTP status of the response
  /// * [onSendProgress] - A [ProgressCallback] that can be used to get the send progress
  /// * [onReceiveProgress] - A [ProgressCallback] that can be used to get the receive progress
  ///
  /// Returns a [Future]
  /// Throws [DioException] if API call or serialization fails
  Future<Response<void>> authorizeGet({
    String? responseType,
    String? clientId,
    String? redirectUri,
    String? state,
    String? codeChallenge,
    String? codeChallengeMethod,
    String? scope,
    String? resource,
    String? org,
    String? loginHint,
    CancelToken? cancelToken,
    Map<String, dynamic>? headers,
    Map<String, dynamic>? extra,
    ValidateStatus? validateStatus,
    ProgressCallback? onSendProgress,
    ProgressCallback? onReceiveProgress,
  }) async {
    final _path = r'/oauth/authorize';
    final _options = Options(
      method: r'GET',
      headers: <String, dynamic>{
        ...?headers,
      },
      extra: <String, dynamic>{
        'secure': <Map<String, String>>[],
        ...?extra,
      },
      validateStatus: validateStatus,
    );

    final _queryParameters = <String, dynamic>{
      r'response_type': encodeQueryParameter(
          _serializers, responseType, const FullType(String)),
      r'client_id':
          encodeQueryParameter(_serializers, clientId, const FullType(String)),
      r'redirect_uri': encodeQueryParameter(
          _serializers, redirectUri, const FullType(String)),
      r'state':
          encodeQueryParameter(_serializers, state, const FullType(String)),
      r'code_challenge': encodeQueryParameter(
          _serializers, codeChallenge, const FullType(String)),
      r'code_challenge_method': encodeQueryParameter(
          _serializers, codeChallengeMethod, const FullType(String)),
      r'scope':
          encodeQueryParameter(_serializers, scope, const FullType(String)),
      r'resource':
          encodeQueryParameter(_serializers, resource, const FullType(String)),
      r'org': encodeQueryParameter(_serializers, org, const FullType(String)),
      r'login_hint':
          encodeQueryParameter(_serializers, loginHint, const FullType(String)),
    };

    final _response = await _dio.request<Object>(
      _path,
      options: _options,
      queryParameters: _queryParameters,
      cancelToken: cancelToken,
      onSendProgress: onSendProgress,
      onReceiveProgress: onReceiveProgress,
    );

    return _response;
  }

  /// POST /oauth/authorize — validate one org&#39;s password credentials, generate an auth code, redirect.
  ///
  ///
  /// Parameters:
  /// * [clientId]
  /// * [org] - Slug of the org the user signs in to. Emails are only unique per org.
  /// * [redirectUri]
  /// * [codeChallenge]
  /// * [codeChallengeMethod] - Must be `S256`.
  /// * [email]
  /// * [password]
  /// * [resource] - RFC 8707 resource the token is for. Only the MCP endpoint URL (`<public base URL>/mcp`) is accepted; any other value is rejected as `invalid_target`. Omit it for a token for the web API.
  /// * [scope]
  /// * [state]
  /// * [cancelToken] - A [CancelToken] that can be used to cancel the operation
  /// * [headers] - Can be used to add additional headers to the request
  /// * [extras] - Can be used to add flags to the request
  /// * [validateStatus] - A [ValidateStatus] callback that can be used to determine request success based on the HTTP status of the response
  /// * [onSendProgress] - A [ProgressCallback] that can be used to get the send progress
  /// * [onReceiveProgress] - A [ProgressCallback] that can be used to get the receive progress
  ///
  /// Returns a [Future]
  /// Throws [DioException] if API call or serialization fails
  Future<Response<void>> authorizePost({
    required String clientId,
    required String org,
    required String redirectUri,
    String? codeChallenge,
    String? codeChallengeMethod,
    String? email,
    String? password,
    String? resource,
    String? scope,
    String? state,
    CancelToken? cancelToken,
    Map<String, dynamic>? headers,
    Map<String, dynamic>? extra,
    ValidateStatus? validateStatus,
    ProgressCallback? onSendProgress,
    ProgressCallback? onReceiveProgress,
  }) async {
    final _path = r'/oauth/authorize';
    final _options = Options(
      method: r'POST',
      headers: <String, dynamic>{
        ...?headers,
      },
      extra: <String, dynamic>{
        'secure': <Map<String, String>>[],
        ...?extra,
      },
      contentType: 'application/x-www-form-urlencoded',
      validateStatus: validateStatus,
    );

    dynamic _bodyData;

    try {
      _bodyData = <String, dynamic>{
        r'client_id': encodeQueryParameter(
            _serializers, clientId, const FullType(String)),
        r'code_challenge': encodeQueryParameter(
            _serializers, codeChallenge, const FullType(String)),
        r'code_challenge_method': encodeQueryParameter(
            _serializers, codeChallengeMethod, const FullType(String)),
        r'email':
            encodeQueryParameter(_serializers, email, const FullType(String)),
        r'org': encodeQueryParameter(_serializers, org, const FullType(String)),
        r'password': encodeQueryParameter(
            _serializers, password, const FullType(String)),
        r'redirect_uri': encodeQueryParameter(
            _serializers, redirectUri, const FullType(String)),
        r'resource': encodeQueryParameter(
            _serializers, resource, const FullType(String)),
        r'scope':
            encodeQueryParameter(_serializers, scope, const FullType(String)),
        r'state':
            encodeQueryParameter(_serializers, state, const FullType(String)),
      };
    } catch (error, stackTrace) {
      throw DioException(
        requestOptions: _options.compose(
          _dio.options,
          _path,
        ),
        type: DioExceptionType.unknown,
        error: error,
        stackTrace: stackTrace,
      );
    }

    final _response = await _dio.request<Object>(
      _path,
      data: _bodyData,
      options: _options,
      cancelToken: cancelToken,
      onSendProgress: onSendProgress,
      onReceiveProgress: onReceiveProgress,
    );

    return _response;
  }

  /// GET /oauth/callback — handle the IdP redirect.
  ///
  ///
  /// Parameters:
  /// * [code] - Authorization code from the IdP.
  /// * [state] - The `state` value we sent when redirecting to the IdP.
  /// * [error] - Error code (if the IdP denied the request).
  /// * [errorDescription] - Human-readable error description from the IdP.
  /// * [cancelToken] - A [CancelToken] that can be used to cancel the operation
  /// * [headers] - Can be used to add additional headers to the request
  /// * [extras] - Can be used to add flags to the request
  /// * [validateStatus] - A [ValidateStatus] callback that can be used to determine request success based on the HTTP status of the response
  /// * [onSendProgress] - A [ProgressCallback] that can be used to get the send progress
  /// * [onReceiveProgress] - A [ProgressCallback] that can be used to get the receive progress
  ///
  /// Returns a [Future]
  /// Throws [DioException] if API call or serialization fails
  Future<Response<void>> callback({
    String? code,
    String? state,
    String? error,
    String? errorDescription,
    CancelToken? cancelToken,
    Map<String, dynamic>? headers,
    Map<String, dynamic>? extra,
    ValidateStatus? validateStatus,
    ProgressCallback? onSendProgress,
    ProgressCallback? onReceiveProgress,
  }) async {
    final _path = r'/oauth/callback';
    final _options = Options(
      method: r'GET',
      headers: <String, dynamic>{
        ...?headers,
      },
      extra: <String, dynamic>{
        'secure': <Map<String, String>>[],
        ...?extra,
      },
      validateStatus: validateStatus,
    );

    final _queryParameters = <String, dynamic>{
      r'code': encodeQueryParameter(_serializers, code, const FullType(String)),
      r'state':
          encodeQueryParameter(_serializers, state, const FullType(String)),
      r'error':
          encodeQueryParameter(_serializers, error, const FullType(String)),
      r'error_description': encodeQueryParameter(
          _serializers, errorDescription, const FullType(String)),
    };

    final _response = await _dio.request<Object>(
      _path,
      options: _options,
      queryParameters: _queryParameters,
      cancelToken: cancelToken,
      onSendProgress: onSendProgress,
      onReceiveProgress: onReceiveProgress,
    );

    return _response;
  }

  /// GET /oauth/complete — return the authorization code as JSON.
  ///
  ///
  /// Parameters:
  /// * [code] - Authorization code from the authorize endpoint.
  /// * [state] - Client-supplied state (forwarded from the authorize request).
  /// * [error] - Error code (if authorization failed).
  /// * [errorDescription] - Human-readable error description.
  /// * [cancelToken] - A [CancelToken] that can be used to cancel the operation
  /// * [headers] - Can be used to add additional headers to the request
  /// * [extras] - Can be used to add flags to the request
  /// * [validateStatus] - A [ValidateStatus] callback that can be used to determine request success based on the HTTP status of the response
  /// * [onSendProgress] - A [ProgressCallback] that can be used to get the send progress
  /// * [onReceiveProgress] - A [ProgressCallback] that can be used to get the receive progress
  ///
  /// Returns a [Future] containing a [Response] with a [CompleteResponse] as data
  /// Throws [DioException] if API call or serialization fails
  Future<Response<CompleteResponse>> complete({
    String? code,
    String? state,
    String? error,
    String? errorDescription,
    CancelToken? cancelToken,
    Map<String, dynamic>? headers,
    Map<String, dynamic>? extra,
    ValidateStatus? validateStatus,
    ProgressCallback? onSendProgress,
    ProgressCallback? onReceiveProgress,
  }) async {
    final _path = r'/oauth/complete';
    final _options = Options(
      method: r'GET',
      headers: <String, dynamic>{
        ...?headers,
      },
      extra: <String, dynamic>{
        'secure': <Map<String, String>>[],
        ...?extra,
      },
      validateStatus: validateStatus,
    );

    final _queryParameters = <String, dynamic>{
      r'code': encodeQueryParameter(_serializers, code, const FullType(String)),
      r'state':
          encodeQueryParameter(_serializers, state, const FullType(String)),
      r'error':
          encodeQueryParameter(_serializers, error, const FullType(String)),
      r'error_description': encodeQueryParameter(
          _serializers, errorDescription, const FullType(String)),
    };

    final _response = await _dio.request<Object>(
      _path,
      options: _options,
      queryParameters: _queryParameters,
      cancelToken: cancelToken,
      onSendProgress: onSendProgress,
      onReceiveProgress: onReceiveProgress,
    );

    CompleteResponse? _responseData;

    try {
      final rawResponse = _response.data;
      _responseData = rawResponse == null
          ? null
          : _serializers.deserialize(
              rawResponse,
              specifiedType: const FullType(CompleteResponse),
            ) as CompleteResponse;
    } catch (error, stackTrace) {
      throw DioException(
        requestOptions: _response.requestOptions,
        response: _response,
        type: DioExceptionType.unknown,
        error: error,
        stackTrace: stackTrace,
      );
    }

    return Response<CompleteResponse>(
      data: _responseData,
      headers: _response.headers,
      isRedirect: _response.isRedirect,
      requestOptions: _response.requestOptions,
      redirects: _response.redirects,
      statusCode: _response.statusCode,
      statusMessage: _response.statusMessage,
      extra: _response.extra,
    );
  }

  /// POST /oauth/device — initiate the device authorization flow.
  ///
  ///
  /// Parameters:
  /// * [clientId]
  /// * [scope]
  /// * [cancelToken] - A [CancelToken] that can be used to cancel the operation
  /// * [headers] - Can be used to add additional headers to the request
  /// * [extras] - Can be used to add flags to the request
  /// * [validateStatus] - A [ValidateStatus] callback that can be used to determine request success based on the HTTP status of the response
  /// * [onSendProgress] - A [ProgressCallback] that can be used to get the send progress
  /// * [onReceiveProgress] - A [ProgressCallback] that can be used to get the receive progress
  ///
  /// Returns a [Future] containing a [Response] with a [DeviceCodeResponseSchema] as data
  /// Throws [DioException] if API call or serialization fails
  Future<Response<DeviceCodeResponseSchema>> deviceInitiate({
    required String clientId,
    String? scope,
    CancelToken? cancelToken,
    Map<String, dynamic>? headers,
    Map<String, dynamic>? extra,
    ValidateStatus? validateStatus,
    ProgressCallback? onSendProgress,
    ProgressCallback? onReceiveProgress,
  }) async {
    final _path = r'/oauth/device';
    final _options = Options(
      method: r'POST',
      headers: <String, dynamic>{
        ...?headers,
      },
      extra: <String, dynamic>{
        'secure': <Map<String, String>>[],
        ...?extra,
      },
      contentType: 'application/x-www-form-urlencoded',
      validateStatus: validateStatus,
    );

    dynamic _bodyData;

    try {
      _bodyData = <String, dynamic>{
        r'client_id': encodeQueryParameter(
            _serializers, clientId, const FullType(String)),
        r'scope':
            encodeQueryParameter(_serializers, scope, const FullType(String)),
      };
    } catch (error, stackTrace) {
      throw DioException(
        requestOptions: _options.compose(
          _dio.options,
          _path,
        ),
        type: DioExceptionType.unknown,
        error: error,
        stackTrace: stackTrace,
      );
    }

    final _response = await _dio.request<Object>(
      _path,
      data: _bodyData,
      options: _options,
      cancelToken: cancelToken,
      onSendProgress: onSendProgress,
      onReceiveProgress: onReceiveProgress,
    );

    DeviceCodeResponseSchema? _responseData;

    try {
      final rawResponse = _response.data;
      _responseData = rawResponse == null
          ? null
          : _serializers.deserialize(
              rawResponse,
              specifiedType: const FullType(DeviceCodeResponseSchema),
            ) as DeviceCodeResponseSchema;
    } catch (error, stackTrace) {
      throw DioException(
        requestOptions: _response.requestOptions,
        response: _response,
        type: DioExceptionType.unknown,
        error: error,
        stackTrace: stackTrace,
      );
    }

    return Response<DeviceCodeResponseSchema>(
      data: _responseData,
      headers: _response.headers,
      isRedirect: _response.isRedirect,
      requestOptions: _response.requestOptions,
      redirects: _response.redirects,
      statusCode: _response.statusCode,
      statusMessage: _response.statusMessage,
      extra: _response.extra,
    );
  }

  /// GET /oauth/device/verify — render page where user enters the code.
  ///
  ///
  /// Parameters:
  /// * [userCode]
  /// * [cancelToken] - A [CancelToken] that can be used to cancel the operation
  /// * [headers] - Can be used to add additional headers to the request
  /// * [extras] - Can be used to add flags to the request
  /// * [validateStatus] - A [ValidateStatus] callback that can be used to determine request success based on the HTTP status of the response
  /// * [onSendProgress] - A [ProgressCallback] that can be used to get the send progress
  /// * [onReceiveProgress] - A [ProgressCallback] that can be used to get the receive progress
  ///
  /// Returns a [Future]
  /// Throws [DioException] if API call or serialization fails
  Future<Response<void>> deviceVerifyPage({
    String? userCode,
    CancelToken? cancelToken,
    Map<String, dynamic>? headers,
    Map<String, dynamic>? extra,
    ValidateStatus? validateStatus,
    ProgressCallback? onSendProgress,
    ProgressCallback? onReceiveProgress,
  }) async {
    final _path = r'/oauth/device/verify';
    final _options = Options(
      method: r'GET',
      headers: <String, dynamic>{
        ...?headers,
      },
      extra: <String, dynamic>{
        'secure': <Map<String, String>>[],
        ...?extra,
      },
      validateStatus: validateStatus,
    );

    final _queryParameters = <String, dynamic>{
      r'user_code':
          encodeQueryParameter(_serializers, userCode, const FullType(String)),
    };

    final _response = await _dio.request<Object>(
      _path,
      options: _options,
      queryParameters: _queryParameters,
      cancelToken: cancelToken,
      onSendProgress: onSendProgress,
      onReceiveProgress: onReceiveProgress,
    );

    return _response;
  }

  /// POST /oauth/device/verify — user approves the device code.
  ///
  ///
  /// Parameters:
  /// * [email] - Email for authentication.
  /// * [org] - Slug of the org the user signs in to. Emails are only unique per org.
  /// * [password] - Password for authentication.
  /// * [userCode]
  /// * [cancelToken] - A [CancelToken] that can be used to cancel the operation
  /// * [headers] - Can be used to add additional headers to the request
  /// * [extras] - Can be used to add flags to the request
  /// * [validateStatus] - A [ValidateStatus] callback that can be used to determine request success based on the HTTP status of the response
  /// * [onSendProgress] - A [ProgressCallback] that can be used to get the send progress
  /// * [onReceiveProgress] - A [ProgressCallback] that can be used to get the receive progress
  ///
  /// Returns a [Future]
  /// Throws [DioException] if API call or serialization fails
  Future<Response<void>> deviceVerifySubmit({
    required String email,
    required String org,
    required String password,
    required String userCode,
    CancelToken? cancelToken,
    Map<String, dynamic>? headers,
    Map<String, dynamic>? extra,
    ValidateStatus? validateStatus,
    ProgressCallback? onSendProgress,
    ProgressCallback? onReceiveProgress,
  }) async {
    final _path = r'/oauth/device/verify';
    final _options = Options(
      method: r'POST',
      headers: <String, dynamic>{
        ...?headers,
      },
      extra: <String, dynamic>{
        'secure': <Map<String, String>>[],
        ...?extra,
      },
      contentType: 'application/x-www-form-urlencoded',
      validateStatus: validateStatus,
    );

    dynamic _bodyData;

    try {
      _bodyData = <String, dynamic>{
        r'email':
            encodeQueryParameter(_serializers, email, const FullType(String)),
        r'org': encodeQueryParameter(_serializers, org, const FullType(String)),
        r'password': encodeQueryParameter(
            _serializers, password, const FullType(String)),
        r'user_code': encodeQueryParameter(
            _serializers, userCode, const FullType(String)),
      };
    } catch (error, stackTrace) {
      throw DioException(
        requestOptions: _options.compose(
          _dio.options,
          _path,
        ),
        type: DioExceptionType.unknown,
        error: error,
        stackTrace: stackTrace,
      );
    }

    final _response = await _dio.request<Object>(
      _path,
      data: _bodyData,
      options: _options,
      cancelToken: cancelToken,
      onSendProgress: onSendProgress,
      onReceiveProgress: onReceiveProgress,
    );

    return _response;
  }

  /// POST /oauth/authorize/identify — find the org an email signs in to.
  /// A sole match continues in that org (IdP redirect or password form); no match or several get the same org-slug form so the response does not say which case applied.
  ///
  /// Parameters:
  /// * [clientId]
  /// * [email] - Email used to find the org the user signs in to.
  /// * [redirectUri]
  /// * [codeChallenge]
  /// * [codeChallengeMethod] - Must be `S256`.
  /// * [resource] - RFC 8707 resource the token is for. Only the MCP endpoint URL (`<public base URL>/mcp`) is accepted; any other value is rejected as `invalid_target`. Omit it for a token for the web API.
  /// * [scope]
  /// * [state]
  /// * [cancelToken] - A [CancelToken] that can be used to cancel the operation
  /// * [headers] - Can be used to add additional headers to the request
  /// * [extras] - Can be used to add flags to the request
  /// * [validateStatus] - A [ValidateStatus] callback that can be used to determine request success based on the HTTP status of the response
  /// * [onSendProgress] - A [ProgressCallback] that can be used to get the send progress
  /// * [onReceiveProgress] - A [ProgressCallback] that can be used to get the receive progress
  ///
  /// Returns a [Future]
  /// Throws [DioException] if API call or serialization fails
  Future<Response<void>> identifyPost({
    required String clientId,
    required String email,
    required String redirectUri,
    String? codeChallenge,
    String? codeChallengeMethod,
    String? resource,
    String? scope,
    String? state,
    CancelToken? cancelToken,
    Map<String, dynamic>? headers,
    Map<String, dynamic>? extra,
    ValidateStatus? validateStatus,
    ProgressCallback? onSendProgress,
    ProgressCallback? onReceiveProgress,
  }) async {
    final _path = r'/oauth/authorize/identify';
    final _options = Options(
      method: r'POST',
      headers: <String, dynamic>{
        ...?headers,
      },
      extra: <String, dynamic>{
        'secure': <Map<String, String>>[],
        ...?extra,
      },
      contentType: 'application/x-www-form-urlencoded',
      validateStatus: validateStatus,
    );

    dynamic _bodyData;

    try {
      _bodyData = <String, dynamic>{
        r'client_id': encodeQueryParameter(
            _serializers, clientId, const FullType(String)),
        r'code_challenge': encodeQueryParameter(
            _serializers, codeChallenge, const FullType(String)),
        r'code_challenge_method': encodeQueryParameter(
            _serializers, codeChallengeMethod, const FullType(String)),
        r'email':
            encodeQueryParameter(_serializers, email, const FullType(String)),
        r'redirect_uri': encodeQueryParameter(
            _serializers, redirectUri, const FullType(String)),
        r'resource': encodeQueryParameter(
            _serializers, resource, const FullType(String)),
        r'scope':
            encodeQueryParameter(_serializers, scope, const FullType(String)),
        r'state':
            encodeQueryParameter(_serializers, state, const FullType(String)),
      };
    } catch (error, stackTrace) {
      throw DioException(
        requestOptions: _options.compose(
          _dio.options,
          _path,
        ),
        type: DioExceptionType.unknown,
        error: error,
        stackTrace: stackTrace,
      );
    }

    final _response = await _dio.request<Object>(
      _path,
      data: _bodyData,
      options: _options,
      cancelToken: cancelToken,
      onSendProgress: onSendProgress,
      onReceiveProgress: onReceiveProgress,
    );

    return _response;
  }

  /// GET /.well-known/oauth-authorization-server
  ///
  ///
  /// Parameters:
  /// * [cancelToken] - A [CancelToken] that can be used to cancel the operation
  /// * [headers] - Can be used to add additional headers to the request
  /// * [extras] - Can be used to add flags to the request
  /// * [validateStatus] - A [ValidateStatus] callback that can be used to determine request success based on the HTTP status of the response
  /// * [onSendProgress] - A [ProgressCallback] that can be used to get the send progress
  /// * [onReceiveProgress] - A [ProgressCallback] that can be used to get the receive progress
  ///
  /// Returns a [Future] containing a [Response] with a [ServerMetadata] as data
  /// Throws [DioException] if API call or serialization fails
  Future<Response<ServerMetadata>> metadata({
    CancelToken? cancelToken,
    Map<String, dynamic>? headers,
    Map<String, dynamic>? extra,
    ValidateStatus? validateStatus,
    ProgressCallback? onSendProgress,
    ProgressCallback? onReceiveProgress,
  }) async {
    final _path = r'/.well-known/oauth-authorization-server';
    final _options = Options(
      method: r'GET',
      headers: <String, dynamic>{
        ...?headers,
      },
      extra: <String, dynamic>{
        'secure': <Map<String, String>>[],
        ...?extra,
      },
      validateStatus: validateStatus,
    );

    final _response = await _dio.request<Object>(
      _path,
      options: _options,
      cancelToken: cancelToken,
      onSendProgress: onSendProgress,
      onReceiveProgress: onReceiveProgress,
    );

    ServerMetadata? _responseData;

    try {
      final rawResponse = _response.data;
      _responseData = rawResponse == null
          ? null
          : _serializers.deserialize(
              rawResponse,
              specifiedType: const FullType(ServerMetadata),
            ) as ServerMetadata;
    } catch (error, stackTrace) {
      throw DioException(
        requestOptions: _response.requestOptions,
        response: _response,
        type: DioExceptionType.unknown,
        error: error,
        stackTrace: stackTrace,
      );
    }

    return Response<ServerMetadata>(
      data: _responseData,
      headers: _response.headers,
      isRedirect: _response.isRedirect,
      requestOptions: _response.requestOptions,
      redirects: _response.redirects,
      statusCode: _response.statusCode,
      statusMessage: _response.statusMessage,
      extra: _response.extra,
    );
  }

  /// GET /.well-known/oauth-protected-resource/mcp
  ///
  ///
  /// Parameters:
  /// * [cancelToken] - A [CancelToken] that can be used to cancel the operation
  /// * [headers] - Can be used to add additional headers to the request
  /// * [extras] - Can be used to add flags to the request
  /// * [validateStatus] - A [ValidateStatus] callback that can be used to determine request success based on the HTTP status of the response
  /// * [onSendProgress] - A [ProgressCallback] that can be used to get the send progress
  /// * [onReceiveProgress] - A [ProgressCallback] that can be used to get the receive progress
  ///
  /// Returns a [Future] containing a [Response] with a [ProtectedResourceMetadata] as data
  /// Throws [DioException] if API call or serialization fails
  Future<Response<ProtectedResourceMetadata>> protectedResourceMetadata({
    CancelToken? cancelToken,
    Map<String, dynamic>? headers,
    Map<String, dynamic>? extra,
    ValidateStatus? validateStatus,
    ProgressCallback? onSendProgress,
    ProgressCallback? onReceiveProgress,
  }) async {
    final _path = r'/.well-known/oauth-protected-resource/mcp';
    final _options = Options(
      method: r'GET',
      headers: <String, dynamic>{
        ...?headers,
      },
      extra: <String, dynamic>{
        'secure': <Map<String, String>>[],
        ...?extra,
      },
      validateStatus: validateStatus,
    );

    final _response = await _dio.request<Object>(
      _path,
      options: _options,
      cancelToken: cancelToken,
      onSendProgress: onSendProgress,
      onReceiveProgress: onReceiveProgress,
    );

    ProtectedResourceMetadata? _responseData;

    try {
      final rawResponse = _response.data;
      _responseData = rawResponse == null
          ? null
          : _serializers.deserialize(
              rawResponse,
              specifiedType: const FullType(ProtectedResourceMetadata),
            ) as ProtectedResourceMetadata;
    } catch (error, stackTrace) {
      throw DioException(
        requestOptions: _response.requestOptions,
        response: _response,
        type: DioExceptionType.unknown,
        error: error,
        stackTrace: stackTrace,
      );
    }

    return Response<ProtectedResourceMetadata>(
      data: _responseData,
      headers: _response.headers,
      isRedirect: _response.isRedirect,
      requestOptions: _response.requestOptions,
      redirects: _response.redirects,
      statusCode: _response.statusCode,
      statusMessage: _response.statusMessage,
      extra: _response.extra,
    );
  }

  /// POST /oauth/register — register a new OAuth2 client.
  ///
  ///
  /// Parameters:
  /// * [clientRegistrationSchema]
  /// * [cancelToken] - A [CancelToken] that can be used to cancel the operation
  /// * [headers] - Can be used to add additional headers to the request
  /// * [extras] - Can be used to add flags to the request
  /// * [validateStatus] - A [ValidateStatus] callback that can be used to determine request success based on the HTTP status of the response
  /// * [onSendProgress] - A [ProgressCallback] that can be used to get the send progress
  /// * [onReceiveProgress] - A [ProgressCallback] that can be used to get the receive progress
  ///
  /// Returns a [Future] containing a [Response] with a [ClientInfoSchema] as data
  /// Throws [DioException] if API call or serialization fails
  Future<Response<ClientInfoSchema>> register({
    required ClientRegistrationSchema clientRegistrationSchema,
    CancelToken? cancelToken,
    Map<String, dynamic>? headers,
    Map<String, dynamic>? extra,
    ValidateStatus? validateStatus,
    ProgressCallback? onSendProgress,
    ProgressCallback? onReceiveProgress,
  }) async {
    final _path = r'/oauth/register';
    final _options = Options(
      method: r'POST',
      headers: <String, dynamic>{
        ...?headers,
      },
      extra: <String, dynamic>{
        'secure': <Map<String, String>>[],
        ...?extra,
      },
      contentType: 'application/json',
      validateStatus: validateStatus,
    );

    dynamic _bodyData;

    try {
      const _type = FullType(ClientRegistrationSchema);
      _bodyData = _serializers.serialize(clientRegistrationSchema,
          specifiedType: _type);
    } catch (error, stackTrace) {
      throw DioException(
        requestOptions: _options.compose(
          _dio.options,
          _path,
        ),
        type: DioExceptionType.unknown,
        error: error,
        stackTrace: stackTrace,
      );
    }

    final _response = await _dio.request<Object>(
      _path,
      data: _bodyData,
      options: _options,
      cancelToken: cancelToken,
      onSendProgress: onSendProgress,
      onReceiveProgress: onReceiveProgress,
    );

    ClientInfoSchema? _responseData;

    try {
      final rawResponse = _response.data;
      _responseData = rawResponse == null
          ? null
          : _serializers.deserialize(
              rawResponse,
              specifiedType: const FullType(ClientInfoSchema),
            ) as ClientInfoSchema;
    } catch (error, stackTrace) {
      throw DioException(
        requestOptions: _response.requestOptions,
        response: _response,
        type: DioExceptionType.unknown,
        error: error,
        stackTrace: stackTrace,
      );
    }

    return Response<ClientInfoSchema>(
      data: _responseData,
      headers: _response.headers,
      isRedirect: _response.isRedirect,
      requestOptions: _response.requestOptions,
      redirects: _response.redirects,
      statusCode: _response.statusCode,
      statusMessage: _response.statusMessage,
      extra: _response.extra,
    );
  }

  /// POST /oauth/revoke — revoke a refresh or access token.
  /// Presenting either token proves possession, so no client authentication is needed. Revocation ends all of the token owner&#39;s sessions (every access token and refresh token), not just the one presented; this is the logout call.
  ///
  /// Parameters:
  /// * [token]
  /// * [clientId]
  /// * [tokenTypeHint]
  /// * [cancelToken] - A [CancelToken] that can be used to cancel the operation
  /// * [headers] - Can be used to add additional headers to the request
  /// * [extras] - Can be used to add flags to the request
  /// * [validateStatus] - A [ValidateStatus] callback that can be used to determine request success based on the HTTP status of the response
  /// * [onSendProgress] - A [ProgressCallback] that can be used to get the send progress
  /// * [onReceiveProgress] - A [ProgressCallback] that can be used to get the receive progress
  ///
  /// Returns a [Future]
  /// Throws [DioException] if API call or serialization fails
  Future<Response<void>> revoke({
    required String token,
    String? clientId,
    String? tokenTypeHint,
    CancelToken? cancelToken,
    Map<String, dynamic>? headers,
    Map<String, dynamic>? extra,
    ValidateStatus? validateStatus,
    ProgressCallback? onSendProgress,
    ProgressCallback? onReceiveProgress,
  }) async {
    final _path = r'/oauth/revoke';
    final _options = Options(
      method: r'POST',
      headers: <String, dynamic>{
        ...?headers,
      },
      extra: <String, dynamic>{
        'secure': <Map<String, String>>[],
        ...?extra,
      },
      contentType: 'application/x-www-form-urlencoded',
      validateStatus: validateStatus,
    );

    dynamic _bodyData;

    try {
      _bodyData = <String, dynamic>{
        r'client_id': encodeQueryParameter(
            _serializers, clientId, const FullType(String)),
        r'token':
            encodeQueryParameter(_serializers, token, const FullType(String)),
        r'token_type_hint': encodeQueryParameter(
            _serializers, tokenTypeHint, const FullType(String)),
      };
    } catch (error, stackTrace) {
      throw DioException(
        requestOptions: _options.compose(
          _dio.options,
          _path,
        ),
        type: DioExceptionType.unknown,
        error: error,
        stackTrace: stackTrace,
      );
    }

    final _response = await _dio.request<Object>(
      _path,
      data: _bodyData,
      options: _options,
      cancelToken: cancelToken,
      onSendProgress: onSendProgress,
      onReceiveProgress: onReceiveProgress,
    );

    return _response;
  }

  /// POST /oauth/token
  ///
  ///
  /// Parameters:
  /// * [grantType]
  /// * [clientId]
  /// * [code] - Authorization code (for `authorization_code` grant).
  /// * [codeVerifier] - PKCE verifier (RFC 7636).
  /// * [deviceCode] - Device code (for device code grant).
  /// * [redirectUri]
  /// * [refreshToken] - Refresh token (for `refresh_token` grant).
  /// * [resource] - RFC 8707 resource the token is for. Only the MCP endpoint URL (`<public base URL>/mcp`) is accepted; any other value is rejected as `invalid_target`. On `authorization_code` and `refresh_token` it must equal the resource the grant was authorized for; omit it to inherit that one. The device code grant takes it here, as the device authorization request carries none.
  /// * [cancelToken] - A [CancelToken] that can be used to cancel the operation
  /// * [headers] - Can be used to add additional headers to the request
  /// * [extras] - Can be used to add flags to the request
  /// * [validateStatus] - A [ValidateStatus] callback that can be used to determine request success based on the HTTP status of the response
  /// * [onSendProgress] - A [ProgressCallback] that can be used to get the send progress
  /// * [onReceiveProgress] - A [ProgressCallback] that can be used to get the receive progress
  ///
  /// Returns a [Future] containing a [Response] with a [TokenResponse] as data
  /// Throws [DioException] if API call or serialization fails
  Future<Response<TokenResponse>> token({
    required String grantType,
    String? clientId,
    String? code,
    String? codeVerifier,
    String? deviceCode,
    String? redirectUri,
    String? refreshToken,
    String? resource,
    CancelToken? cancelToken,
    Map<String, dynamic>? headers,
    Map<String, dynamic>? extra,
    ValidateStatus? validateStatus,
    ProgressCallback? onSendProgress,
    ProgressCallback? onReceiveProgress,
  }) async {
    final _path = r'/oauth/token';
    final _options = Options(
      method: r'POST',
      headers: <String, dynamic>{
        ...?headers,
      },
      extra: <String, dynamic>{
        'secure': <Map<String, String>>[],
        ...?extra,
      },
      contentType: 'application/x-www-form-urlencoded',
      validateStatus: validateStatus,
    );

    dynamic _bodyData;

    try {
      _bodyData = <String, dynamic>{
        r'client_id': encodeQueryParameter(
            _serializers, clientId, const FullType(String)),
        r'code':
            encodeQueryParameter(_serializers, code, const FullType(String)),
        r'code_verifier': encodeQueryParameter(
            _serializers, codeVerifier, const FullType(String)),
        r'device_code': encodeQueryParameter(
            _serializers, deviceCode, const FullType(String)),
        r'grant_type': encodeQueryParameter(
            _serializers, grantType, const FullType(String)),
        r'redirect_uri': encodeQueryParameter(
            _serializers, redirectUri, const FullType(String)),
        r'refresh_token': encodeQueryParameter(
            _serializers, refreshToken, const FullType(String)),
        r'resource': encodeQueryParameter(
            _serializers, resource, const FullType(String)),
      };
    } catch (error, stackTrace) {
      throw DioException(
        requestOptions: _options.compose(
          _dio.options,
          _path,
        ),
        type: DioExceptionType.unknown,
        error: error,
        stackTrace: stackTrace,
      );
    }

    final _response = await _dio.request<Object>(
      _path,
      data: _bodyData,
      options: _options,
      cancelToken: cancelToken,
      onSendProgress: onSendProgress,
      onReceiveProgress: onReceiveProgress,
    );

    TokenResponse? _responseData;

    try {
      final rawResponse = _response.data;
      _responseData = rawResponse == null
          ? null
          : _serializers.deserialize(
              rawResponse,
              specifiedType: const FullType(TokenResponse),
            ) as TokenResponse;
    } catch (error, stackTrace) {
      throw DioException(
        requestOptions: _response.requestOptions,
        response: _response,
        type: DioExceptionType.unknown,
        error: error,
        stackTrace: stackTrace,
      );
    }

    return Response<TokenResponse>(
      data: _responseData,
      headers: _response.headers,
      isRedirect: _response.isRedirect,
      requestOptions: _response.requestOptions,
      redirects: _response.redirects,
      statusCode: _response.statusCode,
      statusMessage: _response.statusMessage,
      extra: _response.extra,
    );
  }
}
