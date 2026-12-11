import 'dart:async';

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:http/http.dart' as http;
import 'package:papercast/core/api/api_client.dart';
import 'package:papercast/core/api/fake_api.dart';
import 'package:papercast/core/api/models.dart';
import 'package:papercast/core/auth/token_store.dart';
import 'package:papercast/features/player/application/player_controller.dart';
import 'package:papercast/features/player/application/progress_reporter.dart';
import 'package:papercast/shared/providers/api_providers.dart';
import 'package:shared_preferences/shared_preferences.dart';

import 'episode_api.dart';
import 'fake_audio_engine.dart';

class PlayerTestApi extends EpisodeTestApi {
  PlayerTestApi(super.fake);

  final audioRequests = <(String, AudioMode)>[];
  final progressWrites = <(String, ListeningProgress)>[];
  final subtitleRequests = <String>[];
  AudioDownload Function()? audioResponse;
  Completer<void>? audioGate;
  Future<ProgressWriteResult> Function(String, ListeningProgress)? put;
  bool remoteSubtitles = false;

  @override
  Future<EpisodeDetail> getEpisode(String id) => fake.getEpisode(id);

  @override
  Future<AudioDownload> getAudioUrl(
    String id, {
    AudioMode mode = AudioMode.stream,
  }) async {
    audioRequests.add((id, mode));
    await audioGate?.future;
    return audioResponse?.call() ?? await fake.getAudioUrl(id, mode: mode);
  }

  @override
  Future<SignedDownload> getScriptUrl(String id) async {
    subtitleRequests.add('script');
    return remoteSubtitles
        ? SignedDownload(
            url: Uri.parse('https://files.example.invalid/script.md'),
            expiresAt: DateTime.utc(2026, 12, 11),
          )
        : await fake.getScriptUrl(id);
  }

  @override
  Future<SignedDownload> getTimingsUrl(String id) async {
    subtitleRequests.add('timings');
    return remoteSubtitles
        ? SignedDownload(
            url: Uri.parse('https://files.example.invalid/timings.json'),
            expiresAt: DateTime.utc(2026, 12, 11),
          )
        : await fake.getTimingsUrl(id);
  }

  @override
  Future<ProgressResponse> getProgress(String id) => fake.getProgress(id);

  @override
  Future<ProgressWriteResult> putProgress(
    String id,
    ListeningProgress progress,
  ) {
    progressWrites.add((id, progress));
    return put?.call(id, progress) ?? fake.putProgress(id, progress);
  }
}

class PlayerFixture {
  PlayerFixture(this.store, this.api);

  static const id = 'mock-01';
  final MemoryTokenStore store;
  final PlayerTestApi api;
  final engines = <FakeAudioEngine>[];
  FakeAudioEngine get engine => engines.last;
  var now = DateTime.utc(2026, 12, 10);

  static Future<PlayerFixture> create() async {
    SharedPreferences.setMockInitialValues({});
    final store = MemoryTokenStore();
    final fake = FakeApi(tokenStore: store);
    await fake.signInWithGoogle('test-token');
    return PlayerFixture(store, PlayerTestApi(fake));
  }

  ProviderContainer container({http.Client? client, PlayerTimings? timings}) =>
      ProviderContainer.test(
        overrides: [
          tokenStoreProvider.overrideWithValue(store),
          apiProvider.overrideWithValue(api),
          playerClockProvider.overrideWithValue(() => now),
          audioEngineFactoryProvider.overrideWithValue((_) {
            final engine = FakeAudioEngine();
            engines.add(engine);
            return engine;
          }),
          if (client != null)
            playerHttpClientProvider.overrideWithValue(client),
          if (timings != null) playerTimingsProvider.overrideWithValue(timings),
        ],
      );

  Future<void> seedProgress(
    double position, {
    ListeningState state = ListeningState.inProgress,
    DateTime? updatedAt,
  }) => api.fake.putProgress(
    id,
    ListeningProgress(
      positionS: position,
      durationS: 24,
      state: state,
      updatedAt: updatedAt ?? now.subtract(const Duration(minutes: 1)),
      deviceId: 'other-device',
    ),
  );
}
