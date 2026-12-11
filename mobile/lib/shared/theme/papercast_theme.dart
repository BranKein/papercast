import 'package:flutter/material.dart';

import 'papercast_colors.dart';
import 'papercast_text_styles.dart';

ThemeData buildPapercastTheme(Brightness brightness) {
  final colors = brightness == Brightness.light
      ? PapercastColors.light
      : PapercastColors.dark;
  return ThemeData(
    brightness: brightness,
    scaffoldBackgroundColor: colors.bg,
    colorScheme: ColorScheme.fromSeed(
      seedColor: colors.accent,
      brightness: brightness,
      dynamicSchemeVariant: DynamicSchemeVariant.monochrome,
      primary: colors.accent,
      onPrimary: colors.accentInk,
      surface: colors.bg,
      onSurface: colors.text,
      onSurfaceVariant: colors.text2,
      outlineVariant: colors.line,
      error: colors.fail,
    ),
    textTheme: PapercastTextStyles.standard.apply(
      bodyColor: colors.text,
      displayColor: colors.text,
    ),
    textSelectionTheme: TextSelectionThemeData(
      cursorColor: colors.accent,
      selectionColor: colors.selection,
      selectionHandleColor: colors.accent,
    ),
    extensions: [colors],
  );
}
