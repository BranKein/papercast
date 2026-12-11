import 'dart:async';

import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../../core/api/api_client.dart';
import '../../../core/api/models.dart';
import '../../../shared/providers/api_providers.dart';
import '../../auth/application/session_controller.dart';
import 'progress_reporter.dart';

/// Signed audio URLs fetched ahead for the newest episodes, so opening one
/// skips the slow "get the server address" step. Only the newest few are
/// fetched: every call costs two Lambda invocations.
final class AudioUrlCache {
  AudioUrlCache(this._api, this._now);

  /// A cached URL must stay valid for at least this long to be reused.
  static const minimumRemaining = Duration(minutes: 2);

  final PapercastApi _api;
  final DateTime Function() _now;
  final _entries = <String, Future<AudioDownload?>>{};
  bool _closed = false;

  /// Starts fetching for [ids] that are not cached yet. Never throws.
  void prefetch(Iterable<String> ids) {
    for (final id in ids) {
      if (_closed || _entries.containsKey(id)) continue;
      _entries[id] = _fetch(id);
    }
  }

  Future<AudioDownload?> _fetch(String id) async {
    try {
      return await _api.getAudioUrl(id);
    } catch (_) {
      return null; // The player falls back to asking the server itself.
    }
  }

  /// A cached (or still arriving) URL with enough time left, else null.
  Future<AudioDownload?> lookup(String id) async {
    final entry = _entries[id];
    if (entry == null) return null;
    final download = await entry;
    if (_closed) return null;
    if (download == null ||
        download.expiresAt.difference(_now()) <= minimumRemaining) {
      unawaited(_entries.remove(id));
      return null;
    }
    return download;
  }

  void close() {
    _closed = true;
    _entries.clear();
  }
}

/// Rebuilt (so emptied) whenever the session status changes, which covers
/// sign-out and expiry.
final audioUrlCacheProvider = Provider<AudioUrlCache>((ref) {
  ref.watch(sessionControllerProvider.select((session) => session.status));
  final cache = AudioUrlCache(
    ref.watch(apiProvider),
    ref.watch(playerClockProvider),
  );
  ref.onDispose(cache.close);
  return cache;
});
