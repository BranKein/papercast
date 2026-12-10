import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:papercast/app.dart';
import 'package:papercast/shared/providers/core_providers.dart';

void main() {
  testWidgets('starts on the Korean sign-in placeholder', (tester) async {
    await tester.pumpWidget(const ProviderScope(child: PapercastApp()));
    await tester.pumpAndSettle();

    expect(find.text('로그인'), findsOneWidget);
  });

  testWidgets('renders listen-only routes and redirects the root', (
    tester,
  ) async {
    final container = ProviderContainer();
    addTearDown(container.dispose);
    final router = container.read(routerProvider);

    await tester.pumpWidget(
      UncontrolledProviderScope(
        container: container,
        child: const PapercastApp(),
      ),
    );
    await tester.pumpAndSettle();

    router.go('/episodes');
    await tester.pumpAndSettle();
    expect(find.text('에피소드'), findsOneWidget);

    router.go('/player/episode-123');
    await tester.pumpAndSettle();
    expect(find.text('재생'), findsOneWidget);

    router.go('/');
    await tester.pumpAndSettle();
    expect(router.routeInformationProvider.value.uri.path, '/sign-in');
    expect(find.text('로그인'), findsOneWidget);
  });
}
