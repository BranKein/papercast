import 'dart:math';

import '../auth/token_store.dart';
import 'api_client.dart';
import 'models.dart';

final class FakeApi implements PapercastApi {
  FakeApi({TokenStore? tokenStore, DateTime Function()? now})
    : _tokenStore = tokenStore ?? MemoryTokenStore(),
      _now = now ?? DateTime.now;

  final TokenStore _tokenStore;
  final DateTime Function() _now;
  final _progress = <String, ListeningProgress>{};
  final _rotated = <String>{};
  int _issued = 0;

  /// Simulates a gateway 401 until the client refreshes the mock session.
  bool accessExpired = false;

  static final _profile = UserProfile(
    userId: 'mock-listener',
    email: 'listener@example.invalid',
    name: null,
    createdAt: DateTime.utc(2026, 12, 10),
    status: UserStatus.active,
  );
  static const _notFound = ApiException(
    status: 404,
    code: 'not_found',
    message: 'Resource does not exist.',
  );
  static const _unauthorized = ApiException(
    status: 401,
    code: 'unauthorized',
    message: 'Unauthorized',
  );
  static final _episodes = [
    _sample(
      id: 'mock-01',
      title: '동적 그래프에서 연결 요소를 추적하는 방법',
      authors: ['김서연', '박지호'],
      year: 2025,
      venue: '정보과학회논문지',
      day: 10,
    ),
    _sample(
      id: 'mock-02',
      title: '소규모 한국어 말뭉치의 문장 임베딩 평가',
      authors: ['이하은', '최민재'],
      year: 2024,
      venue: '한국어 정보처리 학술대회',
      day: 9,
    ),
    _sample(
      id: 'mock-03',
      title: '도시 열섬 관측을 위한 저가형 센서 네트워크',
      authors: ['정유진', '윤도현'],
      year: 2023,
      venue: '대한원격탐사학회지',
      day: 8,
    ),
    _sample(
      id: 'mock-04',
      title: '모바일 환경에서의 온디바이스 음성 분류',
      authors: ['한수빈', '오현우'],
      year: 2025,
      venue: '한국음향학회지',
      day: 7,
      imported: true,
    ),
  ];

  @override
  Future<UserTokens> signInWithGoogle(String idToken) {
    if (idToken.isEmpty) throw _unauthorized;
    _rotated.clear();
    return _issueTokens();
  }

  @override
  Future<UserTokens> refresh(String refreshToken) async {
    final tokens = await _tokenStore.read();
    if (_rotated.contains(refreshToken)) {
      _rotated.clear();
      await _tokenStore.clear();
      throw const SessionExpired();
    }
    if (tokens == null || tokens.refresh != refreshToken) throw _unauthorized;
    _rotated.add(refreshToken);
    return _issueTokens();
  }

  @override
  Future<void> logout([String? refreshToken]) async {
    final tokens = await _tokenStore.read();
    if (refreshToken != null && tokens?.refresh != refreshToken) {
      throw const SessionExpired();
    }
    _rotated.clear();
    await _tokenStore.clear();
  }

  Future<UserTokens> _issueTokens() async {
    _issued++;
    final tokens = UserTokens(
      access: 'mock-access-$_issued',
      refresh: 'mock-refresh-$_issued',
    );
    await _tokenStore.write(tokens);
    accessExpired = false;
    return tokens;
  }

  Future<void> _requireAccess() async {
    if (await _tokenStore.read() == null || accessExpired) throw _unauthorized;
  }

  @override
  Future<UserProfile> getProfile() async {
    await _requireAccess();
    return _profile;
  }

  @override
  Future<EpisodePage> listEpisodes({String? cursor, int? limit}) async {
    await _requireAccess();
    final start = cursor == null
        ? 0
        : _episodes.indexWhere((episode) => episode.id == cursor) + 1;
    if ((limit != null && limit < 1) || (cursor != null && start == 0)) {
      throw const ApiException(
        status: 400,
        code: 'invalid_request',
        message: 'Invalid pagination parameters.',
      );
    }
    final end = min(start + (limit ?? _episodes.length), _episodes.length);
    return EpisodePage(
      items: _episodes.sublist(start, end).map(_withListening).toList(),
      nextCursor: end < _episodes.length ? _episodes[end - 1].id : null,
    );
  }

  @override
  Future<EpisodeDetail> getEpisode(String id) async {
    await _requireAccess();
    final episode = _findEpisode(id);
    return EpisodeDetail(
      episode: _withListening(episode),
      hasScript: id == 'mock-01',
      hasTimings: id == 'mock-01',
    );
  }

  @override
  Future<AudioDownload> getAudioUrl(
    String id, {
    AudioMode mode = AudioMode.stream,
  }) async {
    await _requireAccess();
    _findEpisode(id);
    return AudioDownload(
      url: Uri.parse('asset:///assets/mock/sample.m4a'),
      expiresAt: _expiry(),
      sha256:
          '687a4e24f6744fc1a9a8a0b65f815831269389ee700bb89f6bf4cc11f6a1a370',
      size: 148622,
    );
  }

  @override
  Future<SignedDownload> getScriptUrl(String id) async {
    if (!(await getEpisode(id)).hasScript) throw _notFound;
    return SignedDownload(
      url: Uri.parse('asset:///assets/mock/script.md'),
      expiresAt: _expiry(),
    );
  }

  @override
  Future<SignedDownload> getTimingsUrl(String id) async {
    if (!(await getEpisode(id)).hasTimings) throw _notFound;
    return SignedDownload(
      url: Uri.parse('asset:///assets/mock/timings.json'),
      expiresAt: _expiry(),
    );
  }

  @override
  Future<ProgressResponse> getProgress(String id) async {
    await _requireAccess();
    _findEpisode(id);
    return ProgressResponse(progress: _progress[id]);
  }

  @override
  Future<ProgressWriteResult> putProgress(
    String id,
    ListeningProgress progress,
  ) async {
    await _requireAccess();
    _findEpisode(id);
    final stored = _progress[id];
    if (stored != null && progress.updatedAt.isBefore(stored.updatedAt)) {
      return ProgressWriteResult(applied: false, progress: stored);
    }
    final duration = progress.durationS;
    final updated = ListeningProgress(
      positionS: duration == null
          ? progress.positionS
          : min(progress.positionS, duration),
      durationS: duration,
      state: progress.state,
      updatedAt: progress.updatedAt.toUtc(),
      deviceId: progress.deviceId,
    );
    _progress[id] = updated;
    return ProgressWriteResult(applied: true, progress: updated);
  }

  DateTime _expiry() => _now().toUtc().add(const Duration(minutes: 15));

  Episode _findEpisode(String id) => _episodes.firstWhere(
    (episode) => episode.id == id,
    orElse: () => throw _notFound,
  );

  Episode _withListening(Episode episode) => Episode(
    id: episode.id,
    title: episode.title,
    authors: episode.authors,
    year: episode.year,
    venue: episode.venue,
    durationS: episode.durationS,
    imported: episode.imported,
    createdAt: episode.createdAt,
    listening: _progress[episode.id]?.summary,
  );

  static Episode _sample({
    required String id,
    required String title,
    required List<String> authors,
    required int year,
    required String venue,
    required int day,
    bool imported = false,
  }) => Episode(
    id: id,
    title: title,
    authors: authors,
    year: year,
    venue: venue,
    durationS: 24,
    imported: imported,
    createdAt: DateTime.utc(2026, 12, day),
    listening: null,
  );
}
