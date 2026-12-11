import 'package:flutter/cupertino.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../../l10n/app_localizations.dart';
import '../../../shared/theme/papercast_colors.dart';
import '../../../shared/theme/papercast_metrics.dart';
import '../application/player_controller.dart';
import '../data/audio_engine.dart';

const _touchTarget = Size.square(PapercastSpacing.minTouchTarget);

class PlaybackControls extends ConsumerStatefulWidget {
  const PlaybackControls({required this.id, super.key});

  final String id;

  @override
  ConsumerState<PlaybackControls> createState() => _PlaybackControlsState();
}

class _PlaybackControlsState extends ConsumerState<PlaybackControls> {
  double? _scrubbing;

  @override
  Widget build(BuildContext context) {
    final state = ref.watch(playerProvider(widget.id));
    final controller = ref.read(playerProvider(widget.id).notifier);
    final theme = Theme.of(context);
    final strings = AppLocalizations.of(context);
    final colors = theme.extension<PapercastColors>()!;
    final loading = state.loading;
    final duration = state.duration ?? Duration.zero;
    final canSeek = !loading && duration > Duration.zero;
    final max = duration.inMilliseconds.toDouble();
    final value = (_scrubbing ?? state.position.inMilliseconds.toDouble())
        .clamp(0.0, max);
    final position = Duration(milliseconds: value.round());
    final times = theme.textTheme.bodySmall?.copyWith(
      color: colors.text2,
      fontFeatures: const [FontFeature.tabularFigures()],
    );

    return Column(
      children: [
        Semantics(
          key: const ValueKey('player-position'),
          container: true,
          slider: true,
          enabled: canSeek,
          label: strings.playerPosition,
          value: formatPlaybackTime(position),
          increasedValue: canSeek
              ? formatPlaybackTime(_clamp(position + playbackSkip, duration))
              : null,
          decreasedValue: canSeek
              ? formatPlaybackTime(_clamp(position - playbackSkip, duration))
              : null,
          onIncrease: canSeek ? () => controller.skip(playbackSkip) : null,
          onDecrease: canSeek ? () => controller.skip(-playbackSkip) : null,
          excludeSemantics: true,
          child: SizedBox(
            height: PapercastSpacing.minTouchTarget,
            width: double.infinity,
            child: CupertinoSlider(
              value: value,
              max: max > 0 ? max : 1,
              activeColor: colors.accent,
              onChanged: canSeek
                  ? (value) => setState(() => _scrubbing = value)
                  : null,
              onChangeEnd: (value) async {
                await controller.seek(Duration(milliseconds: value.round()));
                if (mounted) setState(() => _scrubbing = null);
              },
            ),
          ),
        ),
        Row(
          mainAxisAlignment: MainAxisAlignment.spaceBetween,
          children: [
            Flexible(child: Text(formatPlaybackTime(position), style: times)),
            if (duration > Duration.zero)
              Flexible(
                child: Text(
                  '−${formatPlaybackTime(duration - position)}',
                  style: times,
                  textAlign: TextAlign.end,
                ),
              ),
          ],
        ),
        const SizedBox(height: PapercastSpacing.sp3),
        Wrap(
          spacing: PapercastSpacing.sp2,
          alignment: WrapAlignment.center,
          crossAxisAlignment: WrapCrossAlignment.center,
          children: [
            _SkipButton(
              forward: false,
              onPressed: canSeek ? () => controller.skip(-playbackSkip) : null,
            ),
            CupertinoButton(
              key: const ValueKey('player-play-pause'),
              minimumSize: const Size.square(64),
              padding: EdgeInsets.zero,
              borderRadius: const BorderRadius.all(Radius.circular(32)),
              color: colors.accent,
              disabledColor: colors.selection,
              onPressed: loading
                  ? null
                  : (state.playing ? controller.pause : controller.play),
              child: Icon(
                state.playing ? Icons.pause_rounded : Icons.play_arrow_rounded,
                color: loading ? colors.text2 : colors.accentInk,
                size: 32,
                semanticLabel: state.playing
                    ? strings.playerPause
                    : strings.playerPlay,
              ),
            ),
            _SkipButton(
              forward: true,
              onPressed: canSeek ? () => controller.skip(playbackSkip) : null,
            ),
            CupertinoButton(
              minimumSize: _touchTarget,
              padding: const EdgeInsets.symmetric(
                horizontal: PapercastSpacing.sp2,
              ),
              onPressed: loading
                  ? null
                  : () => _chooseSpeed(context, state.speed, controller),
              child: Semantics(
                label: strings.playerSpeedValue(_speedLabel(state.speed)),
                excludeSemantics: true,
                child: DecoratedBox(
                  decoration: BoxDecoration(
                    border: Border.all(color: colors.line),
                    borderRadius: const BorderRadius.all(
                      Radius.circular(PapercastRadius.pill),
                    ),
                  ),
                  child: Padding(
                    padding: const EdgeInsets.symmetric(
                      vertical: PapercastSpacing.sp1,
                      horizontal: PapercastSpacing.sp2,
                    ),
                    child: Text(
                      '${_speedLabel(state.speed)}×',
                      style: theme.textTheme.bodyMedium?.copyWith(
                        color: loading ? colors.text2 : colors.text,
                        fontFeatures: const [FontFeature.tabularFigures()],
                      ),
                    ),
                  ),
                ),
              ),
            ),
          ],
        ),
        if (loading)
          PlayerLoading(
            label: state.stage == LoadStage.connecting
                ? strings.playerConnecting
                : strings.playerPreparing,
          )
        else if (state.buffering)
          PlayerLoading(label: _bufferingLabel(strings, state)),
      ],
    );
  }

  Future<void> _chooseSpeed(
    BuildContext context,
    double selected,
    PlayerController controller,
  ) async {
    final strings = AppLocalizations.of(context);
    final speed = await showCupertinoModalPopup<double>(
      context: context,
      builder: (context) => CupertinoActionSheet(
        title: Text(strings.playerSpeed),
        actions: [
          for (final speed in playbackSpeeds)
            CupertinoActionSheetAction(
              isDefaultAction: speed == selected,
              onPressed: () => Navigator.pop(context, speed),
              child: Semantics(
                selected: speed == selected,
                child: Text(strings.playerSpeedValue(_speedLabel(speed))),
              ),
            ),
        ],
        cancelButton: CupertinoActionSheetAction(
          onPressed: () => Navigator.pop(context),
          child: Text(strings.settingsCancel),
        ),
      ),
    );
    if (speed != null && mounted) await controller.setSpeed(speed);
  }
}

class _SkipButton extends StatelessWidget {
  const _SkipButton({required this.forward, required this.onPressed});

  final bool forward;
  final VoidCallback? onPressed;

  @override
  Widget build(BuildContext context) {
    final strings = AppLocalizations.of(context);
    final colors = Theme.of(context).extension<PapercastColors>()!;
    final color = onPressed != null ? colors.text : colors.text2;
    return CupertinoButton(
      minimumSize: _touchTarget,
      padding: EdgeInsets.zero,
      onPressed: onPressed,
      child: Semantics(
        label: forward ? strings.playerSkipForward : strings.playerSkipBack,
        excludeSemantics: true,
        child: Stack(
          alignment: Alignment.center,
          children: [
            Transform.flip(
              flipX: forward,
              child: Icon(Icons.replay_rounded, color: color, size: 34),
            ),
            Padding(
              padding: const EdgeInsets.only(top: 4),
              child: Text(
                strings.playerSkipSeconds,
                textScaler: TextScaler.noScaling,
                style: TextStyle(
                  color: color,
                  fontSize: 11,
                  fontWeight: FontWeight.w600,
                ),
              ),
            ),
          ],
        ),
      ),
    );
  }
}

String _bufferingLabel(AppLocalizations strings, PlayerState state) {
  final duration = state.duration;
  if (duration == null || duration <= Duration.zero) {
    return strings.playerBuffering;
  }
  final percent =
      (state.buffered.inMilliseconds * 100 / duration.inMilliseconds)
          .floor()
          .clamp(0, 100);
  return percent == 0
      ? strings.playerBuffering
      : strings.playerBufferingPercent(percent);
}

class PlayerLoading extends StatelessWidget {
  const PlayerLoading({this.label, super.key});

  final String? label;

  @override
  Widget build(BuildContext context) => Padding(
    padding: const EdgeInsets.only(top: PapercastSpacing.sp3),
    child: Semantics(
      liveRegion: true,
      child: Wrap(
        alignment: WrapAlignment.center,
        crossAxisAlignment: WrapCrossAlignment.center,
        spacing: PapercastSpacing.sp2,
        children: [
          const CupertinoActivityIndicator(radius: 8),
          Text(
            label ?? AppLocalizations.of(context).playerLoading,
            style: Theme.of(context).textTheme.bodySmall,
            textAlign: TextAlign.center,
          ),
        ],
      ),
    ),
  );
}

String _speedLabel(double speed) => speed == speed.truncateToDouble()
    ? speed.toStringAsFixed(0)
    : speed.toString();

Duration _clamp(Duration value, Duration end) =>
    value < Duration.zero ? Duration.zero : (value > end ? end : value);

String formatPlaybackTime(Duration value) {
  final hours = value.inHours;
  final minutes = value.inMinutes.remainder(60);
  final seconds = value.inSeconds.remainder(60).toString().padLeft(2, '0');
  if (hours == 0) return '$minutes:$seconds';
  return '$hours:${minutes.toString().padLeft(2, '0')}:$seconds';
}
