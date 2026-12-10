import 'package:go_router/go_router.dart';

import '../../features/auth/presentation/sign_in_screen.dart';
import '../../features/episodes/presentation/episodes_screen.dart';
import '../../features/player/presentation/player_screen.dart';

abstract final class AppRoutes {
  static const signIn = '/sign-in';
  static const episodes = '/episodes';
  static const player = '/player/:id';
}

GoRouter buildRouter({String initialLocation = '/'}) => GoRouter(
  initialLocation: initialLocation,
  routes: [
    GoRoute(path: '/', redirect: (_, _) => AppRoutes.signIn),
    GoRoute(path: AppRoutes.signIn, builder: (_, _) => const SignInScreen()),
    GoRoute(
      path: AppRoutes.episodes,
      builder: (_, _) => const EpisodesScreen(),
    ),
    GoRoute(path: AppRoutes.player, builder: (_, _) => const PlayerScreen()),
  ],
);
