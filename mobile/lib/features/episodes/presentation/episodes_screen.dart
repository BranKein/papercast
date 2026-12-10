import 'package:flutter/material.dart';

import '../../../l10n/app_localizations.dart';
import '../../../shared/shell/placeholder_screen.dart';

class EpisodesScreen extends StatelessWidget {
  const EpisodesScreen({super.key});

  @override
  Widget build(BuildContext context) =>
      PlaceholderScreen(title: AppLocalizations.of(context).episodesTitle);
}
