import 'dart:async';

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:papercast/core/api/models.dart';
import 'package:papercast/features/auth/application/session_controller.dart';
import 'package:papercast/features/episodes/application/episodes_controller.dart';
import 'package:papercast/features/player/application/audio_url_cache.dart';
import 'package:papercast/features/player/application/player_controller.dart';

import 'support/episode_api.dart' show waitForSession;
import 'support/player_fixture.dart';

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();
  late PlayerFixture fixture;
  late ProviderContainer container;
  var issued = 0;
  var lifetime = const Duration(minutes: 15);

  setUp(() async {
    issued = 0;
    lifetime = const Duration(minutes: 15);
    fixture = await PlayerFixture.create();
    fixture.api.audioResponse = () => AudioDownload(
      url: Uri.parse(
        'https://files.example.invalid/audio?signature=${++issued}',
      ),
      expiresAt: fixture.now.add(lifetime),
      sha256: '',
      size: 0,
    );
    container = fixture.container();
    await waitForSession(container);
  });

  Future<void> settle() => Future<void>.delayed(Duration.zero);

  Future<void> listEpisodes() async {
    container.listen(episodesProvider, (_, _) {});
    await container.read(episodesProvider.future);
    await settle();
  }

  Future<void> openPlayer(String id) async {
    final ready = Completer<void>();
    final subscription = container.listen(playerProvider(id), (_, next) {
      if (!next.loading && !ready.isCompleted) ready.complete();
    });
    await ready.future;
    subscription.close();
  }

  List<String> requested() =>
      fixture.api.audioRequests.map((request) => request.$1).toList();

  test('prefetches only the newest two episodes', () async {
    await listEpisodes();
    expect(requested(), ['mock-01', 'mock-02']);
  });

  test('opening a prefetched episode reuses its URL', () async {
    await listEpisodes();
    await openPlayer('mock-01');
    expect(requested(), ['mock-01', 'mock-02']);
    expect(fixture.engine.loads.single.$1.queryParameters['signature'], '1');
  });

  test('an episode that was not prefetched asks the server', () async {
    await listEpisodes();
    await openPlayer('mock-04');
    expect(requested(), ['mock-01', 'mock-02', 'mock-04']);
  });

  test('a URL close to expiry is not reused', () async {
    lifetime = const Duration(minutes: 2);
    await listEpisodes();
    await openPlayer('mock-01');
    expect(requested(), ['mock-01', 'mock-02', 'mock-01']);
    expect(fixture.engine.loads.single.$1.queryParameters['signature'], '3');
  });

  test('a URL that aged while waiting is not reused', () async {
    await listEpisodes();
    fixture.now = fixture.now.add(const Duration(minutes: 14));
    await openPlayer('mock-01');
    expect(requested().last, 'mock-01');
    expect(fixture.engine.loads.single.$1.queryParameters['signature'], '3');
  });

  test('a failed prefetch falls back to the normal request', () async {
    final good = fixture.api.audioResponse!;
    var failing = true;
    fixture.api.audioResponse = () {
      if (failing) throw StateError('Offline');
      return good();
    };
    await listEpisodes();
    failing = false;
    await openPlayer('mock-01');
    expect(fixture.engine.loads, hasLength(1));
    expect(container.read(playerProvider('mock-01')).failed, isFalse);
    expect(requested(), ['mock-01', 'mock-02', 'mock-01']);
  });

  test('signing out empties the cache', () async {
    await listEpisodes();
    final before = container.read(audioUrlCacheProvider);
    expect(await before.lookup('mock-01'), isNotNull);

    await container.read(sessionControllerProvider.notifier).signOut();
    await settle();
    final after = container.read(audioUrlCacheProvider);
    expect(after, isNot(same(before)));
    expect(await after.lookup('mock-01'), isNull);
    expect(await before.lookup('mock-01'), isNull);
  });
}
