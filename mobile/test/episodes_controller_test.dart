import 'dart:async';
import 'dart:io';

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:papercast/core/api/models.dart';
import 'package:papercast/features/auth/application/session_controller.dart';
import 'package:papercast/features/episodes/application/episodes_controller.dart';

import 'support/episode_api.dart';

Future<SessionState> waitForSession(ProviderContainer container) {
  final ready = Completer<SessionState>();
  final subscription = container.listen<SessionState>(
    sessionControllerProvider,
    (SessionState? _, SessionState next) {
      if (next.status != SessionStatus.unknown) ready.complete(next);
    },
  );
  return ready.future.whenComplete(subscription.close);
}

void main() {
  test('first page uses the contract limit and keeps API order', () async {
    final (container, api, _) = await episodeFixture();
    await waitForSession(container);
    container.listen(episodesProvider, (_, _) {});
    final first = await container.read(episodesProvider.future);
    expect(api.requests, [(null, 20)]);
    expect(first.page.items.map((episode) => episode.id), [
      'mock-01',
      'mock-02',
      'mock-03',
      'mock-04',
    ]);
    expect(first.page.nextCursor, isNull);
  });

  test('loadMore uses its cursor, deduplicates, and handles a retry', () async {
    final (container, api, _) = await episodeFixture();
    await waitForSession(container);
    final all = (await api.fake.listEpisodes()).items;
    api.list = (cursor, _) async {
      expect(cursor, isNull);
      return EpisodePage(items: all.take(3).toList(), nextCursor: 'cursor');
    };
    container.listen(episodesProvider, (_, _) {});
    final first = await container.read(episodesProvider.future);
    final controller = container.read(episodesProvider.notifier);

    const failure = SocketException('Offline');
    api.list = (cursor, _) async => throw failure;
    await controller.loadMore();
    expect(container.read(episodesProvider).value!.page, same(first.page));
    expect(container.read(episodesProvider).value!.pageError, same(failure));

    final pending = Completer<EpisodePage>();
    api.list = (cursor, _) => pending.future;
    final loading = controller.loadMore();
    expect(container.read(episodesProvider).value!.loadingMore, isTrue);
    await controller.loadMore();
    expect(api.requests, [(null, 20), ('cursor', 20), ('cursor', 20)]);
    pending.complete(
      EpisodePage(items: all.skip(2).toList(), nextCursor: null),
    );
    await loading;
    expect(container.read(episodesProvider).value!.page.items, all);
    expect(container.read(episodesProvider).value!.pageError, isNull);
  });

  test('refresh updates progress and preserves rows on error', () async {
    final (container, api, _) = await episodeFixture();
    await waitForSession(container);
    container.listen(episodesProvider, (_, _) {});
    final first = await container.read(episodesProvider.future);
    await api.fake.putProgress(
      'mock-01',
      testProgress(ListeningState.inProgress),
    );
    await api.fake.putProgress(
      'mock-02',
      testProgress(ListeningState.inProgress, day: 11),
    );

    final refreshed = await container.refresh(episodesProvider.future);
    expect(first.continueEpisode, isNull);
    expect(refreshed.continueEpisode?.id, 'mock-02');

    const failure = SocketException('Offline');
    api.list = (_, _) async => throw failure;
    await expectLater(
      container.refresh(episodesProvider.future),
      throwsA(same(failure)),
    );
    expect(container.read(episodesProvider).error, same(failure));
    expect(container.read(episodesProvider).value, same(refreshed));
  });

  test('a stale next page cannot overwrite a refreshed list', () async {
    final (container, api, _) = await episodeFixture();
    await waitForSession(container);
    final first = await api.fake.listEpisodes(limit: 2);
    api.list = (_, _) async => first;
    container.listen(episodesProvider, (_, _) {});
    await container.read(episodesProvider.future);
    final pending = Completer<EpisodePage>();
    api.list = (_, _) => pending.future;
    final loading = container.read(episodesProvider.notifier).loadMore();

    api.list = null;
    await api.fake.putProgress(
      'mock-01',
      testProgress(ListeningState.finished),
    );
    final refreshed = await container.refresh(episodesProvider.future);
    pending.complete(await api.fake.listEpisodes(cursor: first.nextCursor));
    await loading;
    expect(container.read(episodesProvider).value, same(refreshed));
    expect(
      refreshed.page.items.first.listening?.state,
      ListeningState.finished,
    );
  });
}
