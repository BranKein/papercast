import 'package:flutter/material.dart';

@immutable
class PapercastColors extends ThemeExtension<PapercastColors> {
  const PapercastColors({
    required this.bg,
    required this.text,
    required this.text2,
    required this.line,
    required this.accent,
    required this.accentInk,
    required this.selection,
    required this.running,
    required this.done,
    required this.wait,
    required this.fail,
  });

  static const light = PapercastColors(
    bg: Color(0xfff9f9f8),
    text: Color(0xff1f2022),
    text2: Color(0xff585a5e),
    line: Color(0xffdadad6),
    accent: Color(0xff1f2022),
    accentInk: Color(0xfff9f9f8),
    selection: Color(0xffe3e3dd),
    running: Color(0xff1c58a8),
    done: Color(0xff1f7a45),
    wait: Color(0xff86580a),
    fail: Color(0xffb92f26),
  );

  static const dark = PapercastColors(
    bg: Color(0xff1a1815),
    text: Color(0xffece7dc),
    text2: Color(0xffa8a193),
    line: Color(0xff38332b),
    accent: Color(0xffece7dc),
    accentInk: Color(0xff1a1815),
    selection: Color(0xff4a4128),
    running: Color(0xff7fb2f0),
    done: Color(0xff6cc98f),
    wait: Color(0xffe6b655),
    fail: Color(0xfff08379),
  );

  final Color bg;
  final Color text;
  final Color text2;
  final Color line;
  final Color accent;
  final Color accentInk;
  final Color selection;
  final Color running;
  final Color done;
  final Color wait;
  final Color fail;

  @override
  PapercastColors copyWith({
    Color? bg,
    Color? text,
    Color? text2,
    Color? line,
    Color? accent,
    Color? accentInk,
    Color? selection,
    Color? running,
    Color? done,
    Color? wait,
    Color? fail,
  }) => PapercastColors(
    bg: bg ?? this.bg,
    text: text ?? this.text,
    text2: text2 ?? this.text2,
    line: line ?? this.line,
    accent: accent ?? this.accent,
    accentInk: accentInk ?? this.accentInk,
    selection: selection ?? this.selection,
    running: running ?? this.running,
    done: done ?? this.done,
    wait: wait ?? this.wait,
    fail: fail ?? this.fail,
  );

  @override
  PapercastColors lerp(covariant PapercastColors? other, double t) {
    if (other == null) return this;
    return PapercastColors(
      bg: Color.lerp(bg, other.bg, t)!,
      text: Color.lerp(text, other.text, t)!,
      text2: Color.lerp(text2, other.text2, t)!,
      line: Color.lerp(line, other.line, t)!,
      accent: Color.lerp(accent, other.accent, t)!,
      accentInk: Color.lerp(accentInk, other.accentInk, t)!,
      selection: Color.lerp(selection, other.selection, t)!,
      running: Color.lerp(running, other.running, t)!,
      done: Color.lerp(done, other.done, t)!,
      wait: Color.lerp(wait, other.wait, t)!,
      fail: Color.lerp(fail, other.fail, t)!,
    );
  }
}
