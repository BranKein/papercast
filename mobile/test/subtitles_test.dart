import 'package:flutter_test/flutter_test.dart';
import 'package:papercast/features/player/application/subtitles.dart';

const _script = '''
# Title

## Introduction
**릴리**: 첫 번째 대사

## Discussion
**제임스**: 두 번째 대사
''';
const _timings = '''
{"version":1,"duration_s":9,"lines":[
  {"start_s":1,"end_s":3.5},
  {"start_s":4,"end_s":9}
]}
''';

void main() {
  test('ignores headings and pairs dialogue and timing lines in order', () {
    final lines = parseSubtitles(_script, _timings);
    expect(lines.map((line) => line.speaker), ['릴리', '제임스']);
    expect(lines.map((line) => line.text), ['첫 번째 대사', '두 번째 대사']);
    expect(lines.map((line) => line.startS), [1, 4]);
    expect(lines.map((line) => line.endS), [3.5, 9]);

    expect(currentSubtitleIndex(lines, 0.9), isNull);
    expect(currentSubtitleIndex(lines, 1), 0);
    expect(currentSubtitleIndex(lines, 3.5), isNull);
    expect(currentSubtitleIndex(lines, 4), 1);
    expect(currentSubtitleIndex(lines, 8.9), 1);
    expect(currentSubtitleIndex(lines, 9), isNull);
  });

  test('returns no subtitles for count mismatches or missing files', () {
    expect(parseSubtitles('**릴리**: 한 줄', _timings), isEmpty);
    expect(parseSubtitles(null, _timings), isEmpty);
    expect(parseSubtitles(_script, null), isEmpty);
    expect(currentSubtitleIndex([], 2), isNull);
  });

  test('returns no subtitles for corrupt or incompatible data', () {
    expect(parseSubtitles(_script, '{'), isEmpty);
    expect(parseSubtitles(_script, _timings.replaceFirst('1,', '2,')), isEmpty);
    expect(
      parseSubtitles(
        _script,
        _timings.replaceFirst('"start_s":4', '"start_s":3'),
      ),
      isEmpty,
    );
    expect(
      parseSubtitles(_script, _timings.replaceFirst('"end_s":9', '"end_s":10')),
      isEmpty,
    );
    expect(parseSubtitles('$_script\nUnexpected body', _timings), isEmpty);
  });
}
