import '../l10n/app_localizations.dart';
import 'api/models.dart';

String? formatEpisodeDuration(double? seconds, AppLocalizations strings) {
  if (seconds == null) return null;
  return seconds < 60
      ? strings.durationUnderMinute
      : strings.durationMinutes((seconds / 60).floor());
}

String? formatEpisodeAuthors(List<String> authors, AppLocalizations strings) {
  if (authors.isEmpty) return null;
  final joined = authors.join(', ');
  if (authors.length == 1 || (authors.length == 2 && joined.length <= 42)) {
    return joined;
  }
  return strings.episodeOtherAuthors(authors.first, authors.length - 1);
}

String formatListeningState(
  ListeningSummary? listening,
  AppLocalizations strings,
) {
  return switch (listening) {
    null => strings.listeningNotStarted,
    ListeningSummary(state: ListeningState.finished) =>
      strings.listeningFinished,
    ListeningSummary(:final positionS) when positionS < 60 =>
      strings.listeningUnderMinute,
    ListeningSummary(:final positionS) => strings.listeningMinutes(
      (positionS / 60).floor(),
    ),
  };
}
