import 'dart:convert';

import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:papercast/core/api/api_client.dart';
import 'package:papercast/core/api/fake_api.dart';
import 'package:papercast/core/api/http_api_client.dart';
import 'package:papercast/core/api/models.dart';
import 'package:papercast/core/auth/token_store.dart';
import 'package:papercast/core/config.dart';
import 'package:papercast/shared/providers/api_providers.dart';

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  final unauthorized = throwsA(
    isA<ApiException>().having((error) => error.status, 'status', 401),
  );
  final notFound = throwsA(
    isA<ApiException>().having((error) => error.status, 'status', 404),
  );

  late MemoryTokenStore store;
  late FakeApi api;
  late UserTokens tokens;

  setUp(() async {
    store = MemoryTokenStore();
    api = FakeApi(tokenStore: store, now: () => DateTime.utc(2026, 12, 10));
    tokens = await api.signInWithGoogle('example-google-id-token');
  });

  test(
    'providers select the configured API and share the mock token store',
    () async {
      final container = ProviderContainer();
      addTearDown(container.dispose);
      final selected = container.read(apiProvider);
      final tokenStore = container.read(tokenStoreProvider);

      if (useMock) {
        expect(selected, isA<FakeApi>());
        expect(tokenStore, isA<MemoryTokenStore>());
        final issued = await selected.signInWithGoogle(
          'example-google-id-token',
        );
        expect((await tokenStore.read())?.refresh, issued.refresh);
        expect((await selected.listEpisodes()).items, hasLength(4));
      } else {
        expect(selected, isA<HttpApiClient>());
        expect(tokenStore, isA<SecureTokenStore>());
      }
    },
  );

  test(
    'rotates refresh on expired access and revokes a reused token family',
    () async {
      api.accessExpired = true;
      await expectLater(api.getProfile(), unauthorized);

      final renewed = await api.refresh(tokens.refresh);
      expect(renewed.refresh, isNot(tokens.refresh));
      expect(renewed.access, isNot(tokens.access));
      expect((await store.read())?.refresh, renewed.refresh);
      expect((await api.getProfile()).userId, 'mock-listener');

      await expectLater(
        api.refresh(tokens.refresh),
        throwsA(isA<SessionExpired>()),
      );
      expect(await store.read(), isNull);
      await expectLater(api.refresh(renewed.refresh), unauthorized);
    },
  );

  test('logout clears the session', () async {
    await api.logout(tokens.refresh);
    expect(await store.read(), isNull);
    await expectLater(api.listEpisodes(), unauthorized);
  });

  test('paginates mock episodes and imports have only audio', () async {
    final first = await api.listEpisodes(limit: 2);
    final last = await api.listEpisodes(cursor: first.nextCursor, limit: 2);
    expect(first.items, hasLength(2));
    expect(last.items, hasLength(2));
    expect(last.nextCursor, isNull);
    final imported = last.items.singleWhere((episode) => episode.imported);
    final detail = await api.getEpisode(imported.id);
    expect(detail.hasScript, isFalse);
    expect(detail.hasTimings, isFalse);
    await expectLater(api.getScriptUrl(imported.id), notFound);
    await expectLater(api.getTimingsUrl(imported.id), notFound);
    expect((await api.getAudioUrl(imported.id)).url.scheme, 'asset');
  });

  test('bundles audio and script timings with matching metadata', () async {
    final page = await api.listEpisodes();
    final details = await Future.wait(
      page.items.map((episode) => api.getEpisode(episode.id)),
    );
    final episode = details.singleWhere((detail) => detail.hasTimings).episode;
    final audio = await api.getAudioUrl(episode.id, mode: AudioMode.download);
    final script = await api.getScriptUrl(episode.id);
    final timings = await api.getTimingsUrl(episode.id);

    expect(audio.url.toString(), 'asset:///assets/mock/sample.m4a');
    expect(audio.expiresAt, DateTime.utc(2026, 12, 10, 0, 15));
    final audioBytes = await rootBundle.load(audio.url.path.substring(1));
    expect(audioBytes.lengthInBytes, audio.size);
    expect(audio.size, lessThanOrEqualTo(300000));
    expect(audio.sha256, matches(RegExp(r'^[0-9a-f]{64}$')));

    final scriptText = await rootBundle.loadString(
      script.url.path.substring(1),
    );
    final scriptLines = RegExp(
      r'^\*\*[^*]+\*\*:',
      multiLine: true,
    ).allMatches(scriptText);
    final timingData = jsonDecode(
      await rootBundle.loadString(timings.url.path.substring(1)),
    ) as JsonObject;
    final lines = (timingData['lines'] as List<Object?>).cast<JsonObject>();
    expect(timingData['version'], 1);
    expect(timingData['duration_s'], episode.durationS);
    expect(lines, hasLength(scriptLines.length));
    expect(lines.first['start_s'], 0);
    expect(lines.last['end_s'], episode.durationS);
  });

  test(
    'progress uses UTC last-write-wins, applies ties and clamps position',
    () async {
      const id = 'mock-01';
      ListeningProgress progress(String when, double position, String device) =>
          ListeningProgress(
            positionS: position,
            durationS: 24,
            state: ListeningState.inProgress,
            updatedAt: DateTime.parse(when),
            deviceId: device,
          );

      expect((await api.getProgress(id)).progress, isNull);
      final newer = await api.putProgress(
        id,
        progress('2026-12-10T00:02:00Z', 4, 'test-device-1'),
      );
      expect(newer.applied, isTrue);
      final older = await api.putProgress(
        id,
        progress('2026-12-10T09:01:00+09:00', 20, 'test-device-2'),
      );
      expect(older.applied, isFalse);
      expect(older.progress.toJson(), newer.progress.toJson());

      final tied = await api.putProgress(
        id,
        progress('2026-12-10T09:02:00+09:00', 50, 'test-device-2'),
      );
      expect(tied.applied, isTrue);
      expect(tied.progress.positionS, 24);
      expect(tied.progress.deviceId, 'test-device-2');
      expect(tied.progress.updatedAt, DateTime.utc(2026, 12, 10, 0, 2));
      expect(
        (await api.getProgress(id)).progress?.toJson(),
        tied.progress.toJson(),
      );
      final summary = tied.progress.summary.toJson();
      expect((await api.getEpisode(id)).episode.listening?.toJson(), summary);
      expect(
        (await api.listEpisodes()).items.first.listening?.toJson(),
        summary,
      );
    },
  );
}
