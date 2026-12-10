import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import 'l10n/app_localizations.dart';
import 'shared/providers/core_providers.dart';
import 'shared/theme/papercast_theme.dart';

class PapercastApp extends ConsumerWidget {
  const PapercastApp({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) => MaterialApp.router(
    onGenerateTitle: (context) => AppLocalizations.of(context).appTitle,
    debugShowCheckedModeBanner: false,
    theme: buildPapercastTheme(Brightness.light),
    darkTheme: buildPapercastTheme(Brightness.dark),
    themeMode: ThemeMode.system,
    locale: const Locale('ko'),
    supportedLocales: AppLocalizations.supportedLocales,
    localizationsDelegates: AppLocalizations.localizationsDelegates,
    routerConfig: ref.watch(routerProvider),
  );
}
