import 'dart:async';

import 'package:just_audio/just_audio.dart';
import 'package:papercast/core/api/models.dart';
import 'package:papercast/features/player/data/audio_engine.dart';

final class FakeAudioEngine implements AudioEngine {
  FakeAudioEngine({this.duration = const Duration(seconds: 24)});

  final Duration duration;
  final loads = <(Uri, Duration)>[];
  final seeks = <Duration>[];
  final speeds = <double>[];
  final _positions = StreamController<Duration>.broadcast();
  final _buffered = StreamController<Duration>.broadcast();
  final _durations = StreamController<Duration?>.broadcast();
  final _states = StreamController<PlayerState>.broadcast();
  final _errors = StreamController<Object>.broadcast();
  bool playing = false;
  bool disposed = false;
  Object? loadError;
  Completer<void>? loadGate;

  @override
  Duration position = Duration.zero;

  @override
  Stream<Duration> get positionStream => _positions.stream;

  @override
  Stream<Duration> get bufferedPositionStream => _buffered.stream;

  @override
  Stream<Duration?> get durationStream => _durations.stream;

  @override
  Stream<PlayerState> get playerStateStream => _states.stream;

  @override
  Stream<Object> get errorStream => _errors.stream;

  @override
  Future<Duration> load(
    Episode episode,
    Uri url, {
    required Duration start,
  }) async {
    loads.add((url, start));
    await loadGate?.future;
    final error = loadError;
    if (error != null) throw error;
    tick(start);
    _durations.add(duration);
    _states.add(PlayerState(playing, ProcessingState.ready));
    return duration;
  }

  @override
  Future<void> play() async {
    playing = true;
    _states.add(PlayerState(playing, ProcessingState.ready));
  }

  @override
  Future<void> pause() async {
    if (!playing) return;
    playing = false;
    _states.add(PlayerState(playing, ProcessingState.ready));
  }

  @override
  Future<void> seek(Duration position) async {
    seeks.add(position);
    tick(position);
  }

  @override
  Future<void> setSpeed(double speed) async => speeds.add(speed);

  void tick(Duration value) {
    position = value;
    _positions.add(value);
  }

  void buffer(Duration value) => _buffered.add(value);

  void state(bool playing, ProcessingState processing) =>
      _states.add(PlayerState(playing, processing));

  void complete(Duration value) {
    tick(value);
    _states.add(PlayerState(playing, ProcessingState.completed));
  }

  void fail(Object error) => _errors.add(error);

  @override
  Future<void> dispose() async {
    disposed = true;
    playing = false;
    await Future.wait([
      _positions.close(),
      _buffered.close(),
      _durations.close(),
      _states.close(),
      _errors.close(),
    ]);
  }
}
