import 'dart:async';
import 'dart:convert';

import 'package:http/http.dart' as http;

import '../auth/token_store.dart';
import 'api_client.dart';
import 'models.dart';

final class HttpApiClient implements PapercastApi {
  HttpApiClient({
    required String baseUrl,
    required this._client,
    required this._tokenStore,
    this.onSessionExpired,
  }) : _baseUrl = Uri.parse(baseUrl);

  final Uri _baseUrl;
  final http.Client _client;
  final TokenStore _tokenStore;
  final void Function()? onSessionExpired;
  int _sessionVersion = 0;
  final _refreshing = <(int, String), Future<UserTokens>>{};

  @override
  Future<UserTokens> signInWithGoogle(String idToken) async {
    final response = await _send(
      'POST',
      ['auth', 'google'],
      body: {'id_token': idToken},
    );
    final tokens = UserTokens.fromJson(_json(response));
    _sessionVersion++;
    await _tokenStore.write(tokens);
    return tokens;
  }

  @override
  Future<UserTokens> refresh(String refreshToken) =>
      _renew(refreshToken, _sessionVersion);

  @override
  Future<void> logout([String? refreshToken]) async {
    final version = _sessionVersion;
    if (refreshToken != null && !await _isCurrent(refreshToken, version)) {
      throw const SessionExpired();
    }
    if (version != _sessionVersion) throw const SessionExpired();
    try {
      await _authenticated('POST', ['auth', 'logout']);
    } finally {
      if (version == _sessionVersion) {
        _sessionVersion++;
        await _tokenStore.clear();
      }
    }
  }

  @override
  Future<UserProfile> getProfile() async =>
      UserProfile.fromJson(await _get(['me']));

  @override
  Future<EpisodePage> listEpisodes({String? cursor, int? limit}) async =>
      EpisodePage.fromJson(
        await _get(
          ['episodes'],
          query: {'cursor': ?cursor, 'limit': ?limit?.toString()},
        ),
      );

  @override
  Future<EpisodeDetail> getEpisode(String id) async =>
      EpisodeDetail.fromJson(await _get(['episodes', id]));

  @override
  Future<AudioDownload> getAudioUrl(
    String id, {
    AudioMode mode = AudioMode.stream,
  }) async => AudioDownload.fromJson(
    await _get(['episodes', id, 'audio'], query: {'mode': mode.name}),
  );

  @override
  Future<SignedDownload> getScriptUrl(String id) async =>
      SignedDownload.fromJson(await _get(['episodes', id, 'script']));

  @override
  Future<SignedDownload> getTimingsUrl(String id) async =>
      SignedDownload.fromJson(await _get(['episodes', id, 'timings']));

  @override
  Future<ProgressResponse> getProgress(String id) async =>
      ProgressResponse.fromJson(await _get(['episodes', id, 'progress']));

  @override
  Future<ProgressWriteResult> putProgress(
    String id,
    ListeningProgress progress,
  ) async {
    final response = await _authenticated('PUT', [
      'episodes',
      id,
      'progress',
    ], body: progress.toJson());
    return ProgressWriteResult.fromJson(_json(response));
  }

  Future<JsonObject> _get(
    List<String> path, {
    Map<String, String>? query,
  }) async => _json(await _authenticated('GET', path, query: query));

  Future<http.Response> _authenticated(
    String method,
    List<String> path, {
    Map<String, String>? query,
    JsonObject? body,
  }) async {
    final version = _sessionVersion;
    final tokens = await _tokenStore.read();
    if (tokens == null || version != _sessionVersion) {
      throw const SessionExpired();
    }
    try {
      return await _send(
        method,
        path,
        query: query,
        body: body,
        access: tokens.access,
      );
    } on ApiException catch (error) {
      if (error.status != 401) rethrow;
      final renewed = await _renew(tokens.refresh, version, allowRotated: true);
      if (version != _sessionVersion) throw const SessionExpired();
      return _send(
        method,
        path,
        query: query,
        body: body,
        access: renewed.access,
      );
    }
  }

  Future<UserTokens> _renew(
    String refreshToken,
    int version, {
    bool allowRotated = false,
  }) async {
    final key = (version, refreshToken);
    final pending = _refreshing[key];
    if (pending != null) return pending;

    final result = _refreshAndStore(refreshToken, version, allowRotated);
    _refreshing[key] = result;
    try {
      return await result;
    } finally {
      unawaited(_refreshing.remove(key));
    }
  }

  Future<UserTokens> _refreshAndStore(
    String refreshToken,
    int version,
    bool allowRotated,
  ) async {
    final current = await _tokenStore.read();
    if (current == null || version != _sessionVersion) {
      throw const SessionExpired();
    }
    if (current.refresh != refreshToken) {
      // A late 401 can arrive after another request has already rotated the tokens.
      if (allowRotated) return current;
      throw const SessionExpired();
    }
    try {
      final response = await _send(
        'POST',
        ['auth', 'refresh'],
        body: {'refresh': refreshToken},
      );
      final tokens = UserTokens.fromJson(_json(response));
      if (!await _isCurrent(refreshToken, version)) {
        throw const SessionExpired();
      }
      await _tokenStore.write(tokens);
      return tokens;
    } on ApiException catch (error) {
      if (error is SessionExpired ||
          (error.status != 401 && error.status != 403)) {
        rethrow;
      }
      if (await _isCurrent(refreshToken, version)) {
        _sessionVersion++;
        await _tokenStore.clear();
        if (version + 1 == _sessionVersion) onSessionExpired?.call();
      }
      throw SessionExpired.fromApiException(error);
    }
  }

  Future<bool> _isCurrent(String refreshToken, int version) async {
    final tokens = await _tokenStore.read();
    return version == _sessionVersion && tokens?.refresh == refreshToken;
  }

  Future<http.Response> _send(
    String method,
    List<String> path, {
    Map<String, String>? query,
    JsonObject? body,
    String? access,
  }) async {
    if (_baseUrl.scheme != 'https' || _baseUrl.host.isEmpty) {
      throw StateError('PAPERCAST_API_BASE_URL must be an HTTPS URL');
    }
    final basePath = _baseUrl.pathSegments.toList();
    if (basePath.lastOrNull == '') basePath.removeLast();
    final url = _baseUrl.replace(
      pathSegments: [...basePath, ...path],
      queryParameters: query ?? const <String, String>{},
    );
    final request = http.Request(method, url)..followRedirects = false;
    request.headers['Accept'] = 'application/json';
    if (access != null) request.headers['Authorization'] = 'Bearer $access';
    if (body != null) {
      request.headers['Content-Type'] = 'application/json; charset=utf-8';
      request.body = jsonEncode(body);
    }

    final response = await _client
        .send(request)
        .then(http.Response.fromStream)
        .timeout(const Duration(seconds: 15));
    if (response.statusCode < 200 || response.statusCode >= 300) {
      throw _error(response);
    }
    return response;
  }

  static JsonObject _json(http.Response response) =>
      jsonDecode(utf8.decode(response.bodyBytes)) as JsonObject;

  static ApiException _error(http.Response response) {
    Object? body;
    try {
      body = jsonDecode(utf8.decode(response.bodyBytes));
    } on FormatException {
      // The gateway can reject a request without a JSON body.
    }
    final status = response.statusCode;
    final (code, message) = switch (body) {
      {'error': {'code': final String code, 'message': final String message}} =>
        (code, message),
      {'message': final String message} => (_fallbackCode(status), message),
      _ => (_fallbackCode(status), 'HTTP $status'),
    };
    return ApiException(status: status, code: code, message: message);
  }

  static String _fallbackCode(int status) => switch (status) {
    401 => 'unauthorized',
    403 => 'forbidden',
    429 => 'rate_limited',
    _ => 'http_error',
  };
}
