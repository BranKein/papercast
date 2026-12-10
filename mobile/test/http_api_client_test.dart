import 'dart:async';
import 'dart:convert';

import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:http/testing.dart';
import 'package:papercast/core/api/api_client.dart';
import 'package:papercast/core/api/http_api_client.dart';
import 'package:papercast/core/api/models.dart';
import 'package:papercast/core/auth/token_store.dart';

const _old = UserTokens(
  access: 'example-user-access-token',
  refresh: 'example-refresh-token',
);
const _renewed = UserTokens(
  access: 'next-user-access-token',
  refresh: 'next-refresh-token',
);
const _profile = {
  'user_id': 'user-123',
  'email': 'listener@example.invalid',
  'name': 'Listener',
  'created_at': '2026-12-10T00:00:00Z',
  'status': 'active',
};
const _episode = <String, Object?>{
  'id': 'episode-123',
  'title': '그래프에 관한 논문',
  'authors': <String>[],
  'year': null,
  'venue': null,
  'duration_s': 900.5,
  'imported': true,
  'created_at': '2026-12-10T01:00:00Z',
  'listening': null,
};
const _summary = {
  'position_s': 120.5,
  'duration_s': 900.5,
  'state': 'in_progress',
  'updated_at': '2026-12-10T01:02:00Z',
};
const _olderWrite = {
  'position_s': 100,
  'duration_s': 900.5,
  'state': 'in_progress',
  'updated_at': '2026-12-10T10:01:00+09:00',
  'device_id': 'device-iphone',
};
const _signed = {
  'url': 'https://files.example.invalid/artifact?signature=example',
  'expires_at': '2026-12-10T01:15:00Z',
};
const _gateway401 = {'message': 'Unauthorized'};

http.Response _json(Object body, [int status = 200]) => http.Response.bytes(
  utf8.encode(jsonEncode(body)),
  status,
  headers: {'content-type': 'application/json'},
);

HttpApiClient _api(
  MemoryTokenStore store,
  Future<http.Response> Function(http.Request) handler,
) {
  final client = MockClient(handler);
  addTearDown(client.close);
  return HttpApiClient(
    baseUrl: 'https://api.example.invalid/v0/',
    client: client,
    tokenStore: store,
  );
}

void main() {
  test(
    'sign-in stores the wire token pair and logout sends only Bearer auth',
    () async {
      final store = MemoryTokenStore();
      final api = _api(store, (request) async {
        expect(request.method, 'POST');
        switch (request.url.path) {
          case '/v0/auth/google':
            expect(request.headers['authorization'], isNull);
            expect(jsonDecode(request.body), {
              'id_token': 'example-google-id-token',
            });
            return _json(_old.toJson());
          case '/v0/auth/logout':
            expect(request.headers['authorization'], 'Bearer ${_old.access}');
            expect(request.body, isEmpty);
            return http.Response('', 204);
          default:
            fail('Unexpected path: ${request.url.path}');
        }
      });

      expect(
        (await api.signInWithGoogle('example-google-id-token')).toJson(),
        _old.toJson(),
      );
      expect((await store.read())?.toJson(), _old.toJson());
      await api.logout(_old.refresh);
      expect(await store.read(), isNull);
    },
  );

  test('parses the profile, episode page and detail wire schemas', () async {
    final api = _api(MemoryTokenStore(_old), (request) async {
      expect(request.headers['authorization'], 'Bearer ${_old.access}');
      switch (request.url.pathSegments) {
        case ['v0', 'me']:
          return _json(_profile);
        case ['v0', 'episodes']:
          expect(request.url.queryParameters, {
            'cursor': 'next+=?/',
            'limit': '4',
          });
          return _json({
            'items': [_episode],
            'next_cursor': null,
          });
        case ['v0', 'episodes', '논문 #?']:
          return _json({
            ..._episode,
            'listening': _summary,
            'has_script': false,
            'has_timings': false,
          });
        default:
          fail('Unexpected path: ${request.url.path}');
      }
    });

    final profile = await api.getProfile();
    expect(profile.userId, 'user-123');
    expect(profile.name, 'Listener');
    expect(profile.status, UserStatus.active);
    expect(profile.createdAt, DateTime.utc(2026, 12, 10));

    final page = await api.listEpisodes(cursor: 'next+=?/', limit: 4);
    expect(page.nextCursor, isNull);
    final episode = page.items.single;
    expect(episode.title, '그래프에 관한 논문');
    expect(episode.authors, isEmpty);
    expect(episode.year, isNull);
    expect(episode.venue, isNull);
    expect(episode.durationS, 900.5);
    expect(episode.imported, isTrue);
    expect(episode.listening, isNull);

    final detail = await api.getEpisode('논문 #?');
    expect(detail.episode.listening?.positionS, 120.5);
    expect(
      detail.episode.listening?.updatedAt,
      DateTime.utc(2026, 12, 10, 1, 2),
    );
    expect(detail.episode.listening?.state, ListeningState.inProgress);
    expect(detail.hasScript, isFalse);
    expect(detail.hasTimings, isFalse);
  });

  test(
    'requests each signed URL and parses audio verification metadata',
    () async {
      var audioRequests = 0;
      final api = _api(MemoryTokenStore(_old), (request) async {
        switch (request.url.pathSegments.last) {
          case 'audio':
            expect(request.url.queryParameters, {
              'mode': audioRequests++ == 0 ? 'stream' : 'download',
            });
            return _json({..._signed, 'sha256': '0' * 64, 'size': 24000000});
          case 'script':
          case 'timings':
            return _json(_signed);
          default:
            fail('Unexpected path: ${request.url.path}');
        }
      });

      final stream = await api.getAudioUrl('episode-123');
      final download = await api.getAudioUrl(
        'episode-123',
        mode: AudioMode.download,
      );
      expect(stream.url.queryParameters, {'signature': 'example'});
      expect(download.sha256, '0' * 64);
      expect(download.size, 24000000);
      expect(download.expiresAt, DateTime.utc(2026, 12, 10, 1, 15));

      for (final signed in [
        await api.getScriptUrl('episode-123'),
        await api.getTimingsUrl('episode-123'),
      ]) {
        expect(signed.url.toString(), _signed['url']);
        expect(signed.expiresAt, download.expiresAt);
      }
    },
  );

  test(
    'reads null and stored progress and parses a rejected older write',
    () async {
      var reads = 0;
      const stored = {..._summary, 'device_id': 'device-mac'};
      final api = _api(MemoryTokenStore(_old), (request) async {
        expect(request.url.path, '/v0/episodes/episode-123/progress');
        if (request.method == 'GET') {
          return _json({'progress': reads++ == 0 ? null : stored});
        }
        expect(request.method, 'PUT');
        expect(jsonDecode(request.body), {
          ..._olderWrite,
          'updated_at': '2026-12-10T01:01:00.000Z',
        });
        return _json({'applied': false, 'progress': stored});
      });

      expect((await api.getProgress('episode-123')).progress, isNull);
      expect(
        (await api.getProgress('episode-123')).progress?.deviceId,
        'device-mac',
      );
      final result = await api.putProgress(
        'episode-123',
        ListeningProgress.fromJson(_olderWrite),
      );
      expect(result.applied, isFalse);
      expect(result.progress.positionS, 120.5);
      expect(result.progress.deviceId, 'device-mac');
    },
  );

  test('preserves an envelope error code and accepts a gateway 429', () async {
    final api = _api(MemoryTokenStore(_old), (request) async {
      if (request.url.path.endsWith('/me')) {
        return _json({'message': 'Too Many Requests'}, 429);
      }
      return _json({
        'v': 1,
        'ok': false,
        'error': {'code': 'not_found', 'message': 'Resource does not exist.'},
      }, 404);
    });

    await expectLater(
      api.getEpisode('missing'),
      throwsA(
        isA<ApiException>()
            .having((error) => error.status, 'status', 404)
            .having((error) => error.code, 'code', 'not_found')
            .having(
              (error) => error.message,
              'message',
              'Resource does not exist.',
            ),
      ),
    );
    await expectLater(
      api.getProfile(),
      throwsA(
        isA<ApiException>()
            .having((error) => error.status, 'status', 429)
            .having((error) => error.code, 'code', 'rate_limited')
            .having((error) => error.message, 'message', 'Too Many Requests'),
      ),
    );
  });

  test(
    'gateway 401 refreshes, stores rotated tokens and retries only once',
    () async {
      final store = MemoryTokenStore(_old);
      final accessHeaders = <String?>[];
      var refreshes = 0;
      final api = _api(store, (request) async {
        if (request.url.path.endsWith('/refresh')) {
          refreshes++;
          expect(request.headers['authorization'], isNull);
          expect(jsonDecode(request.body), {'refresh': _old.refresh});
          return _json(_renewed.toJson());
        }
        accessHeaders.add(request.headers['authorization']);
        return _json(_gateway401, 401);
      });

      await expectLater(
        api.getProfile(),
        throwsA(
          isA<ApiException>()
              .having((error) => error.status, 'status', 401)
              .having((error) => error.message, 'message', 'Unauthorized'),
        ),
      );
      expect(accessHeaders, [
        'Bearer ${_old.access}',
        'Bearer ${_renewed.access}',
      ]);
      expect(refreshes, 1);
      expect((await store.read())?.refresh, _renewed.refresh);
    },
  );

  test('a refreshed write is retried with exactly the same body', () async {
    String? firstBody;
    final api = _api(MemoryTokenStore(_old), (request) async {
      if (request.url.path.endsWith('/refresh')) {
        return _json(_renewed.toJson());
      }
      expect(request.method, 'PUT');
      if (request.headers['authorization'] == 'Bearer ${_old.access}') {
        firstBody = request.body;
        return _json(_gateway401, 401);
      }
      expect(request.body, firstBody);
      return _json({'applied': true, 'progress': jsonDecode(request.body)});
    });

    final result = await api.putProgress(
      'episode-123',
      ListeningProgress.fromJson(_olderWrite),
    );
    expect(result.applied, isTrue);
    expect(result.progress.positionS, 100);
  });

  test('concurrent and late 401 responses share one rotation', () async {
    final store = MemoryTokenStore(_old);
    final allOldRequests = Completer<void>();
    final refreshStarted = Completer<void>();
    final releaseRefresh = Completer<void>();
    final releaseLate401 = Completer<void>();
    var oldRequests = 0;
    var refreshes = 0;
    final api = _api(store, (request) async {
      if (request.url.path.endsWith('/refresh')) {
        refreshes++;
        if (!refreshStarted.isCompleted) refreshStarted.complete();
        await releaseRefresh.future;
        return _json(_renewed.toJson());
      }
      if (request.headers['authorization'] == 'Bearer ${_old.access}') {
        final call = ++oldRequests;
        if (call == 3) allOldRequests.complete();
        await (call == 3 ? releaseLate401.future : allOldRequests.future);
        return _json(_gateway401, 401);
      }
      expect(request.headers['authorization'], 'Bearer ${_renewed.access}');
      return _json(_profile);
    });

    final first = api.getProfile();
    final second = api.getProfile();
    final late = api.getProfile();
    await refreshStarted.future;
    final explicit = api.refresh(_old.refresh);
    releaseRefresh.complete();
    expect((await first).userId, 'user-123');
    expect((await second).userId, 'user-123');
    expect((await explicit).refresh, _renewed.refresh);
    releaseLate401.complete();
    expect((await late).userId, 'user-123');
    expect(refreshes, 1);
  });

  test('a rejected refresh cannot clear a newer sign-in', () async {
    final store = MemoryTokenStore(_old);
    final refreshing = Completer<void>();
    final rejectRefresh = Completer<void>();
    final api = _api(store, (request) async {
      if (request.url.path.endsWith('/refresh')) {
        refreshing.complete();
        await rejectRefresh.future;
        return _json(_gateway401, 401);
      }
      expect(request.url.path, '/v0/auth/google');
      return _json(_renewed.toJson());
    });

    final refreshFailure = expectLater(
      api.refresh(_old.refresh),
      throwsA(isA<SessionExpired>()),
    );
    await refreshing.future;
    await api.signInWithGoogle('example-google-id-token');
    rejectRefresh.complete();
    await refreshFailure;
    expect((await store.read())?.refresh, _renewed.refresh);
  });

  for (final status in [401, 403]) {
    test(
      'refresh $status clears the session and throws SessionExpired',
      () async {
        final store = MemoryTokenStore(_old);
        final paths = <String>[];
        final api = _api(store, (request) async {
          paths.add(request.url.path);
          if (request.url.path.endsWith('/refresh')) {
            return http.Response('', status);
          }
          return _json(_gateway401, 401);
        });

        await expectLater(
          api.getProfile(),
          throwsA(
            isA<SessionExpired>().having(
              (error) => error.status,
              'status',
              status,
            ),
          ),
        );
        expect(await store.read(), isNull);
        expect(paths, ['/v0/me', '/v0/auth/refresh']);
      },
    );
  }

  test('temporary refresh errors preserve the stored session', () async {
    final store = MemoryTokenStore(_old);
    final api = _api(
      store,
      (request) async => request.url.path.endsWith('/refresh')
          ? _json({'message': 'Too Many Requests'}, 429)
          : _json(_gateway401, 401),
    );

    await expectLater(
      api.getProfile(),
      throwsA(
        isA<ApiException>().having((error) => error.status, 'status', 429),
      ),
    );
    expect((await store.read())?.refresh, _old.refresh);
  });
}
