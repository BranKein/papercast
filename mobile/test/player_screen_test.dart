import 'package:flutter/cupertino.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:http/testing.dart';
import 'package:papercast/app.dart';
import 'package:papercast/core/api/models.dart';
import 'package:papercast/features/player/application/player_controller.dart';
import 'package:papercast/shared/providers/core_providers.dart';

import 'support/player_fixture.dart';

const _id = PlayerFixture.id;
const _line = '두 번째 대사예요.';

void main() {
  late PlayerFixture fixture;
  late ProviderContainer container;
  late String timings;

  setUp(() async {
    fixture = await PlayerFixture.create();
    fixture.api.remoteSubtitles = true;
    timings =
        '{"version":1,"duration_s":24,"lines":['
        '{"start_s":0,"end_s":7.5},{"start_s":8,"end_s":24}]}';
    final client = MockClient((request) async {
      if (request.url.path == '/script.md') {
        return http.Response(
          '# Title\n**릴리**: 첫 번째 대사예요.\n**제임스**: $_line',
          200,
          headers: {'content-type': 'text/plain; charset=UTF-8'},
        );
      }
      return http.Response(
        timings,
        200,
        headers: {'content-type': 'application/json; charset=UTF-8'},
      );
    });
    addTearDown(client.close);
    container = fixture.container(client: client);
  });

  Future<void> launch(WidgetTester tester, [String id = _id]) async {
    await tester.pumpWidget(
      UncontrolledProviderScope(
        container: container,
        child: const PapercastApp(),
      ),
    );
    await tester.pumpAndSettle();
    container.read(routerProvider).go('/player/$id');
    await tester.pumpAndSettle();
  }

  testWidgets('play and pause toggle and the scrubber seeks', (tester) async {
    final semantics = tester.ensureSemantics();
    await launch(tester);
    final playPause = find.byKey(const ValueKey('player-play-pause'));
    expect(find.bySemanticsLabel('재생 시작'), findsOneWidget);

    await tester.tap(playPause);
    await tester.pump();
    // Right after the tap the buffering label shows until sound starts.
    expect(find.text('버퍼링 중이에요'), findsOneWidget);
    fixture.engine.tick(const Duration(milliseconds: 300));
    await tester.pumpAndSettle();
    expect(find.text('버퍼링 중이에요'), findsNothing);
    expect(fixture.engine.playing, isTrue);
    expect(find.bySemanticsLabel('일시 정지'), findsOneWidget);
    await tester.tap(playPause);
    await tester.pumpAndSettle();
    expect(fixture.engine.playing, isFalse);

    final slider = find.byType(CupertinoSlider);
    final rect = tester.getRect(slider);
    await tester.dragFrom(
      rect.centerLeft + const Offset(15, 0),
      Offset(rect.width * 0.55, 0),
    );
    await tester.pumpAndSettle();
    expect(fixture.engine.seeks.single.inSeconds, inInclusiveRange(11, 15));
    final scrubber = tester.getSemantics(
      find.byKey(const ValueKey('player-position')),
    );
    expect(scrubber.getSemanticsData().increasedValue, '0:24');
    expect(scrubber.getSemanticsData().decreasedValue, '0:00');
    expect(scrubber.label, '재생 위치');
    semantics.dispose();
  });

  testWidgets('tapping a subtitle seeks to its start and selects it', (
    tester,
  ) async {
    await launch(tester);

    expect(
      fixture.api.subtitleRequests,
      unorderedEquals(['script', 'timings']),
    );
    expect(find.text('릴리'), findsOneWidget);
    expect(find.text('제임스'), findsOneWidget);

    final line = find.text(_line);
    await tester.ensureVisible(line);
    await tester.tap(line);
    await tester.pumpAndSettle();
    expect(fixture.engine.seeks.single, const Duration(seconds: 8));
    expect(container.read(playerProvider(_id)).activeSubtitle, 1);
  });

  testWidgets('embedded dialogue loads without requesting the script', (
    tester,
  ) async {
    timings =
        '{"version":1,"duration_s":24,"lines":['
        '{"start_s":0,"end_s":24,"speaker":"릴리","text":"timings 대사"}]}';
    await launch(tester);
    expect(fixture.api.subtitleRequests, ['timings']);
    expect(find.text('timings 대사'), findsOneWidget);
    expect(container.read(playerProvider(_id)).failed, isFalse);
  });

  testWidgets('partial embedded dialogue hides subtitles and keeps audio', (
    tester,
  ) async {
    timings =
        '{"version":1,"duration_s":24,"lines":['
        '{"start_s":0,"end_s":7.5,"speaker":"릴리","text":"숨길 대사"},'
        '{"start_s":8,"end_s":24}]}';
    await launch(tester);
    expect(fixture.api.subtitleRequests, ['timings']);
    expect(container.read(playerProvider(_id)).subtitles, isEmpty);
    expect(find.text('숨길 대사'), findsNothing);
    await container.read(playerProvider(_id).notifier).play();
    fixture.engine.tick(const Duration(milliseconds: 400));
    await tester.pumpAndSettle();
    expect(fixture.engine.playing, isTrue);
    await container.read(playerProvider(_id).notifier).pause();
    await tester.pump(const Duration(seconds: 1));
    await tester.pumpAndSettle();
  });

  testWidgets('audio load errors show a retry that restores controls', (
    tester,
  ) async {
    var fail = true;
    fixture.api.audioResponse = () {
      if (fail) throw StateError('Offline');
      return AudioDownload(
        url: Uri.parse('asset:///assets/mock/sample.m4a'),
        expiresAt: fixture.now.add(const Duration(minutes: 15)),
        sha256: '',
        size: 0,
      );
    };
    await launch(tester);
    expect(find.text('오디오를 불러오지 못했어요'), findsOneWidget);

    fail = false;
    await tester.tap(find.text('다시 시도'));
    await tester.pumpAndSettle();
    expect(find.text('오디오를 불러오지 못했어요'), findsNothing);
    expect(find.byKey(const ValueKey('player-play-pause')), findsOneWidget);
  });

  testWidgets('a narrow dark player remains scrollable with large text', (
    tester,
  ) async {
    tester.view.physicalSize = const Size(320, 568);
    tester.view.devicePixelRatio = 1;
    tester.platformDispatcher.platformBrightnessTestValue = Brightness.dark;
    tester.platformDispatcher.textScaleFactorTestValue = 3;
    addTearDown(tester.view.resetPhysicalSize);
    addTearDown(tester.view.resetDevicePixelRatio);
    addTearDown(tester.platformDispatcher.clearPlatformBrightnessTestValue);
    addTearDown(tester.platformDispatcher.clearTextScaleFactorTestValue);

    await launch(tester, 'mock-04');
    final unavailable = find.text('이 에피소드에는 자막이 없어요');
    await tester.scrollUntilVisible(unavailable, 140);
    expect(unavailable, findsOneWidget);
    expect(tester.takeException(), isNull);
  });
}
