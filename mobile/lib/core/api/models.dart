typedef JsonObject = Map<String, Object?>;

DateTime _utc(Object? value) => DateTime.parse(value as String).toUtc();

final class UserTokens {
  const UserTokens({required this.access, required this.refresh});

  factory UserTokens.fromJson(JsonObject json) => UserTokens(
    access: json['access'] as String,
    refresh: json['refresh'] as String,
  );

  final String access;
  final String refresh;

  JsonObject toJson() => {'access': access, 'refresh': refresh};
}

enum UserStatus { active, suspended }

final class UserProfile {
  const UserProfile({
    required this.userId,
    required this.email,
    required this.name,
    required this.createdAt,
    required this.status,
  });

  factory UserProfile.fromJson(JsonObject json) => UserProfile(
    userId: json['user_id'] as String,
    email: json['email'] as String,
    name: json['name'] as String?,
    createdAt: _utc(json['created_at']),
    status: UserStatus.values.byName(json['status'] as String),
  );

  final String userId;
  final String email;
  final String? name;
  final DateTime createdAt;
  final UserStatus status;

  JsonObject toJson() => {
    'user_id': userId,
    'email': email,
    'name': name,
    'created_at': createdAt.toUtc().toIso8601String(),
    'status': status.name,
  };
}

final class Episode {
  Episode({
    required this.id,
    required this.title,
    required List<String> authors,
    required this.year,
    required this.venue,
    required this.durationS,
    required this.imported,
    required this.createdAt,
    required this.listening,
  }) : authors = List.unmodifiable(authors);

  factory Episode.fromJson(JsonObject json) => Episode(
    id: json['id'] as String,
    title: json['title'] as String,
    authors: (json['authors'] as List<Object?>).cast<String>(),
    year: json['year'] as int?,
    venue: json['venue'] as String?,
    durationS: (json['duration_s'] as num?)?.toDouble(),
    imported: json['imported'] as bool,
    createdAt: _utc(json['created_at']),
    listening: switch (json['listening']) {
      final JsonObject listening => ListeningSummary.fromJson(listening),
      null => null,
      _ => throw const FormatException('Invalid listening summary'),
    },
  );

  final String id;
  final String title;
  final List<String> authors;
  final int? year;
  final String? venue;
  final double? durationS;
  final bool imported;
  final DateTime createdAt;
  final ListeningSummary? listening;

  JsonObject toJson() => {
    'id': id,
    'title': title,
    'authors': authors,
    'year': year,
    'venue': venue,
    'duration_s': durationS,
    'imported': imported,
    'created_at': createdAt.toUtc().toIso8601String(),
    'listening': listening?.toJson(),
  };
}

final class EpisodeDetail {
  const EpisodeDetail({
    required this.episode,
    required this.hasScript,
    required this.hasTimings,
  });

  factory EpisodeDetail.fromJson(JsonObject json) => EpisodeDetail(
    episode: Episode.fromJson(json),
    hasScript: json['has_script'] as bool,
    hasTimings: json['has_timings'] as bool,
  );

  final Episode episode;
  final bool hasScript;
  final bool hasTimings;

  JsonObject toJson() => {
    ...episode.toJson(),
    'has_script': hasScript,
    'has_timings': hasTimings,
  };
}

final class EpisodePage {
  EpisodePage({required List<Episode> items, required this.nextCursor})
    : items = List.unmodifiable(items);

  factory EpisodePage.fromJson(JsonObject json) => EpisodePage(
    items: (json['items'] as List<Object?>)
        .map((item) => Episode.fromJson(item as JsonObject))
        .toList(),
    nextCursor: json['next_cursor'] as String?,
  );

  final List<Episode> items;
  final String? nextCursor;

  JsonObject toJson() => {
    'items': items.map((item) => item.toJson()).toList(),
    'next_cursor': nextCursor,
  };
}

enum ListeningState {
  inProgress('in_progress'),
  finished('finished');

  const ListeningState(this.wireValue);
  final String wireValue;
}

final class ListeningSummary {
  const ListeningSummary({
    required this.positionS,
    this.durationS,
    required this.state,
    required this.updatedAt,
  });

  factory ListeningSummary.fromJson(JsonObject json) => ListeningSummary(
    positionS: (json['position_s'] as num).toDouble(),
    durationS: (json['duration_s'] as num?)?.toDouble(),
    state: ListeningState.values.firstWhere(
      (state) => state.wireValue == json['state'],
    ),
    updatedAt: _utc(json['updated_at']),
  );

  final double positionS;
  final double? durationS;
  final ListeningState state;
  final DateTime updatedAt;

  JsonObject toJson() => {
    'position_s': positionS,
    'duration_s': durationS,
    'state': state.wireValue,
    'updated_at': updatedAt.toUtc().toIso8601String(),
  };
}

final class ListeningProgress {
  const ListeningProgress({
    required this.positionS,
    this.durationS,
    required this.state,
    required this.updatedAt,
    required this.deviceId,
  });

  factory ListeningProgress.fromJson(JsonObject json) {
    final summary = ListeningSummary.fromJson(json);
    return ListeningProgress(
      positionS: summary.positionS,
      durationS: summary.durationS,
      state: summary.state,
      updatedAt: summary.updatedAt,
      deviceId: json['device_id'] as String,
    );
  }

  final double positionS;
  final double? durationS;
  final ListeningState state;
  final DateTime updatedAt;
  final String deviceId;

  ListeningSummary get summary => ListeningSummary(
    positionS: positionS,
    durationS: durationS,
    state: state,
    updatedAt: updatedAt,
  );

  JsonObject toJson() => {...summary.toJson(), 'device_id': deviceId};
}

final class ProgressResponse {
  const ProgressResponse({required this.progress});

  factory ProgressResponse.fromJson(JsonObject json) => ProgressResponse(
    progress: json['progress'] == null
        ? null
        : ListeningProgress.fromJson(json['progress'] as JsonObject),
  );

  final ListeningProgress? progress;

  JsonObject toJson() => {'progress': progress?.toJson()};
}

final class ProgressWriteResult {
  const ProgressWriteResult({required this.applied, required this.progress});

  factory ProgressWriteResult.fromJson(JsonObject json) => ProgressWriteResult(
    applied: json['applied'] as bool,
    progress: ListeningProgress.fromJson(json['progress'] as JsonObject),
  );

  final bool applied;
  final ListeningProgress progress;

  JsonObject toJson() => {'applied': applied, 'progress': progress.toJson()};
}

final class SignedDownload {
  const SignedDownload({required this.url, required this.expiresAt});

  factory SignedDownload.fromJson(JsonObject json) => SignedDownload(
    url: Uri.parse(json['url'] as String),
    expiresAt: _utc(json['expires_at']),
  );

  final Uri url;
  final DateTime expiresAt;

  JsonObject toJson() => {
    'url': url.toString(),
    'expires_at': expiresAt.toUtc().toIso8601String(),
  };
}

final class AudioDownload {
  const AudioDownload({
    required this.url,
    required this.expiresAt,
    required this.sha256,
    required this.size,
  });

  factory AudioDownload.fromJson(JsonObject json) {
    final download = SignedDownload.fromJson(json);
    return AudioDownload(
      url: download.url,
      expiresAt: download.expiresAt,
      sha256: json['sha256'] as String,
      size: json['size'] as int,
    );
  }

  final Uri url;
  final DateTime expiresAt;
  final String sha256;
  final int size;

  JsonObject toJson() => {
    ...SignedDownload(url: url, expiresAt: expiresAt).toJson(),
    'sha256': sha256,
    'size': size,
  };
}

final class ApiError {
  const ApiError({required this.code, required this.message});

  factory ApiError.fromJson(JsonObject json) => ApiError(
    code: json['code'] as String,
    message: json['message'] as String,
  );

  final String code;
  final String message;

  JsonObject toJson() => {'code': code, 'message': message};
}
