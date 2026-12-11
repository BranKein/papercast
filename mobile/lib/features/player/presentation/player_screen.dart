import 'package:flutter/cupertino.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';

import '../../../core/api/models.dart';
import '../../../core/format.dart';
import '../../../l10n/app_localizations.dart';
import '../../../shared/router/app_router.dart';
import '../../../shared/theme/papercast_colors.dart';
import '../../../shared/theme/papercast_metrics.dart';
import '../../../shared/theme/papercast_text_styles.dart';
import '../application/player_controller.dart';
import 'playback_controls.dart';
import 'subtitle_panel.dart';

class PlayerScreen extends ConsumerWidget {
  const PlayerScreen({required this.id, super.key});

  final String id;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final episode = ref.watch(
      playerProvider(id).select((state) => state.episode),
    );
    final failed = ref.watch(
      playerProvider(id).select((state) => state.failed),
    );
    final subtitles = ref.watch(
      playerProvider(id).select((state) => state.subtitles),
    );
    final strings = AppLocalizations.of(context);
    final theme = Theme.of(context);
    final colors = theme.extension<PapercastColors>()!;
    final controller = ref.read(playerProvider(id).notifier);

    return Material(
      color: colors.bg,
      child: CupertinoPageScaffold(
        backgroundColor: colors.bg,
        navigationBar: CupertinoNavigationBar(
          backgroundColor: colors.bg,
          automaticBackgroundVisibility: false,
          enableBackgroundFilterBlur: false,
          automaticallyImplyLeading: false,
          leading: CupertinoButton(
            padding: EdgeInsets.zero,
            minimumSize: const Size.square(PapercastSpacing.minTouchTarget),
            onPressed: () {
              if (context.canPop()) {
                context.pop();
              } else {
                context.go(AppRoutes.episodes);
              }
            },
            child: Icon(
              Icons.chevron_left_rounded,
              color: colors.text,
              semanticLabel: strings.playerBack,
            ),
          ),
          middle: Text(strings.playerTitle, style: theme.textTheme.titleMedium),
        ),
        child: SafeArea(
          child: LayoutBuilder(
            builder: (context, constraints) => ListView(
              padding: const EdgeInsets.fromLTRB(
                PapercastSpacing.sp5,
                PapercastSpacing.sp5,
                PapercastSpacing.sp5,
                PapercastSpacing.sp4,
              ),
              children: [
                if (episode != null) _EpisodeHeader(episode: episode),
                if (failed)
                  Padding(
                    padding: const EdgeInsets.symmetric(
                      vertical: PapercastSpacing.sp5,
                    ),
                    child: Column(
                      children: [
                        Semantics(
                          liveRegion: true,
                          child: Text(
                            strings.playerError,
                            textAlign: TextAlign.center,
                            style: theme.textTheme.bodyLarge,
                          ),
                        ),
                        CupertinoButton(
                          onPressed: controller.retry,
                          minimumSize: const Size.square(
                            PapercastSpacing.minTouchTarget,
                          ),
                          child: Text(
                            strings.episodesRetry,
                            style: theme.textTheme.titleMedium,
                          ),
                        ),
                      ],
                    ),
                  )
                else if (episode == null)
                  const PlayerLoading()
                else ...[
                  PlaybackControls(id: id),
                  const SizedBox(height: PapercastSpacing.sp5),
                  if (subtitles != null)
                    SubtitlePanel(
                      id: id,
                      lines: subtitles,
                      viewportHeight: constraints.maxHeight * 0.46,
                    ),
                ],
              ],
            ),
          ),
        ),
      ),
    );
  }
}

class _EpisodeHeader extends StatelessWidget {
  const _EpisodeHeader({required this.episode});

  final Episode episode;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final colors = theme.extension<PapercastColors>()!;
    final strings = AppLocalizations.of(context);
    final credits = [
      ?formatEpisodeAuthors(episode.authors, strings),
      ?episode.venue,
    ].where((part) => part.isNotEmpty).join(' · ');

    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Semantics(
          header: true,
          child: Text(
            episode.title,
            style: PapercastTextStyles.readingTitle.copyWith(
              color: colors.text,
              height: 1.2,
            ),
          ),
        ),
        if (credits.isNotEmpty) ...[
          const SizedBox(height: PapercastSpacing.sp2),
          Text(
            credits,
            style: theme.textTheme.bodyMedium?.copyWith(color: colors.text2),
          ),
        ],
        const SizedBox(height: PapercastSpacing.sp4),
      ],
    );
  }
}
