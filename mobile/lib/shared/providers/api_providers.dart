import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:http/http.dart' as http;

import '../../core/api/api_client.dart';
import '../../core/api/fake_api.dart';
import '../../core/api/http_api_client.dart';
import '../../core/auth/token_store.dart';
import '../../core/config.dart';
import '../../features/auth/application/session_controller.dart';

final tokenStoreProvider = Provider<TokenStore>(
  (ref) => useMock ? MemoryTokenStore() : const SecureTokenStore(),
);

final apiProvider = Provider<PapercastApi>((ref) {
  final tokenStore = ref.watch(tokenStoreProvider);
  if (useMock) return FakeApi(tokenStore: tokenStore);

  final client = http.Client();
  ref.onDispose(client.close);
  return HttpApiClient(
    baseUrl: apiBaseUrl,
    client: client,
    tokenStore: tokenStore,
    onSessionExpired: () {
      if (ref.mounted) ref.read(sessionControllerProvider.notifier).expire();
    },
  );
});
