import 'package:flutter_test/flutter_test.dart';
import 'package:papercast/core/api/models.dart';
import 'package:papercast/core/format.dart';
import 'package:papercast/l10n/app_localizations_ko.dart';

import 'support/episode_api.dart';

void main() {
  final strings = AppLocalizationsKo();

  test('duration omits missing values and uses whole minutes', () {
    expect(formatEpisodeDuration(null, strings), isNull);
    expect(formatEpisodeDuration(59.999, strings), '1분 미만');
    expect(formatEpisodeDuration(60, strings), '1분');
    expect(formatEpisodeDuration(48 * 60 + 59, strings), '48분');
  });

  test('authors keep short credits and condense long credits', () {
    expect(formatEpisodeAuthors([], strings), isNull);
    expect(formatEpisodeAuthors(['김서연'], strings), '김서연');
    expect(formatEpisodeAuthors(['김서연', '박지호'], strings), '김서연, 박지호');
    expect(formatEpisodeAuthors(['김서연', '박지호', '이하은'], strings), '김서연 외 2명');
    expect(
      formatEpisodeAuthors([
        '김서연',
        'Long Author Name With Institutional Suffix',
      ], strings),
      '김서연 외 1명',
    );
  });

  test('listening status matches desktop wording', () {
    expect(formatListeningState(null, strings), '안 들음');
    final brief = ListeningSummary(
      positionS: 59.999,
      state: ListeningState.inProgress,
      updatedAt: DateTime.utc(2026),
    );
    expect(formatListeningState(brief, strings), '듣는 중 1분 미만');
    expect(
      formatListeningState(
        testProgress(ListeningState.inProgress).summary,
        strings,
      ),
      '듣는 중 12분',
    );
    expect(
      formatListeningState(
        testProgress(ListeningState.finished).summary,
        strings,
      ),
      '다 들음',
    );
  });
}
