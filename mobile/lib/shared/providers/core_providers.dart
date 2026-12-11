import 'package:flutter/foundation.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';

import '../../features/auth/application/session_controller.dart';
import '../router/app_router.dart';

final routerProvider = Provider<GoRouter>((ref) {
  final statusProvider = sessionControllerProvider.select(
    (state) => state.status,
  );
  final session = ValueNotifier(ref.read(statusProvider));
  ref.listen(statusProvider, (_, status) => session.value = status);
  final router = buildRouter(session: session);
  ref.onDispose(() {
    router.dispose();
    session.dispose();
  });
  return router;
});
