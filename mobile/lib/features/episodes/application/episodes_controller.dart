import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../../core/api/models.dart';
import '../../../shared/providers/api_providers.dart';
import '../../auth/application/session_controller.dart';
import '../../player/application/audio_url_cache.dart';
import '../data/episodes_repository.dart';

final episodesProvider =
    AsyncNotifierProvider.autoDispose<EpisodesController, EpisodesState>(
      EpisodesController.new,
      retry: (_, _) => null,
    );

final class EpisodesState {
  const EpisodesState(this.page, {this.loadingMore = false, this.pageError});

  final EpisodePage page;
  final bool loadingMore;
  final Object? pageError;

  Episode? get continueEpisode {
    Episode? latest;
    for (final episode in page.items) {
      final listening = episode.listening;
      if (listening?.state == ListeningState.inProgress &&
          (latest == null ||
              listening!.updatedAt.isAfter(latest.listening!.updatedAt))) {
        latest = episode;
      }
    }
    return latest;
  }
}

final class EpisodesController extends AsyncNotifier<EpisodesState> {
  @override
  Future<EpisodesState> build() async {
    final status = ref.watch(
      sessionControllerProvider.select((session) => session.status),
    );
    if (status != SessionStatus.signedIn) {
      return EpisodesState(EpisodePage(items: [], nextCursor: null));
    }
    final repository = EpisodesRepository(ref.watch(apiProvider));
    final page = _merge([], await repository.list());
    // Only the newest few: each URL costs two Lambda calls.
    ref
        .read(audioUrlCacheProvider)
        .prefetch(page.items.take(prefetchCount).map((e) => e.id));
    return EpisodesState(page);
  }

  static const prefetchCount = 2;

  Future<void> loadMore() async {
    final current = state.value;
    final cursor = current?.page.nextCursor;
    if (current == null ||
        cursor == null ||
        state.isLoading ||
        state.hasError ||
        current.loadingMore) {
      return;
    }

    final requestRef = ref;
    final repository = EpisodesRepository(requestRef.read(apiProvider));
    state = AsyncData(EpisodesState(current.page, loadingMore: true));
    try {
      final next = await repository.list(cursor: cursor);
      if (!requestRef.mounted) return;
      state = AsyncData(EpisodesState(_merge(current.page.items, next)));
    } catch (error) {
      if (!requestRef.mounted) return;
      state = AsyncData(EpisodesState(current.page, pageError: error));
    }
  }

  EpisodePage _merge(List<Episode> previous, EpisodePage next) {
    final byId = {for (final episode in previous) episode.id: episode};
    for (final episode in next.items) {
      byId[episode.id] = episode;
    }
    return EpisodePage(
      items: byId.values.toList(),
      nextCursor: next.nextCursor,
    );
  }
}
