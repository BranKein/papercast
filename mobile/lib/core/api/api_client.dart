import 'models.dart';

enum AudioMode { stream, download }

abstract interface class PapercastApi {
  /// Exchanges a Google token and saves the issued session.
  Future<UserTokens> signInWithGoogle(String idToken);

  /// Rotates the saved session and replaces its token pair.
  Future<UserTokens> refresh(String refreshToken);

  /// Revokes the current session using its access token.
  /// An optional refresh token checks that the local session still matches.
  Future<void> logout([String? refreshToken]);

  Future<UserProfile> getProfile();
  Future<EpisodePage> listEpisodes({String? cursor, int? limit});
  Future<EpisodeDetail> getEpisode(String id);
  Future<AudioDownload> getAudioUrl(
    String id, {
    AudioMode mode = AudioMode.stream,
  });
  Future<SignedDownload> getScriptUrl(String id);
  Future<SignedDownload> getTimingsUrl(String id);
  Future<ProgressResponse> getProgress(String id);
  Future<ProgressWriteResult> putProgress(
    String id,
    ListeningProgress progress,
  );
}

class ApiException implements Exception {
  const ApiException({
    required this.status,
    required this.code,
    required this.message,
  });

  final int status;
  final String code;
  final String message;
}

final class SessionExpired extends ApiException {
  const SessionExpired()
    : super(status: 401, code: 'unauthorized', message: 'Session expired');

  SessionExpired.fromApiException(ApiException error)
    : super(status: error.status, code: error.code, message: error.message);
}
