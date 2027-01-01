import 'dart:async';
import 'dart:io';

import 'package:url_launcher/url_launcher.dart';
import 'package:window_manager/window_manager.dart';

import 'browser_sign_in.dart';

BrowserSignInPlatform makeBrowserSignInPlatform() => Platform.isWindows
    ? LoopbackBrowserSignIn(
        launchBrowser: (url) =>
            launchUrl(url, mode: LaunchMode.externalApplication),
        onReturn: () async {
          await windowManager.show();
          await windowManager.focus();
        },
      )
    : NativeBrowserSignIn();

/// Signs in through the default browser and receives the redirect on a
/// loopback port (RFC 8252 §7.3), for platforms without a system sign-in
/// sheet.
class LoopbackBrowserSignIn extends InAppPendingSignIn {
  LoopbackBrowserSignIn({
    required this.launchBrowser,
    required this.onReturn,
    this.timeout = const Duration(minutes: 5),
  });

  final Future<bool> Function(Uri url) launchBrowser;

  /// Brings the app back in front of the browser.
  final Future<void> Function() onReturn;

  final Duration timeout;

  static const _callbackPath = '/oauth/callback';

  HttpServer? _server;

  @override
  bool get canCancel => true;

  @override
  void cancel() {
    unawaited(_server?.close(force: true));
    _server = null;
  }

  @override
  Future<String> prepareRedirectUri() async {
    cancel();
    final server = await HttpServer.bind(InternetAddress.loopbackIPv4, 0);
    _server = server;
    return 'http://127.0.0.1:${server.port}$_callbackPath';
  }

  @override
  Future<Uri?> open(Uri url) async {
    final server = _server;
    if (server == null) throw const BrowserSignInCancelled();
    try {
      // Listen before launching: the browser can redirect right away when the
      // user still has a session. `ignore` keeps a cancelled wait from
      // surfacing as an unhandled error when launching fails.
      final redirect = _awaitRedirect(server)..ignore();
      if (!await launchBrowser(url)) {
        throw StateError('Could not open the browser.');
      }
      final result = await redirect.timeout(
        timeout,
        onTimeout: () => throw const BrowserSignInCancelled(),
      );
      await onReturn();
      return result;
    } finally {
      cancel();
    }
  }

  Future<Uri> _awaitRedirect(HttpServer server) async {
    await for (final request in server) {
      final response = request.response;
      if (request.uri.path != _callbackPath) {
        response.statusCode = HttpStatus.notFound;
        await response.close();
        continue;
      }
      response.headers.contentType = ContentType.html;
      response.write(_returnPage);
      await response.close();
      return request.requestedUri;
    }
    throw const BrowserSignInCancelled();
  }
}

const _returnPage = '''
<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <meta name="color-scheme" content="light dark">
  <title>Assistant</title>
</head>
<body style="font-family: system-ui, sans-serif; text-align: center; padding: 20vh 2rem">
  <p>You can close this tab and return to Assistant.</p>
</body>
</html>
''';
