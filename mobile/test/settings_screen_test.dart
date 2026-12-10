import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:papercast/app.dart';
import 'package:papercast/core/api/models.dart';
import 'package:papercast/core/config.dart';
import 'package:papercast/features/auth/application/session_controller.dart';
import 'package:papercast/features/settings/presentation/settings_screen.dart';
import 'package:papercast/shared/providers/core_providers.dart';

import 'support/episode_api.dart';

void main() {
  testWidgets('settings shows profile and confirms sign-out', (tester) async {
    final (container, api, store) = await episodeFixture();
    api.profile = UserProfile(
      userId: 'listener',
      email: 'listener@example.invalid',
      name: '김서연',
      createdAt: DateTime.utc(2026),
      status: UserStatus.active,
    );
    await tester.pumpWidget(
      UncontrolledProviderScope(
        container: container,
        child: const PapercastApp(),
      ),
    );
    await tester.pumpAndSettle();
    await tester.tap(find.bySemanticsLabel('설정'));
    await tester.pumpAndSettle();
    expect(find.byType(SettingsScreen), findsOneWidget);
    expect(find.text('김서연'), findsOneWidget);
    expect(find.text('listener@example.invalid'), findsOneWidget);
    final host = Uri.tryParse(apiBaseUrl)?.host ?? '';
    expect(
      find.text(
        useMock
            ? '목 데이터'
            : host.isEmpty
            ? '설정되지 않았어요'
            : host,
      ),
      findsOneWidget,
    );

    await tester.tap(find.text('로그아웃'));
    await tester.pumpAndSettle();
    expect(find.text('로그아웃할까요?'), findsOneWidget);
    await tester.tap(find.text('취소'));
    await tester.pumpAndSettle();
    expect(await store.read(), isNotNull);

    await tester.tap(find.text('로그아웃'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('로그아웃').last);
    await tester.pumpAndSettle();
    expect(await store.read(), isNull);
    expect(
      container.read(sessionControllerProvider).status,
      SessionStatus.signedOut,
    );
    final router = container.read(routerProvider);
    expect(router.routeInformationProvider.value.uri.path, '/sign-in');
    expect(find.text('Google로 로그인'), findsOneWidget);
  });
}
