import 'package:flutter/material.dart';

abstract final class PapercastTextStyles {
  static const xs = 12.0;
  static const sm = 13.0;
  static const md = 14.0;
  static const lg = 16.0;
  static const xl = 20.0;
  static const xxl = 24.0;

  static const standard = TextTheme(
    headlineSmall: TextStyle(fontSize: xxl, fontWeight: FontWeight.w600),
    titleLarge: TextStyle(fontSize: xl, fontWeight: FontWeight.w600),
    titleMedium: TextStyle(fontSize: lg, fontWeight: FontWeight.w500),
    bodyLarge: TextStyle(fontSize: lg),
    bodyMedium: TextStyle(fontSize: md),
    bodySmall: TextStyle(fontSize: sm),
    labelSmall: TextStyle(fontSize: xs),
  );

  static const readingTitle = TextStyle(
    fontFamily: 'Iowan Old Style',
    fontFamilyFallback: ['New York', 'AppleMyungjo'],
    fontSize: xxl,
  );
}
