import 'package:flutter/material.dart';

import '../../../l10n/app_localizations.dart';
import '../../../shared/shell/placeholder_screen.dart';

class PlayerScreen extends StatelessWidget {
  const PlayerScreen({super.key});

  @override
  Widget build(BuildContext context) =>
      PlaceholderScreen(title: AppLocalizations.of(context).playerTitle);
}
