import 'dart:async';

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:http/testing.dart';
import 'package:papercast/core/api/fake_api.dart';
import 'package:papercast/core/api/http_api_client.dart';
import 'package:papercast/core/api/models.dart';
import 'package:papercast/core/auth/token_store.dart';
import 'package:papercast/features/auth/application/session_controller.dart';
import 'package:papercast/features/auth/data/google_sign_in_service.dart';
import 'package:papercast/shared/providers/api_providers.dart';

const _saved = UserTokens(access: 'saved-access', refresh: 'saved-refresh');

class _Google implements GoogleIdTokenSource {
  _Google({this.cancel = false});

  final bool cancel;
  int signOuts = 0;

  @override
  Future<String?> signIn() =>
      cancel ? Future.value(null) : const FakeGoogleIdTokenSource().signIn();

  @override
  Future<void> signOut() async => signOuts++;
}

void main() {
  late MemoryTokenStore store;
  late _Google google;

  setUp(() {
    store = MemoryTokenStore();
    google = _Google();
  });

  Future<ProviderContainer> boot({
    Future<http.Response> Function(http.Request)? handle,
  }) async {
    final client = handle == null ? null : MockClient(handle);
    if (client != null) addTearDown(client.close);
    final container = ProviderContainer.test(
      overrides: [
        tokenStoreProvider.overrideWithValue(store),
        googleIdTokenSourceProvider.overrideWithValue(google),
        apiProvider.overrideWith((ref) {
          if (client == null) return FakeApi(tokenStore: store);
          return HttpApiClient(
            baseUrl: 'https://api.example.invalid',
            client: client,
            tokenStore: store,
            onSessionExpired: () =>
                ref.read(sessionControllerProvider.notifier).expire(),
          );
        }),
      ],
    );
    expect(
      container.read(sessionControllerProvider).status,
      SessionStatus.unknown,
    );
    final ready = Completer<void>();
    final subscription = container.listen(sessionControllerProvider, (_, next) {
      if (next.status != SessionStatus.unknown) ready.complete();
    });
    await ready.future;
    subscription.close();
    return container;
  }

  test('boot without tokens is signed out', () async {
    final container = await boot();
    expect(
      container.read(sessionControllerProvider).status,
      SessionStatus.signedOut,
    );
  });

  test('boot restores the saved session and profile', () async {
    await store.write(_saved);
    final container = await boot();
    final session = container.read(sessionControllerProvider);
    expect(session.status, SessionStatus.signedIn);
    expect(session.profile?.userId, 'mock-listener');
    expect(await store.read(), same(_saved));
  });

  test(
    'Google sign-in stores tokens, and sign-out clears both sessions',
    () async {
      final container = await boot();
      final controller = container.read(sessionControllerProvider.notifier);
      await controller.signInWithGoogle();
      final session = container.read(sessionControllerProvider);
      expect(session.status, SessionStatus.signedIn);
      expect(session.profile?.userId, 'mock-listener');
      expect(await store.read(), isNotNull);

      await controller.signOut();
      expect(await store.read(), isNull);
      expect(google.signOuts, 1);
      expect(
        container.read(sessionControllerProvider).status,
        SessionStatus.signedOut,
      );
    },
  );

  test('cancellation leaves the user signed out without an error', () async {
    google = _Google(cancel: true);
    final container = await boot();
    await container.read(sessionControllerProvider.notifier).signInWithGoogle();
    final session = container.read(sessionControllerProvider);
    expect(session.status, SessionStatus.signedOut);
    expect(session.isBusy, isFalse);
    expect(session.error, isNull);
    expect(await store.read(), isNull);
  });

  test('expired credentials clear the store during bootstrap', () async {
    await store.write(_saved);
    final paths = <String>[];
    final container = await boot(
      handle: (request) async {
        paths.add(request.url.path);
        return http.Response('', 401);
      },
    );
    final session = container.read(sessionControllerProvider);
    expect(paths, ['/me', '/auth/refresh']);
    expect(session.status, SessionStatus.signedOut);
    expect(session.expired, isTrue);
    expect(await store.read(), isNull);
  });

  test('a network error during bootstrap keeps saved tokens', () async {
    await store.write(_saved);
    final container = await boot(
      handle: (_) async => throw http.ClientException('Offline'),
    );
    final session = container.read(sessionControllerProvider);
    expect(session.status, SessionStatus.signedIn);
    expect(session.profile, isNull);
    expect(await store.read(), same(_saved));

    await container.read(sessionControllerProvider.notifier).signOut();
    expect(await store.read(), isNull);
    expect(google.signOuts, 1);
    expect(
      container.read(sessionControllerProvider).status,
      SessionStatus.signedOut,
    );
  });

  test(
    'a sign-in network error is reported without creating a session',
    () async {
      final container = await boot(
        handle: (_) async => throw http.ClientException('Offline'),
      );
      await container
          .read(sessionControllerProvider.notifier)
          .signInWithGoogle();
      final session = container.read(sessionControllerProvider);
      expect(session.status, SessionStatus.signedOut);
      expect(session.error, SessionError.network);
      expect(await store.read(), isNull);
    },
  );
}
