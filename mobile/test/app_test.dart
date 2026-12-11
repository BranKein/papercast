import 'dart:async';

import 'package:flutter/cupertino.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:http/testing.dart';
import 'package:papercast/app.dart';
import 'package:papercast/core/api/api_client.dart';
import 'package:papercast/core/api/fake_api.dart';
import 'package:papercast/core/api/http_api_client.dart';
import 'package:papercast/core/api/models.dart';
import 'package:papercast/core/auth/token_store.dart';
import 'package:papercast/core/config.dart';
import 'package:papercast/features/auth/application/session_controller.dart';
import 'package:papercast/features/auth/data/google_sign_in_service.dart';
import 'package:papercast/features/player/application/player_controller.dart';
import 'package:papercast/shared/providers/api_providers.dart';
import 'package:papercast/shared/providers/core_providers.dart';
import 'package:shared_preferences/shared_preferences.dart';

import 'support/fake_audio_engine.dart';

class _PendingGoogle implements GoogleIdTokenSource {
  final response = Completer<String?>();

  @override
  Future<String?> signIn() => response.future;

  @override
  Future<void> signOut() async {}
}

const _saved = UserTokens(access: 'saved-access', refresh: 'saved-refresh');

void main() {
  late MemoryTokenStore store;

  setUp(() {
    store = MemoryTokenStore();
    SharedPreferences.setMockInitialValues({});
  });

  Future<ProviderContainer> launch(
    WidgetTester tester, {
    GoogleIdTokenSource google = const FakeGoogleIdTokenSource(),
    PapercastApi Function(Ref)? api,
  }) async {
    final container = ProviderContainer.test(
      overrides: [
        tokenStoreProvider.overrideWithValue(store),
        audioEngineFactoryProvider.overrideWithValue((_) => FakeAudioEngine()),
        googleIdTokenSourceProvider.overrideWithValue(google),
        apiProvider.overrideWith(api ?? (_) => FakeApi(tokenStore: store)),
      ],
    );
    await tester.pumpWidget(
      UncontrolledProviderScope(
        container: container,
        child: const PapercastApp(),
      ),
    );
    await tester.pumpAndSettle();
    return container;
  }

  if (useMock) {
    testWidgets('mock build signs in with its default providers', (
      tester,
    ) async {
      await tester.pumpWidget(const ProviderScope(child: PapercastApp()));
      await tester.pumpAndSettle();
      await tester.tap(find.text('Google로 로그인'));
      await tester.pumpAndSettle();
      expect(find.text('듣기'), findsOneWidget);
    });
  }

  testWidgets('Google button disables while signing in and opens episodes', (
    tester,
  ) async {
    final google = _PendingGoogle();
    final container = await launch(tester, google: google);
    final button = find.byType(CupertinoButton);
    expect(find.text('Papercast'), findsOneWidget);
    expect(find.text('Google로 로그인'), findsOneWidget);
    expect(tester.getSize(button).height, greaterThanOrEqualTo(44));

    await tester.tap(button);
    await tester.pump();
    expect(find.text('로그인 중이에요'), findsOneWidget);
    expect(tester.widget<CupertinoButton>(button).onPressed, isNull);

    google.response.complete(await const FakeGoogleIdTokenSource().signIn());
    await tester.pumpAndSettle();
    expect(find.text('듣기'), findsOneWidget);
    expect(await store.read(), isNotNull);

    await container.read(sessionControllerProvider.notifier).signOut();
    await tester.pumpAndSettle();
    expect(find.text('Google로 로그인'), findsOneWidget);
    expect(find.text('세션이 만료됐어요'), findsNothing);
  });

  testWidgets('invitation denial shows the Korean error and allows retry', (
    tester,
  ) async {
    final client = MockClient((request) async {
      expect(request.url.path, '/auth/google');
      return http.Response(
        '{"error":{"code":"not_invited","message":"This email is not invited."}}',
        403,
      );
    });
    addTearDown(client.close);
    final container = await launch(
      tester,
      api: (_) => HttpApiClient(
        baseUrl: 'https://api.example.invalid',
        client: client,
        tokenStore: store,
      ),
    );

    await tester.tap(find.text('Google로 로그인'));
    await tester.pumpAndSettle();
    expect(find.text('초대된 계정으로만 로그인할 수 있어요'), findsOneWidget);
    expect(
      tester.widget<CupertinoButton>(find.byType(CupertinoButton)).onPressed,
      isNotNull,
    );
    expect(
      container.read(sessionControllerProvider).error,
      SessionError.invitationDenied,
    );
    expect(await store.read(), isNull);
  });

  testWidgets('signed-out sessions cannot open protected routes', (
    tester,
  ) async {
    final container = await launch(tester);
    final router = container.read(routerProvider);
    for (final path in ['/episodes', '/settings', '/player/mock-02']) {
      router.go(path);
      await tester.pumpAndSettle();
      expect(router.routeInformationProvider.value.uri.path, '/sign-in');
      expect(find.text('Google로 로그인'), findsOneWidget);
    }
  });

  testWidgets('saved session opens episodes and permits player navigation', (
    tester,
  ) async {
    await store.write(_saved);
    final container = await launch(tester);
    final router = container.read(routerProvider);
    expect(find.text('듣기'), findsOneWidget);
    router.go('/player/mock-02');
    await tester.pumpAndSettle();
    expect(find.text('재생'), findsOneWidget);

    router.go('/sign-in');
    await tester.pumpAndSettle();
    expect(router.routeInformationProvider.value.uri.path, '/episodes');
  });

  testWidgets('cold-start player deep link survives session restoration', (
    tester,
  ) async {
    await store.write(_saved);
    final dispatcher = tester.binding.platformDispatcher;
    dispatcher.defaultRouteNameTestValue = '/player/mock-02?test=1';
    addTearDown(dispatcher.clearDefaultRouteNameTestValue);
    final container = await launch(tester);
    final router = container.read(routerProvider);
    expect(
      router.routeInformationProvider.value.uri.toString(),
      '/player/mock-02?test=1',
    );
    expect(find.text('재생'), findsOneWidget);
  });

  testWidgets('a protected API call with a rejected refresh shows expiry', (
    tester,
  ) async {
    await store.write(_saved);
    var rejectEpisodes = false;
    final client = MockClient((request) async {
      if (request.url.path == '/me') {
        return http.Response(
          '{"user_id":"mock","email":"listener@example.invalid",'
          '"created_at":"2026-12-10T00:00:00Z","status":"active"}',
          200,
        );
      }
      if (request.url.path == '/episodes' && !rejectEpisodes) {
        return http.Response('{"items":[],"next_cursor":null}', 200);
      }
      return http.Response('', 401);
    });
    addTearDown(client.close);
    final container = await launch(
      tester,
      api: (ref) => HttpApiClient(
        baseUrl: 'https://api.example.invalid',
        client: client,
        tokenStore: store,
        onSessionExpired: () =>
            ref.read(sessionControllerProvider.notifier).expire(),
      ),
    );

    expect(find.text('듣기'), findsOneWidget);
    rejectEpisodes = true;
    await expectLater(
      container.read(apiProvider).listEpisodes(),
      throwsA(isA<SessionExpired>()),
    );
    await tester.pumpAndSettle();
    expect(find.text('Google로 로그인'), findsOneWidget);
    expect(find.text('세션이 만료됐어요'), findsOneWidget);
  });
}
