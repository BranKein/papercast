import 'dart:async';

import 'package:flutter/cupertino.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../../l10n/app_localizations.dart';
import '../../../shared/theme/papercast_colors.dart';
import '../../../shared/theme/papercast_metrics.dart';
import '../application/player_controller.dart';
import '../application/subtitles.dart';
import 'playback_controls.dart';

class SubtitlePanel extends ConsumerStatefulWidget {
  const SubtitlePanel({
    required this.id,
    required this.lines,
    required this.viewportHeight,
    super.key,
  });

  final String id;
  final List<SubtitleLine> lines;
  final double viewportHeight;

  @override
  ConsumerState<SubtitlePanel> createState() => _SubtitlePanelState();
}

class _SubtitlePanelState extends ConsumerState<SubtitlePanel> {
  final _scroll = ScrollController();
  int? _revealed;

  @override
  void dispose() {
    _scroll.dispose();
    super.dispose();
  }

  void _follow(int index) {
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!mounted || !_scroll.hasClients || _revealed != index) return;
      final target = GlobalObjectKey(widget.lines[index]).currentContext
          ?.findRenderObject();
      if (target == null || !target.attached) return;
      unawaited(
        _scroll.position.ensureVisible(
          target,
          alignment: 0.20,
          duration: MediaQuery.disableAnimationsOf(context)
              ? Duration.zero
              : const Duration(milliseconds: 220),
          curve: Curves.easeOutCubic,
        ),
      );
    });
  }

  @override
  Widget build(BuildContext context) {
    final active = ref.watch(
      playerProvider(widget.id).select((state) => state.activeSubtitle),
    );
    final controller = ref.read(playerProvider(widget.id).notifier);
    final strings = AppLocalizations.of(context);
    final theme = Theme.of(context);
    final colors = theme.extension<PapercastColors>()!;
    if (widget.lines.isEmpty) {
      return DecoratedBox(
        decoration: BoxDecoration(
          border: Border(top: BorderSide(color: colors.line)),
        ),
        child: Padding(
          padding: const EdgeInsets.only(top: PapercastSpacing.sp4),
          child: Text(
            strings.playerSubtitlesUnavailable,
            style: theme.textTheme.bodyMedium?.copyWith(color: colors.text2),
          ),
        ),
      );
    }
    if (active != null && active != _revealed) {
      _revealed = active;
      _follow(active);
    }

    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        const SizedBox(height: PapercastSpacing.sp1),
        DecoratedBox(
          decoration: BoxDecoration(
            border: Border(top: BorderSide(color: colors.line)),
          ),
          child: SizedBox(
            width: double.infinity,
            child: Padding(
              padding: const EdgeInsets.symmetric(
                vertical: PapercastSpacing.sp3,
              ),
              child: Semantics(
                header: true,
                child: Text(
                  strings.playerSubtitles,
                  style: theme.textTheme.titleMedium,
                ),
              ),
            ),
          ),
        ),
        SizedBox(
          height: widget.viewportHeight,
          child: CupertinoScrollbar(
            controller: _scroll,
            child: SingleChildScrollView(
              controller: _scroll,
              primary: false,
              child: Column(
                children: [
                  for (final (index, line) in widget.lines.indexed)
                    _SubtitleRow(
                      key: GlobalObjectKey(line),
                      line: line,
                      active: index == active,
                      onPressed: () => controller.seek(
                        Duration(milliseconds: (line.startS * 1000).round()),
                      ),
                    ),
                ],
              ),
            ),
          ),
        ),
      ],
    );
  }
}

class _SubtitleRow extends StatelessWidget {
  const _SubtitleRow({
    required this.line,
    required this.active,
    required this.onPressed,
    super.key,
  });

  final SubtitleLine line;
  final bool active;
  final VoidCallback onPressed;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final colors = theme.extension<PapercastColors>()!;
    final caption = theme.textTheme.bodySmall?.copyWith(color: colors.text2);
    return Semantics(
      selected: active,
      child: DecoratedBox(
        decoration: BoxDecoration(
          color: active ? colors.selection : null,
          borderRadius: const BorderRadius.all(
            Radius.circular(PapercastRadius.lg),
          ),
        ),
        child: CupertinoButton(
          onPressed: onPressed,
          minimumSize: const Size.square(PapercastSpacing.minTouchTarget),
          padding: const EdgeInsets.all(PapercastSpacing.sp3),
          alignment: Alignment.centerLeft,
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Wrap(
                alignment: WrapAlignment.spaceBetween,
                spacing: PapercastSpacing.sp2,
                children: [
                  Text(
                    line.speaker,
                    style: caption?.copyWith(fontWeight: FontWeight.w600),
                  ),
                  Text(
                    formatPlaybackTime(Duration(seconds: line.startS.floor())),
                    style: caption?.copyWith(
                      fontFeatures: const [FontFeature.tabularFigures()],
                    ),
                  ),
                ],
              ),
              const SizedBox(height: PapercastSpacing.sp1),
              Text(
                line.text,
                style: theme.textTheme.bodyLarge?.copyWith(
                  height: 1.45,
                  color: active ? colors.text : colors.text2,
                  fontWeight: active ? FontWeight.w600 : FontWeight.w400,
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }
}
