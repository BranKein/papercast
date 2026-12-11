import '../../../core/api/api_client.dart';
import '../../../core/api/models.dart';

final class EpisodesRepository {
  const EpisodesRepository(this._api);

  final PapercastApi _api;
  static const pageSize = 20;

  Future<EpisodePage> list({String? cursor}) =>
      _api.listEpisodes(cursor: cursor, limit: pageSize);
}
