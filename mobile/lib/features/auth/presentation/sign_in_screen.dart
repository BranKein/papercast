import 'package:flutter/material.dart';

import '../../../l10n/app_localizations.dart';
import '../../../shared/shell/placeholder_screen.dart';

class SignInScreen extends StatelessWidget {
  const SignInScreen({super.key});

  @override
  Widget build(BuildContext context) =>
      PlaceholderScreen(title: AppLocalizations.of(context).signInTitle);
}
