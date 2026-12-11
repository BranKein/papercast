import 'dart:async';

import 'package:audio_service/audio_service.dart';
import 'package:just_audio/just_audio.dart';

import '../../../core/api/models.dart';

const playbackSkip = Duration(seconds: 15);
const playbackSpeeds = [0.8, 1.0, 1.25, 1.5, 1.75, 2.0];

abstract interface class AudioCommands {
  Future<void> play();
  Future<void> pause();
  Future<void> seek(Duration position);
  Future<void> setSpeed(double speed);
}

abstract interface class AudioEngine implements AudioCommands {
  Duration get position;
  Stream<Duration> get positionStream;
  Stream<Duration> get bufferedPositionStream;
  Stream<Duration?> get durationStream;
  Stream<PlayerState> get playerStateStream;
  Stream<Object> get errorStream;

  Future<Duration?> load(Episode episode, Uri url, {required Duration start});
  Future<void> dispose();
}

final class JustAudioEngine implements AudioEngine {
  JustAudioEngine(this._commands) {
    _events = _player.playerEventStream.listen((_) => _publishState());
    _durations = _player.durationStream.listen((duration) {
      final handler = _handler;
      final item = handler?.mediaItem.value;
      if (handler?.active == this && item != null) {
        handler!.mediaItem.add(item.copyWith(duration: duration));
      }
    });
    _speeds = _player.speedStream.listen((_) => _publishState());
  }

  static Future<_PlaybackHandler>? _service;
  static Future<_PlaybackHandler> _init() => _service ??= AudioService.init(
    builder: _PlaybackHandler.new,
    config: const AudioServiceConfig(
      fastForwardInterval: playbackSkip,
      rewindInterval: playbackSkip,
    ),
  );

  // just_audio uses AVAudioSession's playback category on activation and
  // handles interruptions and disconnected headphones by default.
  final _player = AudioPlayer();
  final AudioCommands _commands;
  final _playErrors = StreamController<Object>.broadcast();
  late final StreamSubscription<PlayerEvent> _events;
  late final StreamSubscription<Duration?> _durations;
  late final StreamSubscription<double> _speeds;
  _PlaybackHandler? _handler;
  bool _disposed = false;

  @override
  Duration get position => _player.position;

  @override
  late final positionStream = _player.createPositionStream();

  @override
  Stream<Duration> get bufferedPositionStream => _player.bufferedPositionStream;

  @override
  Stream<Duration?> get durationStream => _player.durationStream;

  @override
  Stream<PlayerState> get playerStateStream => _player.playerStateStream;

  @override
  Stream<Object> get errorStream => Stream.multi((events) {
    final media = _player.errorStream.listen(events.add);
    final play = _playErrors.stream.listen(events.add);
    events.onCancel = () async {
      await media.cancel();
      await play.cancel();
    };
  });

  @override
  Future<Duration?> load(
    Episode episode,
    Uri url, {
    required Duration start,
  }) async {
    final handler = await _init();
    if (_disposed) return null;
    final previous = handler.active;
    _handler = handler;
    handler.active = this;
    if (previous != this) {
      // A different route may still be animating out.
      await previous?._player.stop();
      if (_disposed || handler.active != this) return null;
      handler.mediaItem.add(
        MediaItem(
          id: episode.id,
          title: episode.title,
          artist: [
            ...episode.authors,
            ?episode.venue,
          ].where((credit) => credit.isNotEmpty).join(', '),
        ),
      );
    }
    return switch (url.scheme) {
      'asset' => _player.setAsset(
        url.path.substring(1),
        initialPosition: start,
      ),
      'https' => _player.setUrl(url.toString(), initialPosition: start),
      _ => throw ArgumentError('Unsupported audio source scheme'),
    };
  }

  @override
  Future<void> play() async {
    // just_audio's play future completes at pause/stop/end, not on start.
    unawaited(
      _player.play().catchError((Object error, StackTrace _) {
        if (!_disposed) _playErrors.add(error);
      }),
    );
  }

  @override
  Future<void> pause() => _player.pause();

  @override
  Future<void> seek(Duration position) => _player.seek(position);

  @override
  Future<void> setSpeed(double speed) => _player.setSpeed(speed);

  void _publishState() {
    final handler = _handler;
    if (handler == null || handler.active != this) return;
    final processing = _player.processingState;
    final playing = _player.playing && processing != ProcessingState.completed;
    handler.playbackState.add(
      PlaybackState(
        controls: [
          MediaControl.rewind,
          playing ? MediaControl.pause : MediaControl.play,
          MediaControl.fastForward,
        ],
        systemActions: const {MediaAction.seek, MediaAction.setSpeed},
        processingState: switch (processing) {
          ProcessingState.idle => AudioProcessingState.idle,
          ProcessingState.loading => AudioProcessingState.loading,
          ProcessingState.buffering => AudioProcessingState.buffering,
          ProcessingState.ready => AudioProcessingState.ready,
          ProcessingState.completed => AudioProcessingState.completed,
        },
        playing: playing,
        updatePosition: position,
        bufferedPosition: _player.bufferedPosition,
        speed: _player.speed,
      ),
    );
  }

  @override
  Future<void> dispose() async {
    _disposed = true;
    final handler = _handler;
    if (handler != null && handler.active == this) {
      handler.active = null;
      handler.playbackState.add(PlaybackState());
      handler.mediaItem.add(null);
    }
    await _player.dispose();
    await _events.cancel();
    await _durations.cancel();
    await _speeds.cancel();
    await _playErrors.close();
  }
}

final class _PlaybackHandler extends BaseAudioHandler with SeekHandler {
  JustAudioEngine? active;

  @override
  Future<void> play() async => active?._commands.play();

  @override
  Future<void> pause() async => active?._commands.pause();

  @override
  Future<void> stop() => pause();

  @override
  Future<void> seek(Duration position) async =>
      active?._commands.seek(position);

  @override
  Future<void> setSpeed(double speed) async =>
      active?._commands.setSpeed(speed);
}
