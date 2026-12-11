import 'dart:async';
import 'dart:math';

import 'package:flutter/widgets.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:shared_preferences/shared_preferences.dart';

import '../../../core/api/api_client.dart';
import '../../../core/api/models.dart';
import '../../../shared/providers/api_providers.dart';
import '../../auth/application/session_controller.dart';
import '../../episodes/application/episodes_controller.dart';

final playerPreferencesProvider = Provider<Future<SharedPreferences>>(
  (_) => SharedPreferences.getInstance(),
);

final playerClockProvider = Provider<DateTime Function()>((_) => DateTime.now);

final progressReporterProvider = Provider<ProgressReporter>((ref) {
  final reporter = ProgressReporter(
    ref.watch(apiProvider),
    ref.watch(playerPreferencesProvider),
    ref.watch(playerClockProvider),
    () {
      if (ref.mounted) ref.invalidate(episodesProvider);
    },
  );
  ref.listen(sessionControllerProvider.select((session) => session.status), (
    _,
    next,
  ) {
    reporter.accepting = next == SessionStatus.signedIn;
  });
  reporter.accepting =
      ref.read(sessionControllerProvider).status == SessionStatus.signedIn;
  final lifecycle = AppLifecycleListener(
    onResume: () => unawaited(reporter.flushPending()),
  );
  ref.onDispose(() {
    lifecycle.dispose();
    reporter.accepting = false;
  });
  return reporter;
});

final class ProgressReporter {
  ProgressReporter(this._api, this._preferences, this._now, this._onSaved);

  static const _idKey = 'papercast_listening_device_id';
  static const interval = Duration(seconds: 10);
  final PapercastApi _api;
  final Future<SharedPreferences> _preferences;
  final DateTime Function() _now;
  final void Function() _onSaved;
  final _pending = <String, _ProgressUpdate>{};
  final _writing = <String, Future<void>>{};
  Future<String>? _device;
  bool _accepting = true;

  set accepting(bool value) {
    _accepting = value;
    if (!value) _pending.clear();
  }

  Future<String> _deviceId() async {
    final preferences = await _preferences;
    final stored = preferences.getString(_idKey);
    if (stored != null && stored.isNotEmpty) return stored;
    final random = Random.secure();
    final id = List.generate(
      16,
      (_) => random.nextInt(256).toRadixString(16).padLeft(2, '0'),
    ).join();
    if (!await preferences.setString(_idKey, id)) {
      throw StateError('Could not save the listening device ID');
    }
    return id;
  }

  void record(
    String id, {
    required Duration position,
    required Duration? duration,
    required bool finished,
  }) {
    if (!_accepting) return;
    _pending[id] = _ProgressUpdate(
      position,
      duration,
      finished,
      _now().toUtc(),
    );
  }

  Future<void> flushPending() async {
    await Future.wait(_pending.keys.toList().map(flush));
  }

  Future<void> flush(String id) {
    if (!_pending.containsKey(id)) return Future.value();
    return _writing.putIfAbsent(id, () => _write(id));
  }

  Future<void> _write(String id) async {
    try {
      final String deviceId;
      try {
        deviceId = await (_device ??= _deviceId());
      } catch (_) {
        _device = null;
        return;
      }
      while (true) {
        final update = _pending[id];
        if (update == null) break;
        try {
          await _api.putProgress(id, update.toProgress(deviceId));
        } catch (_) {
          // A failed write stays pending unless a newer sample replaced it.
          if (identical(_pending[id], update)) return;
          continue;
        }
        if (identical(_pending[id], update)) _pending.remove(id);
        // Even a rejected write can mean another device updated the list.
        if (_accepting) _onSaved();
      }
    } finally {
      unawaited(_writing.remove(id));
    }
  }
}

final class _ProgressUpdate {
  const _ProgressUpdate(this.position, this.duration, this.finished, this.at);

  final Duration position;
  final Duration? duration;
  final bool finished;
  final DateTime at;

  ListeningProgress toProgress(String deviceId) => ListeningProgress(
    positionS: position.inMicroseconds / Duration.microsecondsPerSecond,
    durationS: switch (duration) {
      final value? when value > Duration.zero =>
        value.inMicroseconds / Duration.microsecondsPerSecond,
      _ => null,
    },
    state: finished ? ListeningState.finished : ListeningState.inProgress,
    updatedAt: at,
    deviceId: deviceId,
  );
}
