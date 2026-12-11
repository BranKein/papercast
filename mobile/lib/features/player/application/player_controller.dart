import 'dart:async';
import 'dart:convert';

import 'package:flutter/foundation.dart' show debugPrint, kDebugMode;
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:http/http.dart' as http;
import 'package:just_audio/just_audio.dart' as audio;
import 'package:shared_preferences/shared_preferences.dart';

import '../../../core/api/api_client.dart';
import '../../../core/api/models.dart';
import '../../../shared/providers/api_providers.dart';
import '../data/audio_engine.dart';
import 'audio_url_cache.dart';
import 'progress_reporter.dart';
import 'subtitles.dart';

final audioEngineFactoryProvider =
    Provider<AudioEngine Function(AudioCommands)>((_) => JustAudioEngine.new);

final playerHttpClientProvider = Provider<http.Client>((ref) {
  final client = http.Client();
  ref.onDispose(client.close);
  return client;
});

/// How long a step may stay silent before the player shows "buffering"
/// ([stall]), and before it gives up and offers a retry ([timeout]).
final class PlayerTimings {
  const PlayerTimings({
    this.watch = const Duration(milliseconds: 500),
    this.stall = const Duration(seconds: 1),
    this.timeout = const Duration(seconds: 20),
  });

  final Duration watch;
  final Duration stall;
  final Duration timeout;
}

final playerTimingsProvider = Provider<PlayerTimings>(
  (_) => const PlayerTimings(),
);

enum LoadStage { connecting, preparing }

final playerProvider = NotifierProvider.autoDispose
    .family<PlayerController, PlayerState, String>(PlayerController.new);

final class PlayerState {
  const PlayerState({
    this.episode,
    this.position = Duration.zero,
    this.duration,
    this.playing = false,
    this.loading = true,
    this.buffering = false,
    this.buffered = Duration.zero,
    this.stage = LoadStage.connecting,
    this.failed = false,
    this.speed = 1.0,
    this.subtitles,
  });

  final Episode? episode;
  final Duration position;
  final Duration? duration;
  final bool playing;
  final bool loading;
  final bool buffering;
  final Duration buffered;
  final LoadStage stage;
  final bool failed;
  final double speed;
  final List<SubtitleLine>? subtitles;

  int? get activeSubtitle => subtitles == null
      ? null
      : currentSubtitleIndex(subtitles!, _seconds(position));

  PlayerState copyWith({
    Episode? episode,
    Duration? position,
    Duration? duration,
    bool? playing,
    bool? loading,
    bool? buffering,
    Duration? buffered,
    LoadStage? stage,
    bool? failed,
    double? speed,
    List<SubtitleLine>? subtitles,
  }) => PlayerState(
    episode: episode ?? this.episode,
    position: position ?? this.position,
    duration: duration ?? this.duration,
    playing: playing ?? this.playing,
    loading: loading ?? this.loading,
    buffering: buffering ?? this.buffering,
    buffered: buffered ?? this.buffered,
    stage: stage ?? this.stage,
    failed: failed ?? this.failed,
    speed: speed ?? this.speed,
    subtitles: subtitles ?? this.subtitles,
  );
}

final class PlayerController extends Notifier<PlayerState>
    implements AudioCommands {
  PlayerController(this.id);

  static const resumeMinimum = Duration(seconds: 5);
  static const _endMargin = Duration(seconds: 2);
  static const _refreshMargin = Duration(seconds: 30);
  static const _speedKey = 'papercast_playback_speed';

  final String id;
  late final PapercastApi _api;
  late final ProgressReporter _reporter;
  late final DateTime Function() _now;
  late final http.Client _http;
  late final Future<SharedPreferences> _preferences;
  late final AudioEngine Function(AudioCommands) _createEngine;
  late final PlayerTimings _timings;
  late final AudioUrlCache _urlCache;
  final _subscriptions = <StreamSubscription<Object?>>[];
  AudioEngine? _engine;
  AudioDownload? _source;
  Timer? _expiryTimer;
  Timer? _watchTimer;
  // Why the buffering label is up: the engine says so, the user pressed play
  // and nothing has sounded yet, or playback has stopped advancing.
  final _idle = Stopwatch();
  final _sincePlay = Stopwatch();
  var _engineBuffering = false;
  var _awaiting = false;
  var _stalled = false;
  var _soundBase = Duration.zero;
  var _buffered = Duration.zero;
  Duration? _watchPosition;
  Duration? _watchBuffered;
  var _latest = const PlayerState();
  var _initialPosition = Duration.zero;
  (Duration, bool)? _lastSample;
  DateTime? _lastReport;
  Duration? _recoveringAt;
  bool _wantedPlaying = false;
  bool _finished = false;
  bool _completed = false;
  bool _resolvingSource = false;
  bool _seeking = false;
  bool _disposed = false;

  @override
  PlayerState build() {
    _api = ref.read(apiProvider);
    _reporter = ref.read(progressReporterProvider);
    _now = ref.read(playerClockProvider);
    _http = ref.read(playerHttpClientProvider);
    _preferences = ref.read(playerPreferencesProvider);
    _createEngine = ref.read(audioEngineFactoryProvider);
    _timings = ref.read(playerTimingsProvider);
    _urlCache = ref.read(audioUrlCacheProvider);

    final lifecycle = AppLifecycleListener(onStateChange: _lifecycleChanged);
    ref.onDispose(() {
      _disposed = true;
      lifecycle.dispose();
      _expiryTimer?.cancel();
      _watchTimer?.cancel();
      unawaited(_flush(position: _currentPosition));
      for (final subscription in _subscriptions) {
        unawaited(subscription.cancel());
      }
      unawaited(_engine?.dispose());
    });
    unawaited(_open());
    return _latest;
  }

  void _show(PlayerState next) {
    if (_disposed) return;
    _latest = next;
    state = next;
  }

  Future<void> _open() async {
    try {
      final (detail, saved, preferences) = await (
        _api.getEpisode(id),
        _readProgress(),
        _preferences,
      ).wait;
      if (_disposed) return;

      final length = _duration(detail.episode.durationS);
      final savedPosition = _duration(saved.progress?.positionS);
      final start =
          saved.progress?.state == ListeningState.inProgress &&
              savedPosition != null &&
              savedPosition >= resumeMinimum
          ? _bound(savedPosition, length)
          : Duration.zero;
      _initialPosition = start;
      final speed = preferences.getDouble(_speedKey) ?? 1.0;
      _show(
        _latest.copyWith(
          episode: detail.episode,
          duration: length,
          position: start,
          speed: _validSpeed(speed) ? speed : 1.0,
        ),
      );
      final engine = _createEngine(this);
      _engine = engine;
      _subscriptions.addAll([
        engine.positionStream.listen(_positionChanged),
        engine.bufferedPositionStream.listen(_bufferedChanged),
        engine.durationStream.listen(_durationChanged),
        engine.playerStateStream.listen(_playbackChanged),
        engine.errorStream.listen((error) => unawaited(_sourceFailed(error))),
      ]);
      unawaited(_loadSubtitles(detail));
      await _loadSource(start, useCache: true);
    } catch (_) {
      _show(_latest.copyWith(loading: false, failed: true));
    }
  }

  Future<ProgressResponse> _readProgress() async {
    // Returning to an episode can race the previous route's final write.
    await _reporter.flush(id);
    return _api.getProgress(id);
  }

  Future<void> _loadSubtitles(EpisodeDetail detail) async {
    var lines = const <SubtitleLine>[];
    if (detail.hasTimings) {
      try {
        final timings = await _readArtifact(_api.getTimingsUrl(id));
        final script = !timingsHaveText(timings) && detail.hasScript
            ? await _readArtifact(_api.getScriptUrl(id))
            : null;
        lines = parseSubtitles(script, timings);
      } catch (_) {
        // Missing or unreadable subtitles must not interrupt playback.
      }
    }
    _show(_latest.copyWith(subtitles: lines));
  }

  Future<String> _readArtifact(Future<SignedDownload> download) async {
    final url = (await download).url;
    if (url.scheme == 'asset') {
      return rootBundle.loadString(url.path.substring(1));
    }
    if (url.scheme != 'https') {
      throw const FormatException('Unsupported artifact URI');
    }
    final response = await _http.get(url).timeout(const Duration(seconds: 15));
    if (response.statusCode != 200) {
      throw http.ClientException('Could not read subtitle artifact');
    }
    return utf8.decode(response.bodyBytes);
  }

  Future<void> _loadSource(Duration start, {bool useCache = false}) async {
    if (_disposed || _resolvingSource) return;
    final engine = _engine!;
    final episode = _latest.episode!;
    _resolvingSource = true;
    _expiryTimer?.cancel();
    _stopWaiting();
    _show(
      _latest.copyWith(
        loading: true,
        failed: false,
        buffering: false,
        stage: LoadStage.connecting,
        position: start,
      ),
    );
    try {
      await engine.pause();
      // Only the first load may use a prefetched URL; refreshes ask afresh.
      var cacheable = useCache;
      Future<AudioDownload> requestUrl() async {
        if (cacheable) {
          cacheable = false;
          final cached = await _urlCache
              .lookup(id)
              .timeout(_timings.timeout, onTimeout: () => null);
          if (cached != null) {
            _log('audio url from prefetch');
            return cached;
          }
        }
        return _timed('audio url', _api.getAudioUrl(id));
      }

      Future<Duration?> prepare(AudioDownload source) {
        _show(_latest.copyWith(stage: LoadStage.preparing));
        return _timed('setUrl', engine.load(episode, source.url, start: start));
      }

      var source = await requestUrl();
      if (_disposed) return;
      Duration? duration;
      try {
        duration = await prepare(source);
      } catch (error) {
        if (_disposed || !_canRefresh(source, error)) rethrow;
        _show(_latest.copyWith(stage: LoadStage.connecting));
        source = await requestUrl();
        if (_disposed) return;
        duration = await prepare(source);
      }
      if (_disposed) return;
      _source = source;
      await engine.setSpeed(_latest.speed);
      if (_disposed) return;
      _show(
        _latest.copyWith(
          duration: duration,
          position: _bound(start, duration ?? _latest.duration),
          loading: false,
          buffering: false,
          playing: false,
        ),
      );
    } catch (_) {
      _stopWaiting();
      _show(
        _latest.copyWith(
          loading: false,
          buffering: false,
          playing: false,
          failed: true,
        ),
      );
    } finally {
      _resolvingSource = false;
    }
    if (!_disposed && !_latest.failed && _wantedPlaying) {
      _awaitSound();
      await engine.play();
    }
    _scheduleRefresh();
  }

  Future<void> _sourceFailed(Object error) async {
    if (_disposed || _resolvingSource || _latest.failed) return;
    final source = _source;
    if (source != null && _canRefresh(source, error)) {
      // A native range request may fail with an AVFoundation error without
      // exposing its HTTP status. Retry one time until playback advances.
      final previous = _recoveringAt;
      if (previous == null ||
          (_latest.position - previous).abs() > _endMargin) {
        _recoveringAt = _latest.position;
        await _loadSource(_latest.position);
        return;
      }
    }
    _expiryTimer?.cancel();
    _stopWaiting();
    _show(_latest.copyWith(buffering: false, playing: false, failed: true));
    await _engine?.pause();
  }

  /// Fails a step that stays silent for [PlayerTimings.timeout].
  Future<T> _timed<T>(String label, Future<T> step) {
    final watch = Stopwatch()..start();
    return step.timeout(_timings.timeout).whenComplete(() {
      _log('$label ${watch.elapsedMilliseconds} ms');
    });
  }

  // Debug builds only; never log URLs or tokens.
  void _log(String message) {
    if (kDebugMode) debugPrint('[player] $message');
  }

  void _stopWaiting() {
    _awaiting = false;
    _stalled = false;
    _engineBuffering = false;
    _sincePlay.stop();
  }

  void _awaitSound() {
    _awaiting = true;
    _stalled = false;
    _soundBase = _latest.position;
    _idle
      ..reset()
      ..start();
    _sincePlay
      ..reset()
      ..start();
    _watchPosition = null;
    // Runs only while playback is wanted, so a paused player holds no timer.
    _watchTimer ??= Timer.periodic(_timings.watch, (_) => _watch());
    _syncBuffering();
  }

  void _syncBuffering() {
    if (_disposed || _latest.loading || _latest.failed) return;
    final buffering = _engineBuffering || _awaiting || _stalled;
    if (buffering == _latest.buffering &&
        (!buffering || _buffered == _latest.buffered)) {
      return;
    }
    _show(_latest.copyWith(buffering: buffering, buffered: _buffered));
  }

  void _bufferedChanged(Duration buffered) {
    _buffered = buffered;
    if (_latest.buffering) _syncBuffering();
  }

  /// Notices playback that stopped advancing: shows "buffering" after
  /// [PlayerTimings.stall] and fails after [PlayerTimings.timeout].
  void _watch() {
    final engine = _engine;
    if (_disposed ||
        engine == null ||
        !_wantedPlaying ||
        _completed ||
        _latest.failed) {
      _watchTimer?.cancel();
      _watchTimer = null;
      _idle
        ..reset()
        ..stop();
      return;
    }
    if (_resolvingSource || _seeking || _latest.loading) return;
    final position = engine.position;
    if (position != _watchPosition || _buffered != _watchBuffered) {
      _watchPosition = position;
      _watchBuffered = _buffered;
      _idle
        ..reset()
        ..start();
      if (_stalled) {
        _stalled = false;
        _syncBuffering();
      }
      return;
    }
    if (!_idle.isRunning) _idle.start();
    if (_idle.elapsed >= _timings.timeout) {
      _log('no progress for ${_idle.elapsedMilliseconds} ms, giving up');
      unawaited(_sourceFailed(TimeoutException('Playback made no progress')));
    } else if (!_stalled && _idle.elapsed >= _timings.stall) {
      _stalled = true;
      _log('stalled at ${position.inSeconds}s');
      _syncBuffering();
    }
  }

  bool _canRefresh(AudioDownload source, Object error) {
    if (source.url.scheme != 'https') return false;
    if (_isNearExpiry(source)) return true;
    return error is audio.PlayerException ||
        error is ApiException && error.status == 403;
  }

  bool _isNearExpiry(AudioDownload? source) =>
      source != null &&
      source.url.scheme == 'https' &&
      !source.expiresAt.isAfter(_now().add(_refreshMargin));

  void _scheduleRefresh() {
    _expiryTimer?.cancel();
    final source = _source;
    if (_disposed ||
        _resolvingSource ||
        _latest.failed ||
        !_wantedPlaying ||
        source?.url.scheme != 'https') {
      return;
    }
    final delay = source!.expiresAt.difference(_now()) - _refreshMargin;
    if (delay <= Duration.zero) return;
    _expiryTimer = Timer(delay, _refreshIfNeeded);
  }

  void _refreshIfNeeded() {
    if (_wantedPlaying && !_latest.failed && _isNearExpiry(_source)) {
      unawaited(_loadSource(_currentPosition));
    }
  }

  Duration get _currentPosition => _latest.loading || _latest.failed
      ? _latest.position
      : _bound(_engine?.position ?? _latest.position, _latest.duration);

  void _positionChanged(Duration position) {
    if (_disposed || _resolvingSource || _latest.loading || _latest.failed) {
      return;
    }
    position = _bound(position, _latest.duration);
    _show(_latest.copyWith(position: position));
    if (_awaiting && position > _soundBase) {
      _log('first sound ${_sincePlay.elapsedMilliseconds} ms after play');
      _awaiting = false;
      _stalled = false;
      _sincePlay.stop();
      _syncBuffering();
    }
    if (!_latest.playing || _seeking || _completed) return;
    _refreshIfNeeded();
    final last = _lastReport;
    if (last != null && _now().difference(last) >= ProgressReporter.interval) {
      unawaited(_flush(position: position));
    }
  }

  void _durationChanged(Duration? duration) {
    if (duration != null && duration > Duration.zero && !_resolvingSource) {
      _show(_latest.copyWith(duration: duration));
    }
  }

  void _playbackChanged(audio.PlayerState playback) {
    if (_disposed || _resolvingSource || _latest.loading || _latest.failed) {
      return;
    }
    final processing = playback.processingState;
    final completed = processing == audio.ProcessingState.completed;
    final wasPlaying = _latest.playing;
    final playing = playback.playing && !completed;
    _engineBuffering =
        processing == audio.ProcessingState.loading ||
        processing == audio.ProcessingState.buffering;
    if (!playing) {
      _awaiting = false;
      _stalled = false;
    }
    _show(
      _latest.copyWith(
        playing: playing,
        buffering: _engineBuffering || _awaiting || _stalled,
        buffered: _buffered,
      ),
    );
    if (completed && !_completed && !_seeking) {
      _completed = true;
      _wantedPlaying = false;
      final position = _currentPosition;
      final duration = _latest.duration;
      _finished =
          (wasPlaying || playback.playing) &&
          duration != null &&
          duration - position <= _endMargin;
      _show(_latest.copyWith(position: position));
      unawaited(_flush(position: position));
      unawaited(_engine!.pause());
    } else if (playing && !wasPlaying) {
      _wantedPlaying = true;
      _lastReport = _now();
      if (!_awaiting) _awaitSound(); // started from outside, e.g. lock screen
    } else if (wasPlaying && !playing) {
      _wantedPlaying = false;
      unawaited(_flush(position: _currentPosition));
    }
    if (playing != wasPlaying || completed) _scheduleRefresh();
  }

  Future<void> _flush({required Duration position}) {
    final sample = (position, _finished);
    if (_engine != null &&
        (_finished || position != _initialPosition || _lastSample != null) &&
        _lastSample != sample) {
      _lastSample = sample;
      _lastReport = _now();
      _reporter.record(
        id,
        position: position,
        duration: _latest.duration,
        finished: _finished,
      );
    }
    return _reporter.flush(id);
  }

  void _lifecycleChanged(AppLifecycleState lifecycle) {
    switch (lifecycle) {
      case AppLifecycleState.inactive:
      case AppLifecycleState.paused:
        unawaited(_flush(position: _currentPosition));
      case AppLifecycleState.resumed:
        _refreshIfNeeded();
      case AppLifecycleState.hidden:
      case AppLifecycleState.detached:
        break;
    }
  }

  Future<void> retry() async {
    if (_disposed || !_latest.failed) return;
    if (_engine != null) {
      _recoveringAt = null;
      await _loadSource(_latest.position);
    } else {
      _show(_latest.copyWith(loading: true, failed: false));
      await _open();
    }
  }

  @override
  Future<void> play() async {
    if (_disposed || _latest.loading || _latest.failed || _latest.playing) {
      return;
    }
    _wantedPlaying = true;
    final start = _completed ? Duration.zero : _latest.position;
    if (_completed) {
      _completed = false;
      _finished = false;
      await _seek(start, report: false);
      if (_disposed || _latest.failed) return;
    }
    if (_isNearExpiry(_source)) {
      await _loadSource(start);
    } else {
      // Show "buffering" right away; it clears once the position advances.
      _awaitSound();
      await _engine!.play();
    }
  }

  @override
  Future<void> pause() async {
    if (_disposed || _engine == null) return;
    _wantedPlaying = false;
    _expiryTimer?.cancel();
    _awaiting = false;
    _stalled = false;
    _syncBuffering();
    await _engine!.pause();
    if (!_disposed) await _flush(position: _currentPosition);
  }

  @override
  Future<void> seek(Duration position) => _seek(position, report: true);

  Future<void> _seek(Duration position, {required bool report}) async {
    if (_disposed || _latest.loading || _latest.failed || _seeking) return;
    final target = _bound(position, _latest.duration);
    _seeking = true;
    _completed = false;
    _finished = false;
    _soundBase = target;
    try {
      if (_isNearExpiry(_source)) {
        await _loadSource(target);
      } else {
        await _engine!.seek(target);
      }
      if (_disposed || _latest.failed) return;
      _show(_latest.copyWith(position: target));
      if (report) unawaited(_flush(position: target));
    } catch (error) {
      await _sourceFailed(error);
    } finally {
      _seeking = false;
    }
  }

  Future<void> skip(Duration offset) => seek(_currentPosition + offset);

  @override
  Future<void> setSpeed(double speed) async {
    if (_disposed || _latest.loading || _latest.failed || !_validSpeed(speed)) {
      return;
    }
    try {
      await _engine!.setSpeed(speed);
      if (_disposed) return;
      _show(_latest.copyWith(speed: speed));
      await (await _preferences).setDouble(_speedKey, speed);
    } catch (_) {
      // A settings storage failure should not interrupt audio.
    }
  }

  static bool _validSpeed(double speed) =>
      speed.isFinite &&
      speed >= playbackSpeeds.first &&
      speed <= playbackSpeeds.last;
}

double _seconds(Duration value) =>
    value.inMicroseconds / Duration.microsecondsPerSecond;

Duration? _duration(double? seconds) =>
    seconds != null && seconds.isFinite && seconds > 0
    ? Duration(microseconds: (seconds * Duration.microsecondsPerSecond).round())
    : null;

Duration _bound(Duration value, Duration? duration) {
  if (value < Duration.zero) return Duration.zero;
  if (duration != null && value > duration) return duration;
  return value;
}
