import 'package:flutter/material.dart';
import 'package:go_router/go_router.dart';

import '../../features/auth/application/session_controller.dart';
import '../../features/auth/presentation/sign_in_screen.dart';
import '../../features/episodes/presentation/episodes_screen.dart';
import '../../features/player/presentation/player_screen.dart';
import '../../features/settings/presentation/settings_screen.dart';
import '../../l10n/app_localizations.dart';

abstract final class AppRoutes {
  static const signIn = '/sign-in';
  static const episodes = '/episodes';
  static const settings = '/settings';
  static const player = '/player/:id';
}

GoRouter buildRouter({
  required ValueNotifier<SessionStatus> session,
  String initialLocation = '/',
}) => GoRouter(
  initialLocation: initialLocation,
  refreshListenable: session,
  redirect: (_, state) {
    final path = state.uri.path;
    switch (session.value) {
      case SessionStatus.unknown:
        return path == '/'
            ? null
            : Uri(
                path: '/',
                queryParameters: {'from': state.uri.toString()},
              ).toString();
      case SessionStatus.signedOut:
        return path == AppRoutes.signIn ? null : AppRoutes.signIn;
      case SessionStatus.signedIn:
        if (path == '/') {
          final from = Uri.tryParse(state.uri.queryParameters['from'] ?? '');
          if (from != null &&
              !from.hasScheme &&
              !from.hasAuthority &&
              from.path.startsWith('/player/') &&
              from.pathSegments.length == 2) {
            return from.toString();
          }
          return AppRoutes.episodes;
        }
        return path == AppRoutes.signIn ? AppRoutes.episodes : null;
    }
  },
  routes: [
    GoRoute(
      path: '/',
      builder: (context, _) => Scaffold(
        body: Center(child: Text(AppLocalizations.of(context).sessionLoading)),
      ),
    ),
    GoRoute(path: AppRoutes.signIn, builder: (_, _) => const SignInScreen()),
    GoRoute(
      path: AppRoutes.episodes,
      builder: (_, _) => const EpisodesScreen(),
    ),
    GoRoute(
      path: AppRoutes.settings,
      builder: (_, _) => const SettingsScreen(),
    ),
    GoRoute(
      path: AppRoutes.player,
      name: AppRoutes.player,
      builder: (_, state) {
        final id = state.pathParameters['id']!;
        return PlayerScreen(key: ValueKey(id), id: id);
      },
    ),
  ],
);
