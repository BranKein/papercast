import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../theme/papercast_metrics.dart';

class PlaceholderScreen extends StatelessWidget {
  const PlaceholderScreen({required this.title, super.key});

  final String title;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    return AnnotatedRegion<SystemUiOverlayStyle>(
      value: theme.brightness == Brightness.dark
          ? SystemUiOverlayStyle.light
          : SystemUiOverlayStyle.dark,
      child: Scaffold(
        body: SafeArea(
          child: Padding(
            padding: const EdgeInsets.all(PapercastSpacing.sp5),
            child: Semantics(
              header: true,
              child: Text(title, style: theme.textTheme.headlineSmall),
            ),
          ),
        ),
      ),
    );
  }
}
