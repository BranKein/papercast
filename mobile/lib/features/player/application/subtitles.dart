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

// Partial embedded dialogue must not fall back to script lines.
bool _hasDialogueFields(List<Object?> lines) => lines.any(
  (line) =>
      line is Map && (line.containsKey('speaker') || line.containsKey('text')),
);

bool timingsHaveText(String timings) {
  try {
    final data = jsonDecode(timings);
    if (data case {'lines': final List<Object?> lines}) {
      return _hasDialogueFields(lines);
    }
    return false;
  } on FormatException {
    return false;
  }
}

List<SubtitleLine> parseSubtitles(String? script, String? timings) {
  if (timings == null) return const [];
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
      when duration.isFinite && duration >= 0) {
    final hasText = _hasDialogueFields(timings);
    final dialogue = <(String, String)>[];
    if (!hasText) {
      if (script == null) return const [];
      for (final raw in const LineSplitter().convert(script)) {
        final line = raw.trim();
        if (line.isEmpty || _heading.hasMatch(line)) continue;
        final match = _dialogue.firstMatch(line);
        if (match == null || match[1]!.trim().isEmpty) return const [];
        dialogue.add((match[1]!.trim(), match[2]!));
      }
      if (timings.length != dialogue.length) return const [];
    }
    var previousEnd = 0.0;
    final result = <SubtitleLine>[];
    for (var i = 0; i < timings.length; i++) {
      if (timings[i] case {'start_s': final num start, 'end_s': final num end}
          when start >= previousEnd && end >= start && end <= duration) {
        final (String, String) line;
        if (hasText) {
          if (timings[i]
              case {'speaker': final String speaker, 'text': final String text}
              when speaker.trim().isNotEmpty && text.isNotEmpty) {
            line = (speaker, text);
          } else {
            return const [];
          }
        } else {
          line = dialogue[i];
        }
        final (speaker, text) = line;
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
