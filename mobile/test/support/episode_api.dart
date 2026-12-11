import 'dart:async';

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:papercast/core/api/api_client.dart';
import 'package:papercast/core/api/fake_api.dart';
import 'package:papercast/core/api/models.dart';
import 'package:papercast/core/auth/token_store.dart';
import 'package:papercast/features/auth/application/session_controller.dart';
import 'package:papercast/features/auth/data/google_sign_in_service.dart';
import 'package:papercast/shared/providers/api_providers.dart';

class EpisodeTestApi implements PapercastApi {
  EpisodeTestApi(this.fake);

  final FakeApi fake;
  final requests = <(String?, int?)>[];
  Future<EpisodePage> Function(String? cursor, int? limit)? list;
  UserProfile? profile;

  @override
  Future<EpisodePage> listEpisodes({String? cursor, int? limit}) {
    requests.add((cursor, limit));
    return list?.call(cursor, limit) ??
        fake.listEpisodes(cursor: cursor, limit: limit);
  }

  @override
  Future<UserProfile> getProfile() async => profile ?? await fake.getProfile();

  @override
  Future<void> logout([String? refreshToken]) => fake.logout(refreshToken);

  @override
  dynamic noSuchMethod(Invocation invocation) => super.noSuchMethod(invocation);
}

Future<(ProviderContainer, EpisodeTestApi, MemoryTokenStore)>
episodeFixture() async {
  final store = MemoryTokenStore();
  final fake = FakeApi(tokenStore: store);
  await fake.signInWithGoogle('test-token');
  final api = EpisodeTestApi(fake);
  final container = ProviderContainer.test(
    overrides: [
      tokenStoreProvider.overrideWithValue(store),
      apiProvider.overrideWithValue(api),
      googleIdTokenSourceProvider.overrideWithValue(
        const FakeGoogleIdTokenSource(),
      ),
    ],
  );
  return (container, api, store);
}

ListeningProgress testProgress(ListeningState state, {int day = 10}) =>
    ListeningProgress(
      positionS: 720.5,
      durationS: 2880,
      state: state,
      updatedAt: DateTime.utc(2026, 12, day),
      deviceId: 'test',
    );

Future<SessionState> waitForSession(ProviderContainer container) {
  final ready = Completer<SessionState>();
  final subscription = container.listen<SessionState>(
    sessionControllerProvider,
    (SessionState? _, SessionState next) {
      if (next.status != SessionStatus.unknown) ready.complete(next);
    },
  );
  return ready.future.whenComplete(subscription.close);
}
