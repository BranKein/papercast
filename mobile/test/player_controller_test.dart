import 'dart:async';

import 'package:flutter/widgets.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:just_audio/just_audio.dart' show ProcessingState;
import 'package:papercast/core/api/api_client.dart';
import 'package:papercast/core/api/models.dart';
import 'package:papercast/features/episodes/application/episodes_controller.dart';
import 'package:papercast/features/player/application/player_controller.dart';
import 'package:papercast/features/player/application/progress_reporter.dart';

import 'support/episode_api.dart' show waitForSession;
import 'support/player_fixture.dart';

const _id = PlayerFixture.id;
final _provider = playerProvider(_id);
const _expired = ApiException(status: 403, code: 'expired', message: 'Expired');

void main() {
  final binding = TestWidgetsFlutterBinding.ensureInitialized();
  late PlayerFixture fixture;
  late ProviderContainer container;

  setUp(() async {
    fixture = await PlayerFixture.create();
    container = fixture.container();
    await waitForSession(container);
  });

  Future<void> settle() => Future<void>.delayed(Duration.zero);

  Future<ProviderSubscription<PlayerState>> open([String id = _id]) async {
    final provider = playerProvider(id);
    final ready = Completer<void>();
    final subscription = container.listen(provider, (_, next) {
      if (!next.loading && !ready.isCompleted) ready.complete();
    });
    await ready.future;
    return subscription;
  }

  for (final (position, state, expected) in [
    (4.9, ListeningState.inProgress, Duration.zero),
    (5.0, ListeningState.inProgress, const Duration(seconds: 5)),
    (18.0, ListeningState.finished, Duration.zero),
  ]) {
    test('resume from $position seconds in ${state.wireValue}', () async {
      await fixture.seedProgress(position, state: state);
      await open();
      expect(fixture.engine.loads.single.$2, expected);
      expect(container.read(_provider).position, expected);
      expect(fixture.api.audioRequests, [(_id, AudioMode.stream)]);
      expect(fixture.engine.speeds, [1.0]);
      expect(fixture.api.progressWrites, isEmpty);
    });
  }

  for (final proactive in [false, true]) {
    test('refreshes the signed URL and resumes at the same position '
        '(${proactive ? 'near expiry' : 'HTTP 403'})', () async {
      var issued = 0;
      fixture.api.audioResponse = () => AudioDownload(
        url: Uri.parse(
          'https://files.example.invalid/audio?signature=${++issued}',
        ),
        expiresAt: fixture.now.add(const Duration(minutes: 15)),
        sha256: '',
        size: 0,
      );
      await open();
      final controller = container.read(_provider.notifier);
      await controller.play();
      await settle();
      const position = Duration(seconds: 9, milliseconds: 125);
      if (proactive) fixture.now = fixture.now.add(const Duration(minutes: 15));
      fixture.engine.tick(position);
      await settle();
      if (!proactive) fixture.engine.fail(_expired);
      await settle();
      expect(fixture.engine.loads, hasLength(2));
      expect(fixture.engine.loads.last.$2, position);
      expect(
        fixture.engine.loads.last.$1,
        isNot(fixture.engine.loads.first.$1),
      );
      expect(fixture.engine.playing, isTrue);
      expect(container.read(_provider).playing, isTrue);
    });
  }

  test(
    'throttles progress and flushes on pause, seek and route disposal',
    () async {
      final subscription = await open();
      final controller = container.read(_provider.notifier);
      final engine = fixture.engine;
      await controller.play();
      final opened = fixture.now;
      fixture.now = opened.add(const Duration(seconds: 9));
      engine.tick(const Duration(seconds: 9));
      await settle();
      expect(fixture.api.progressWrites, isEmpty);
      fixture.now = opened.add(const Duration(seconds: 10));
      engine.tick(const Duration(seconds: 10));
      await settle();
      fixture.now = opened.add(const Duration(seconds: 11));
      engine.tick(const Duration(seconds: 11));
      await settle();
      expect(fixture.api.progressWrites.map((write) => write.$2.positionS), [
        10,
      ]);

      await controller.pause();
      await controller.seek(const Duration(seconds: 15));
      await settle();
      await controller.play();
      await settle();
      engine.tick(const Duration(seconds: 17));
      await settle();
      subscription.close();
      await container.pump();
      await settle();

      final written = fixture.api.progressWrites
          .map((write) => write.$2)
          .toList();
      expect(written.map((value) => value.positionS), [10, 11, 15, 17]);
      expect(written.map((value) => value.durationS).toSet(), {24.0});
      expect(written.map((value) => value.deviceId).toSet(), hasLength(1));
      expect(written.first.deviceId, isNotEmpty);
      expect(written.first.updatedAt, opened.add(const Duration(seconds: 10)));
      expect(written.every((value) => value.updatedAt.isUtc), isTrue);
      expect(engine.disposed, isTrue);

      await open();
      expect(fixture.engine.loads.single.$2, const Duration(seconds: 17));
    },
  );

  test('flushes on backgrounding and keeps playing', () async {
    binding.handleAppLifecycleStateChanged(AppLifecycleState.resumed);
    addTearDown(() {
      binding.handleAppLifecycleStateChanged(AppLifecycleState.resumed);
    });
    await open();
    await container.read(_provider.notifier).play();
    fixture.engine.tick(const Duration(seconds: 7));
    await settle();
    binding.handleAppLifecycleStateChanged(AppLifecycleState.inactive);
    await settle();
    binding.handleAppLifecycleStateChanged(AppLifecycleState.hidden);
    binding.handleAppLifecycleStateChanged(AppLifecycleState.paused);
    await settle();
    expect(fixture.api.progressWrites.single.$2.positionS, 7);
    expect(fixture.engine.playing, isTrue);
    binding.handleAppLifecycleStateChanged(AppLifecycleState.hidden);
    binding.handleAppLifecycleStateChanged(AppLifecycleState.inactive);
  });

  for (final (end, state) in [
    (23, ListeningState.finished),
    (18, ListeningState.inProgress),
  ]) {
    test(
      'completion at $end of 24 seconds writes ${state.wireValue}',
      () async {
        await open();
        await container.read(_provider.notifier).play();
        await settle();
        fixture.engine.complete(Duration(seconds: end));
        await settle();
        expect(fixture.api.progressWrites.single.$2.state, state);
        expect(fixture.engine.playing, isFalse);
      },
    );
  }

  test(
    'a rejected update refreshes the list without moving the audio',
    () async {
      container.listen(episodesProvider, (_, _) {});
      await container.read(episodesProvider.future);
      await open();
      await fixture.seedProgress(
        21,
        updatedAt: fixture.now.add(const Duration(minutes: 1)),
      );
      await container
          .read(_provider.notifier)
          .seek(const Duration(seconds: 10));
      await settle();

      expect(fixture.engine.seeks, [const Duration(seconds: 10)]);
      expect(container.read(_provider).position, const Duration(seconds: 10));
      expect((await fixture.api.fake.getProgress(_id)).progress?.positionS, 21);
      final list = await container.read(episodesProvider.future);
      expect(list.continueEpisode?.listening?.positionS, 21);
    },
  );

  test(
    'failed writes keep the latest sample and retry on app resume',
    () async {
      binding.handleAppLifecycleStateChanged(AppLifecycleState.resumed);
      await open();
      final controller = container.read(_provider.notifier);
      fixture.api.put = (_, _) async => throw const ApiException(
        status: 503,
        code: 'unavailable',
        message: 'Try later',
      );
      await controller.seek(const Duration(seconds: 6));
      await settle();
      fixture.now = fixture.now.add(const Duration(seconds: 1));
      await controller.seek(const Duration(seconds: 12));
      await settle();
      final pending = fixture.api.progressWrites.last.$2;
      expect((await fixture.api.fake.getProgress(_id)).progress, isNull);

      binding.handleAppLifecycleStateChanged(AppLifecycleState.inactive);
      await settle();
      fixture.api.put = null;
      fixture.now = fixture.now.add(const Duration(seconds: 1));
      binding.handleAppLifecycleStateChanged(AppLifecycleState.resumed);
      await settle();

      final saved = (await fixture.api.fake.getProgress(_id)).progress!;
      expect(saved.positionS, 12);
      expect(saved.updatedAt, pending.updatedAt);
    },
  );

  test(
    'switching or closing saves progress, and a new episode restores speed',
    () async {
      final first = await open();
      final controller = container.read(_provider.notifier);
      await controller.setSpeed(1.5);
      await controller.play();
      fixture.engine.tick(const Duration(seconds: 6));
      await settle();
      first.close();
      await open('mock-04');
      await container.pump();
      await settle();

      expect(fixture.api.progressWrites.single.$1, _id);
      expect(fixture.api.progressWrites.single.$2.positionS, 6);
      expect(container.read(playerProvider('mock-04')).speed, 1.5);
      expect(fixture.engine.speeds, [1.5]);
    },
  );

  test('opens an imported episode without fetching subtitles', () async {
    await open('mock-04');
    expect(container.read(playerProvider('mock-04')).subtitles, isEmpty);
    expect(fixture.api.subtitleRequests, isEmpty);
    await container.read(playerProvider('mock-04').notifier).play();
    expect(fixture.engine.playing, isTrue);
  });

  test('quick samples coalesce while a write is in flight', () async {
    await open();
    final first = Completer<ProgressWriteResult>();
    final reporter = container.read(progressReporterProvider);
    fixture.api.put = (_, _) => first.future;
    final controller = container.read(_provider.notifier);
    await controller.seek(const Duration(seconds: 5));
    await settle();
    await controller.seek(const Duration(seconds: 6));
    await controller.seek(const Duration(seconds: 7));
    expect(fixture.api.progressWrites, hasLength(1));

    fixture.api.put = null;
    first.completeError(StateError('Offline'));
    await reporter.flush(_id);
    expect(fixture.api.progressWrites.map((write) => write.$2.positionS), [
      5,
      7,
    ]);
  });

  group('loading and buffering feedback', () {
    const fast = PlayerTimings(
      watch: Duration(milliseconds: 5),
      stall: Duration(milliseconds: 20),
      timeout: Duration(milliseconds: 80),
    );

    Future<void> until(bool Function(PlayerState) done) {
      final reached = Completer<void>();
      final subscription = container.listen(_provider, (_, next) {
        if (done(next) && !reached.isCompleted) reached.complete();
      }, fireImmediately: true);
      return reached.future
          .timeout(const Duration(seconds: 2))
          .whenComplete(subscription.close);
    }

    test('moves from getting the URL to preparing the audio', () async {
      fixture.api.audioGate = Completer<void>();
      container.read(_provider);
      await until((state) => state.episode != null);
      await settle();
      var state = container.read(_provider);
      expect((state.loading, state.stage), (true, LoadStage.connecting));

      final prepared = Completer<void>();
      fixture.engine.loadGate = prepared;
      fixture.api.audioGate!.complete();
      await until((state) => state.stage == LoadStage.preparing);
      state = container.read(_provider);
      expect((state.loading, state.failed), (true, false));

      prepared.complete();
      await until((state) => !state.loading);
      expect(container.read(_provider).failed, isFalse);
    });

    test(
      'shows buffering as soon as play is pressed until sound starts',
      () async {
        final subscription = await open();
        final controller = container.read(_provider.notifier);
        expect(container.read(_provider).buffering, isFalse);

        await controller.play();
        await settle();
        expect(container.read(_provider).playing, isTrue);
        expect(container.read(_provider).buffering, isTrue);

        fixture.engine.tick(const Duration(milliseconds: 400));
        await settle();
        expect(container.read(_provider).buffering, isFalse);
        subscription.close();
      },
    );

    test('shows engine buffering with progress, then clears', () async {
      final subscription = await open();
      final engine = fixture.engine;
      await container.read(_provider.notifier).play();
      engine.tick(const Duration(seconds: 1));
      await settle();

      engine.buffer(const Duration(seconds: 6));
      engine.state(true, ProcessingState.buffering);
      await settle();
      final state = container.read(_provider);
      expect(
        (state.buffering, state.buffered),
        (true, const Duration(seconds: 6)),
      );

      engine.state(true, ProcessingState.ready);
      await settle();
      expect(container.read(_provider).buffering, isFalse);
      subscription.close();
    });

    test('shows buffering when playback stops advancing', () async {
      container = fixture.container(timings: fast);
      await waitForSession(container);
      final subscription = await open();
      await container.read(_provider.notifier).play();
      fixture.engine.tick(const Duration(seconds: 1));
      await settle();
      expect(container.read(_provider).buffering, isFalse);

      await until((state) => state.buffering);
      expect(container.read(_provider).failed, isFalse);
      fixture.engine.tick(const Duration(seconds: 2));
      await until((state) => !state.buffering);
      subscription.close();
    });

    test('offers a retry when nothing plays before the timeout', () async {
      container = fixture.container(timings: fast);
      await waitForSession(container);
      final subscription = await open();
      await container.read(_provider.notifier).play();

      await until((state) => state.failed);
      final state = container.read(_provider);
      expect((state.buffering, state.playing), (false, false));
      expect(fixture.engine.playing, isFalse);
      subscription.close();
    });

    test('fails when the server address or audio never arrives', () async {
      container = fixture.container(timings: fast);
      await waitForSession(container);
      fixture.api.audioGate = Completer<void>();
      container.read(_provider);
      await until((state) => state.failed);
      expect(container.read(_provider).loading, isFalse);

      fixture.api.audioGate = null;
      await container.read(_provider.notifier).retry();
      expect(container.read(_provider).failed, isFalse);
      expect(container.read(_provider).loading, isFalse);
    });
  });
}
