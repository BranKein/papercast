import 'dart:convert';

final class SubtitleLine {
  const SubtitleLine(this.speaker, this.text, this.startS, this.endS);

  final String speaker;
  final String text;
  final double startS;
  final double endS;
}

final _dialogue = RegExp(r'^\*\*([^*]+)\*\*:\s+(.+)$');
final _heading = RegExp(r'^#{1,6}\s');

List<SubtitleLine> parseSubtitles(String? script, String? timings) {
  if (script == null || timings == null) return const [];
  final dialogue = <(String, String)>[];
  for (final raw in const LineSplitter().convert(script)) {
    final line = raw.trim();
    if (line.isEmpty || _heading.hasMatch(line)) continue;
    final match = _dialogue.firstMatch(line);
    if (match == null || match[1]!.trim().isEmpty) return const [];
    dialogue.add((match[1]!.trim(), match[2]!));
  }

  final Object? data;
  try {
    data = jsonDecode(timings);
  } on FormatException {
    return const [];
  }
  if (data
      case {
        'version': 1,
        'duration_s': final num duration,
        'lines': final List<Object?> timings,
      }
      when duration.isFinite &&
          duration >= 0 &&
          timings.length == dialogue.length) {
    var previousEnd = 0.0;
    final result = <SubtitleLine>[];
    for (var i = 0; i < timings.length; i++) {
      if (timings[i] case {'start_s': final num start, 'end_s': final num end}
          when start >= previousEnd && end >= start && end <= duration) {
        final (speaker, text) = dialogue[i];
        previousEnd = end.toDouble();
        result.add(SubtitleLine(speaker, text, start.toDouble(), previousEnd));
      } else {
        return const [];
      }
    }
    return List.unmodifiable(result);
  }
  return const [];
}

int? currentSubtitleIndex(List<SubtitleLine> lines, double positionS) {
  var low = 0;
  var high = lines.length;
  while (low < high) {
    final middle = (low + high) ~/ 2;
    if (lines[middle].startS <= positionS) {
      low = middle + 1;
    } else {
      high = middle;
    }
  }
  return low > 0 && positionS < lines[low - 1].endS ? low - 1 : null;
}
