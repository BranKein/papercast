import 'dart:async';
import 'dart:io';

import 'package:flutter/cupertino.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';
import 'package:http/http.dart' as http;

import '../../../core/api/api_client.dart';
import '../../../core/api/models.dart';
import '../../../core/format.dart';
import '../../../l10n/app_localizations.dart';
import '../../../shared/router/app_router.dart';
import '../../../shared/theme/papercast_colors.dart';
import '../../../shared/theme/papercast_metrics.dart';
import '../../../shared/theme/papercast_text_styles.dart';
import '../application/episodes_controller.dart';

class EpisodesScreen extends ConsumerWidget {
  const EpisodesScreen({super.key});

  Future<void> _refresh(WidgetRef ref) async {
    final refreshed = ref.refresh(episodesProvider.future);
    try {
      await refreshed;
    } catch (_) {
      // The provider exposes the error alongside any previous rows.
    }
  }

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final episodes = ref.watch(episodesProvider);
    final strings = AppLocalizations.of(context);
    final colors = Theme.of(context).extension<PapercastColors>()!;
    final current = episodes.value;
    final items = current?.page.items ?? const <Episode>[];
    final resume = current?.continueEpisode;
    final error = episodes.error;
    final pageError = current?.pageError;
    final loadMore = ref.read(episodesProvider.notifier).loadMore;

    Future<void> openEpisode(Episode episode) async {
      await context.pushNamed(
        AppRoutes.player,
        pathParameters: {'id': episode.id},
      );
      if (context.mounted && !ref.read(episodesProvider).isLoading) {
        await _refresh(ref);
      }
    }

    return Scaffold(
      body: SafeArea(
        top: false,
        child: CustomScrollView(
          physics: const BouncingScrollPhysics(
            parent: AlwaysScrollableScrollPhysics(),
          ),
          slivers: [
            CupertinoSliverNavigationBar(
              backgroundColor: colors.bg,
              largeTitle: Text(strings.episodesTitle),
              trailing: CupertinoButton(
                padding: EdgeInsets.zero,
                minimumSize: const Size.square(PapercastSpacing.minTouchTarget),
                onPressed: () => context.push(AppRoutes.settings),
                child: Icon(
                  Icons.settings_outlined,
                  color: colors.accent,
                  semanticLabel: strings.settingsTitle,
                ),
              ),
            ),
            CupertinoSliverRefreshControl(onRefresh: () => _refresh(ref)),
            SliverPadding(
              padding: const EdgeInsets.symmetric(
                horizontal: PapercastSpacing.sp5,
              ),
              sliver: SliverMainAxisGroup(
                slivers: [
                  if (!episodes.isLoading &&
                      error != null &&
                      error is! SessionExpired)
                    SliverToBoxAdapter(
                      child: _EpisodeError(
                        message: strings.episodesError,
                        error: error,
                        retry: () => _refresh(ref),
                      ),
                    ),
                  if (resume != null)
                    SliverToBoxAdapter(
                      child: Padding(
                        padding: const EdgeInsets.only(
                          top: PapercastSpacing.sp4,
                          bottom: PapercastSpacing.sp5,
                        ),
                        child: Column(
                          crossAxisAlignment: CrossAxisAlignment.stretch,
                          children: [
                            Semantics(
                              header: true,
                              child: Text(
                                strings.episodesContinue,
                                style: Theme.of(context).textTheme.titleLarge,
                              ),
                            ),
                            _EpisodeRow(
                              episode: resume,
                              icon: Icons.play_arrow_rounded,
                              onPressed: () => openEpisode(resume),
                            ),
                          ],
                        ),
                      ),
                    ),
                  if (current == null && episodes.isLoading)
                    const SliverToBoxAdapter(child: _EpisodesSkeleton()),
                  if (current != null && items.isEmpty && error == null)
                    SliverToBoxAdapter(
                      child: Padding(
                        padding: const EdgeInsets.symmetric(
                          vertical: PapercastSpacing.sp5,
                        ),
                        child: Column(
                          crossAxisAlignment: CrossAxisAlignment.start,
                          children: [
                            Text(
                              strings.episodesEmptyTitle,
                              style: Theme.of(context).textTheme.titleLarge,
                            ),
                            const SizedBox(height: PapercastSpacing.sp2),
                            Text(
                              strings.episodesEmptyDescription,
                              style: TextStyle(color: colors.text2),
                            ),
                          ],
                        ),
                      ),
                    ),
                  SliverList.builder(
                    itemCount: items.length,
                    itemBuilder: (context, index) {
                      final episode = items[index];
                      return _EpisodeRow(
                        key: ValueKey(episode.id),
                        episode: episode,
                        onPressed: () => openEpisode(episode),
                      );
                    },
                  ),
                  if (!episodes.isLoading &&
                      error == null &&
                      current?.page.nextCursor != null)
                    SliverToBoxAdapter(
                      child: switch (pageError) {
                        SessionExpired() => const SizedBox.shrink(),
                        final Object error => _EpisodeError(
                          message: strings.episodesMoreError,
                          error: error,
                          retry: loadMore,
                        ),
                        null => CupertinoButton(
                          minimumSize: const Size.square(
                            PapercastSpacing.minTouchTarget,
                          ),
                          onPressed: current!.loadingMore ? null : loadMore,
                          child: Text(
                            current.loadingMore
                                ? strings.episodesLoading
                                : strings.episodesLoadMore,
                            style: TextStyle(color: colors.accent),
                          ),
                        ),
                      },
                    ),
                ],
              ),
            ),
          ],
        ),
      ),
    );
  }
}

class _EpisodeRow extends StatelessWidget {
  const _EpisodeRow({
    super.key,
    required this.episode,
    required this.onPressed,
    this.icon = Icons.chevron_right,
  });

  final Episode episode;
  final VoidCallback onPressed;
  final IconData icon;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final colors = theme.extension<PapercastColors>()!;
    final strings = AppLocalizations.of(context);
    final authors = formatEpisodeAuthors(episode.authors, strings);
    final duration = formatEpisodeDuration(episode.durationS, strings);
    final listening = episode.listening;
    final status = formatListeningState(listening, strings);
    final imported = episode.imported ? strings.episodeImported : null;
    final metadata = [
      if (episode.year != null) episode.year.toString(),
      ?episode.venue,
      ?duration,
    ].join(' · ');
    final total = listening?.durationS ?? episode.durationS;
    final progress = switch (listening?.state) {
      ListeningState.finished => 1.0,
      ListeningState.inProgress when total != null =>
        (listening!.positionS / total).clamp(0.0, 1.0),
      ListeningState.inProgress || null => null,
    };
    final statusColor = switch (listening?.state) {
      ListeningState.finished => colors.done,
      ListeningState.inProgress => colors.running,
      null => colors.text2,
    };
    final secondary = theme.textTheme.bodySmall?.copyWith(color: colors.text2);

    return Semantics(
      button: true,
      label: [
        episode.title,
        ?authors,
        if (metadata.isNotEmpty) metadata,
        ?imported,
        status,
      ].join(', '),
      onTap: onPressed,
      excludeSemantics: true,
      child: DecoratedBox(
        decoration: BoxDecoration(
          border: Border(bottom: BorderSide(color: colors.line)),
        ),
        child: CupertinoButton(
          padding: const EdgeInsets.symmetric(vertical: PapercastSpacing.sp3),
          minimumSize: const Size.square(PapercastSpacing.minTouchTarget),
          alignment: Alignment.centerLeft,
          onPressed: onPressed,
          child: Row(
            children: [
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Text(
                      episode.title,
                      maxLines: 2,
                      overflow: TextOverflow.ellipsis,
                      style: PapercastTextStyles.readingTitle.copyWith(
                        fontSize: PapercastTextStyles.xl,
                        color: colors.text,
                      ),
                    ),
                    if (authors != null) Text(authors, style: secondary),
                    if (metadata.isNotEmpty || imported != null)
                      Padding(
                        padding: const EdgeInsets.only(
                          top: PapercastSpacing.sp1,
                        ),
                        child: Wrap(
                          spacing: PapercastSpacing.sp2,
                          runSpacing: PapercastSpacing.sp1,
                          crossAxisAlignment: WrapCrossAlignment.center,
                          children: [
                            if (metadata.isNotEmpty)
                              Text(metadata, style: secondary),
                            if (imported != null)
                              Container(
                                padding: const EdgeInsets.symmetric(
                                  horizontal: PapercastSpacing.sp1,
                                ),
                                decoration: BoxDecoration(
                                  border: Border.all(color: colors.line),
                                  borderRadius: BorderRadius.circular(
                                    PapercastRadius.sm,
                                  ),
                                ),
                                child: Text(imported, style: secondary),
                              ),
                          ],
                        ),
                      ),
                    const SizedBox(height: PapercastSpacing.sp2),
                    Text(
                      status,
                      style: secondary?.copyWith(color: statusColor),
                    ),
                    if (progress != null)
                      Padding(
                        padding: const EdgeInsets.only(
                          top: PapercastSpacing.sp1,
                        ),
                        child: LinearProgressIndicator(
                          value: progress,
                          minHeight: 2,
                          color: statusColor,
                          backgroundColor: colors.line,
                        ),
                      ),
                  ],
                ),
              ),
              const SizedBox(width: PapercastSpacing.sp4),
              Icon(icon, color: colors.text2, size: PapercastTextStyles.md),
            ],
          ),
        ),
      ),
    );
  }
}

class _EpisodeError extends StatelessWidget {
  const _EpisodeError({
    required this.message,
    required this.error,
    required this.retry,
  });

  final String message;
  final Object error;
  final VoidCallback retry;

  @override
  Widget build(BuildContext context) {
    final strings = AppLocalizations.of(context);
    final colors = Theme.of(context).extension<PapercastColors>()!;
    final offline = switch (error) {
      SocketException() || http.ClientException() || TimeoutException() => true,
      _ => false,
    };

    return Padding(
      padding: const EdgeInsets.symmetric(vertical: PapercastSpacing.sp3),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Semantics(
            liveRegion: true,
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(message, style: TextStyle(color: colors.fail)),
                if (offline)
                  Text(
                    strings.episodesOffline,
                    style: TextStyle(color: colors.text2),
                  ),
              ],
            ),
          ),
          CupertinoButton(
            padding: EdgeInsets.zero,
            minimumSize: const Size.square(PapercastSpacing.minTouchTarget),
            onPressed: retry,
            child: Text(
              strings.episodesRetry,
              style: TextStyle(color: colors.accent),
            ),
          ),
        ],
      ),
    );
  }
}

class _EpisodesSkeleton extends StatelessWidget {
  const _EpisodesSkeleton();

  @override
  Widget build(BuildContext context) {
    final colors = Theme.of(context).extension<PapercastColors>()!;
    return Semantics(
      label: AppLocalizations.of(context).episodesLoading,
      liveRegion: true,
      child: Column(
        children: [
          for (var i = 0; i < 4; i++)
            Container(
              width: double.infinity,
              padding: const EdgeInsets.symmetric(
                vertical: PapercastSpacing.sp4,
              ),
              decoration: BoxDecoration(
                border: Border(bottom: BorderSide(color: colors.line)),
              ),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  for (final (width, height) in [
                    (0.83, 20.0),
                    (0.52, 13.0),
                    (0.28, 12.0),
                  ])
                    Padding(
                      padding: const EdgeInsets.only(
                        bottom: PapercastSpacing.sp2,
                      ),
                      child: FractionallySizedBox(
                        widthFactor: width,
                        child: DecoratedBox(
                          decoration: BoxDecoration(
                            color: colors.selection,
                            borderRadius: BorderRadius.circular(
                              PapercastRadius.sm,
                            ),
                          ),
                          child: SizedBox(height: height),
                        ),
                      ),
                    ),
                ],
              ),
            ),
        ],
      ),
    );
  }
}
