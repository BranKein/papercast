import 'dart:async';
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:go_router/go_router.dart';
import 'package:papercast/app.dart';
import 'package:papercast/core/api/models.dart';
import 'package:papercast/features/player/presentation/player_screen.dart';
import 'package:papercast/shared/providers/core_providers.dart';

import 'support/episode_api.dart';

const _firstTitle = '동적 그래프에서 연결 요소를 추적하는 방법';
const _resumeTitle = '소규모 한국어 말뭉치의 문장 임베딩 평가';

Future<void> launch(WidgetTester tester, ProviderContainer container) =>
    tester.pumpWidget(
      UncontrolledProviderScope(
        container: container,
        child: const PapercastApp(),
      ),
    );

void main() {
  testWidgets('renders a skeleton, then a refreshable empty state', (
    tester,
  ) async {
    final (container, api, _) = await episodeFixture();
    final first = Completer<EpisodePage>();
    api.list = (_, _) => first.future;

    await launch(tester, container);
    await tester.pumpAndSettle();
    expect(find.bySemanticsLabel('에피소드를 불러오는 중이에요'), findsOneWidget);
    expect(find.byType(CircularProgressIndicator), findsNothing);
    first.complete(EpisodePage(items: [], nextCursor: null));
    await tester.pumpAndSettle();
    expect(find.text('아직 들을 에피소드가 없어요'), findsOneWidget);
    expect(find.text('Mac에서 만든 에피소드가 여기에 나타나요'), findsOneWidget);
    expect(find.text('이어 듣기'), findsNothing);

    api.list = null;
    await tester.drag(find.byType(CustomScrollView), const Offset(0, 370));
    await tester.pumpAndSettle();
    expect(find.text(_firstTitle), findsOneWidget);
    expect(api.requests, [(null, 20), (null, 20)]);
  });

  testWidgets('offline retry recovers, and a failed refresh keeps the rows', (
    tester,
  ) async {
    final (container, api, _) = await episodeFixture();
    Future<EpisodePage> offline(String? _, int? _) async =>
        throw const SocketException('Offline');
    api.list = offline;
    await launch(tester, container);
    await tester.pumpAndSettle();
    expect(find.text('에피소드를 불러오지 못했어요'), findsOneWidget);
    expect(find.text('인터넷 연결을 확인해 주세요'), findsOneWidget);

    api.list = null;
    await tester.tap(find.text('다시 시도'));
    await tester.pumpAndSettle();
    expect(find.text(_firstTitle), findsOneWidget);
    expect(find.text('인터넷 연결을 확인해 주세요'), findsNothing);

    api.list = offline;
    await tester.drag(find.byType(CustomScrollView), const Offset(0, 370));
    await tester.pumpAndSettle();
    expect(find.text('인터넷 연결을 확인해 주세요'), findsOneWidget);
    expect(find.text(_firstTitle), findsOneWidget);
  });

  testWidgets('additional-page error offers a retry using the same cursor', (
    tester,
  ) async {
    final (container, api, _) = await episodeFixture();
    api.list = (cursor, _) async {
      if (cursor != null) throw const SocketException('Offline');
      return api.fake.listEpisodes(limit: 1);
    };
    await launch(tester, container);
    await tester.pumpAndSettle();
    await tester.tap(find.text('더 보기'));
    await tester.pumpAndSettle();
    expect(find.text(_firstTitle), findsOneWidget);
    expect(find.text('다음 에피소드를 불러오지 못했어요'), findsOneWidget);

    api.list = null;
    await tester.tap(find.text('다시 시도'));
    await tester.pumpAndSettle();
    expect(find.text(_resumeTitle), findsOneWidget);
    expect(api.requests, [(null, 20), ('mock-01', 20), ('mock-01', 20)]);
  });

  testWidgets('list reads metadata and listening states and opens the player', (
    tester,
  ) async {
    final (container, api, _) = await episodeFixture();
    await api.fake.putProgress(
      'mock-01',
      testProgress(ListeningState.inProgress),
    );
    await api.fake.putProgress(
      'mock-02',
      testProgress(ListeningState.inProgress, day: 11),
    );
    await api.fake.putProgress(
      'mock-03',
      testProgress(ListeningState.finished),
    );
    tester.view.physicalSize = const Size(430, 1100);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.resetPhysicalSize);
    addTearDown(tester.view.resetDevicePixelRatio);

    await launch(tester, container);
    await tester.pumpAndSettle();
    expect(find.text('이어 듣기'), findsOneWidget);
    expect(find.text(_resumeTitle), findsNWidgets(2));
    expect(find.text('가져옴'), findsOneWidget);
    expect(find.text('듣는 중 12분'), findsNWidgets(3));
    expect(find.text('다 들음'), findsOneWidget);
    expect(find.text('안 들음'), findsOneWidget);
    final row = find.bySemanticsLabel(
      '$_firstTitle, 김서연, 박지호, 2025 · 정보과학회논문지 · 1분 미만, 듣는 중 12분',
    );
    expect(row, findsOneWidget);
    expect(tester.getSize(row).height, greaterThanOrEqualTo(44));

    await tester.tap(find.text(_resumeTitle).first);
    await tester.pumpAndSettle();
    final playerContext = tester.element(find.byType(PlayerScreen));
    expect(GoRouterState.of(playerContext).uri.path, '/player/mock-02');
    await api.fake.putProgress(
      'mock-02',
      testProgress(ListeningState.finished, day: 12),
    );
    container.read(routerProvider).pop();
    await tester.pumpAndSettle();
    expect(find.text(_resumeTitle), findsOneWidget);
    expect(find.text(_firstTitle), findsNWidgets(2));
    expect(api.requests, [(null, 20), (null, 20)]);
  });

  testWidgets('narrow dark layout allows large text without overflow', (
    tester,
  ) async {
    final (container, api, _) = await episodeFixture();
    await api.fake.putProgress(
      'mock-02',
      testProgress(ListeningState.inProgress),
    );
    tester.view.physicalSize = const Size(320, 640);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.resetPhysicalSize);
    addTearDown(tester.view.resetDevicePixelRatio);
    final dispatcher = tester.platformDispatcher;
    dispatcher.platformBrightnessTestValue = Brightness.dark;
    dispatcher.textScaleFactorTestValue = 3;
    addTearDown(dispatcher.clearPlatformBrightnessTestValue);
    addTearDown(dispatcher.clearTextScaleFactorTestValue);
    await launch(tester, container);
    await tester.pumpAndSettle();
    await tester.drag(find.byType(CustomScrollView), const Offset(0, -550));
    await tester.pumpAndSettle();
    expect(tester.takeException(), isNull);
  });
}
