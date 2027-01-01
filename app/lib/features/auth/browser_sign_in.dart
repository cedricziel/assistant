import 'dart:convert';

import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_web_auth_2/flutter_web_auth_2.dart';

import 'browser_sign_in_io.dart'
    if (dart.library.js_interop) 'browser_sign_in_web.dart'
    as platform;

/// App route the server redirects to with the authorization code.
const browserSignInCallbackPath = '/login/callback';

/// A sign-in started in this browser tab, kept until the server redirects
/// back to the app with an authorization code.
class PendingBrowserSignIn {
  const PendingBrowserSignIn({
    required this.serverUrl,
    required this.clientId,
    required this.redirectUri,
    required this.verifier,
    required this.state,
  });

  final String serverUrl;
  final String clientId;
  final String redirectUri;

  /// PKCE code verifier for the challenge sent to `/oauth/authorize`.
  final String verifier;

  /// Value the callback must echo back; guards against forged redirects.
  final String state;

  String encode() => jsonEncode({
    'serverUrl': serverUrl,
    'clientId': clientId,
    'redirectUri': redirectUri,
    'verifier': verifier,
    'state': state,
  });

  static PendingBrowserSignIn? decode(String raw) {
    try {
      final json = jsonDecode(raw) as Map<String, dynamic>;
      return PendingBrowserSignIn(
        serverUrl: json['serverUrl'] as String,
        clientId: json['clientId'] as String,
        redirectUri: json['redirectUri'] as String,
        verifier: json['verifier'] as String,
        state: json['state'] as String,
      );
    } catch (_) {
      return null;
    }
  }
}

/// Thrown by [BrowserSignInPlatform.open] when the user closes the sign-in
/// sheet without finishing.
class BrowserSignInCancelled implements Exception {
  const BrowserSignInCancelled();
}

/// Where the server's sign-in page opens and how its redirect comes back.
///
/// Web: the app's own window leaves for the server and returns to
/// [browserSignInCallbackPath], so the pending sign-in waits in storage.
/// iOS and macOS: the system sign-in sheet (`ASWebAuthenticationSession`)
/// opens and hands the redirect back to [open] directly.
/// Windows: the default browser opens and redirects to a loopback port the app
/// listens on until [open] returns.
abstract class BrowserSignInPlatform {
  /// Server the app is served from (web), or null when the user enters one.
  String? get hostedServerUrl;

  /// Returns the redirect URI to register, ready to receive the redirect.
  Future<String> prepareRedirectUri();

  /// Whether the app has to offer a way out of a waiting [open], because the
  /// sign-in page cannot report that the user gave up.
  bool get canCancel;

  /// Stops receiving the redirect; a waiting [open] throws
  /// [BrowserSignInCancelled]. Does nothing when no sign-in is running.
  void cancel();

  void savePending(PendingBrowserSignIn value);

  /// Returns the pending sign-in and forgets it, so a code is used once.
  PendingBrowserSignIn? takePending();

  /// Opens the sign-in page at [url]. Returns the redirect the server sent
  /// back, or null when the page left the app and the redirect arrives at
  /// [browserSignInCallbackPath] instead. Throws [BrowserSignInCancelled].
  Future<Uri?> open(Uri url);
}

final browserSignInPlatformProvider = Provider<BrowserSignInPlatform>(
  (ref) => platform.makeBrowserSignInPlatform(),
);

/// Private-use URI scheme for the native redirect (RFC 8252 §7.1).
const nativeSignInScheme = 'com.cedricziel.assistant';

/// Keeps the pending sign-in in memory, for apps that keep running while the
/// sign-in page is open.
abstract class InAppPendingSignIn implements BrowserSignInPlatform {
  PendingBrowserSignIn? _pending;

  @override
  String? get hostedServerUrl => null;

  @override
  void savePending(PendingBrowserSignIn value) => _pending = value;

  @override
  PendingBrowserSignIn? takePending() {
    final value = _pending;
    _pending = null;
    return value;
  }
}

class NativeBrowserSignIn extends InAppPendingSignIn {
  @override
  Future<String> prepareRedirectUri() async =>
      '$nativeSignInScheme:/oauth/callback';

  @override
  bool get canCancel => false;

  @override
  void cancel() {}

  @override
  Future<Uri?> open(Uri url) async {
    try {
      final result = await FlutterWebAuth2.authenticate(
        url: url.toString(),
        callbackUrlScheme: nativeSignInScheme,
      );
      return Uri.parse(result);
    } on PlatformException catch (e) {
      if (e.code == 'CANCELED') throw const BrowserSignInCancelled();
      rethrow;
    }
  }
}
