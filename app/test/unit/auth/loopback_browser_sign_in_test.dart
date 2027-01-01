import 'dart:io';

import 'package:assistant_app/features/auth/browser_sign_in.dart';
import 'package:assistant_app/features/auth/browser_sign_in_io.dart';
import 'package:flutter_test/flutter_test.dart';

final _signInPage = Uri.parse('https://assistant.example.com/oauth/authorize');

Future<int> _get(Uri url) async {
  final client = HttpClient();
  try {
    final response = await (await client.getUrl(url)).close();
    await response.drain<void>();
    return response.statusCode;
  } finally {
    client.close(force: true);
  }
}

void main() {
  test('returns the redirect the browser sends to the loopback port', () async {
    Uri? launched;
    var returned = false;
    final signIn = LoopbackBrowserSignIn(
      launchBrowser: (url) async {
        launched = url;
        return true;
      },
      onReturn: () async => returned = true,
    );
    final redirectUri = Uri.parse(await signIn.prepareRedirectUri());
    expect(redirectUri.host, '127.0.0.1');
    expect(redirectUri.port, isNonZero);

    final result = signIn.open(_signInPage);
    expect(
      await _get(redirectUri.replace(path: '/favicon.ico')),
      HttpStatus.notFound,
      reason: 'only the callback path ends the sign-in',
    );
    expect(
      await _get(
        redirectUri.replace(queryParameters: {'code': 'c', 'state': 's'}),
      ),
      HttpStatus.ok,
    );

    expect((await result)?.queryParameters, {'code': 'c', 'state': 's'});
    expect(launched, _signInPage);
    expect(returned, isTrue, reason: 'the app comes back to the front');
    await expectLater(
      _get(redirectUri),
      throwsA(isA<SocketException>()),
      reason: 'the port closes after the redirect',
    );
  });

  test('cancel ends a sign-in the user abandoned in the browser', () async {
    final signIn = LoopbackBrowserSignIn(
      launchBrowser: (_) async => true,
      onReturn: () async {},
    );
    await signIn.prepareRedirectUri();
    final result = expectLater(
      signIn.open(_signInPage),
      throwsA(isA<BrowserSignInCancelled>()),
    );
    signIn.cancel();
    await result;
  });

  test('gives up when no redirect arrives in time', () async {
    final signIn = LoopbackBrowserSignIn(
      launchBrowser: (_) async => true,
      onReturn: () async {},
      timeout: const Duration(milliseconds: 20),
    );
    await signIn.prepareRedirectUri();
    await expectLater(
      signIn.open(_signInPage),
      throwsA(isA<BrowserSignInCancelled>()),
    );
  });

  test('fails at once when no browser opens', () async {
    final signIn = LoopbackBrowserSignIn(
      launchBrowser: (_) async => false,
      onReturn: () async {},
    );
    await signIn.prepareRedirectUri();
    await expectLater(signIn.open(_signInPage), throwsA(isA<StateError>()));
  });
}
