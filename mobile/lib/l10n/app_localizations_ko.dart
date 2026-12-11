// ignore: unused_import
import 'package:intl/intl.dart' as intl;

import 'app_localizations.dart';

// ignore_for_file: type=lint

/// The translations for Korean (`ko`).
class AppLocalizationsKo extends AppLocalizations {
  AppLocalizationsKo([String locale = 'ko']) : super(locale);

  @override
  String get appTitle => 'Papercast';

  @override
  String get signInDescription => '논문 팟캐스트를 휴대폰에서 들어요';

  @override
  String get signInWithGoogle => 'Google로 로그인';

  @override
  String get signInLoading => '로그인 중이에요';

  @override
  String get sessionLoading => '세션을 확인하는 중이에요';

  @override
  String get signInSessionExpired => '세션이 만료됐어요';

  @override
  String get signInInvitationDenied => '초대된 계정으로만 로그인할 수 있어요';

  @override
  String get signInConnectionError => '연결을 확인해 주세요';

  @override
  String get signInError => '로그인하지 못했어요. 다시 시도해 주세요';

  @override
  String get episodesTitle => '듣기';

  @override
  String get playerTitle => '재생';

  @override
  String get playerBack => '듣기로';

  @override
  String get playerLoading => '오디오를 불러오는 중이에요';

  @override
  String get playerConnecting => '서버에서 오디오 주소를 받는 중이에요';

  @override
  String get playerPreparing => '오디오를 준비하는 중이에요';

  @override
  String get playerBuffering => '버퍼링 중이에요';

  @override
  String playerBufferingPercent(int percent) {
    return '버퍼링 중이에요 $percent%';
  }

  @override
  String get playerError => '오디오를 불러오지 못했어요';

  @override
  String get playerPlay => '재생 시작';

  @override
  String get playerPause => '일시 정지';

  @override
  String get playerSkipBack => '15초 되감기';

  @override
  String get playerSkipForward => '15초 빨리 감기';

  @override
  String get playerSkipSeconds => '15';

  @override
  String get playerPosition => '재생 위치';

  @override
  String get playerSpeed => '재생 속도';

  @override
  String playerSpeedValue(String speed) {
    return '$speed배속';
  }

  @override
  String get playerSubtitles => '자막';

  @override
  String get playerSubtitlesUnavailable => '이 에피소드에는 자막이 없어요';

  @override
  String get episodesLoading => '에피소드를 불러오는 중이에요';

  @override
  String get episodesEmptyTitle => '아직 들을 에피소드가 없어요';

  @override
  String get episodesEmptyDescription => 'Mac에서 만든 에피소드가 여기에 나타나요';

  @override
  String get episodesError => '에피소드를 불러오지 못했어요';

  @override
  String get episodesMoreError => '다음 에피소드를 불러오지 못했어요';

  @override
  String get episodesOffline => '인터넷 연결을 확인해 주세요';

  @override
  String get episodesContinue => '이어 듣기';

  @override
  String get episodesLoadMore => '더 보기';

  @override
  String get episodesRetry => '다시 시도';

  @override
  String get episodeImported => '가져옴';

  @override
  String episodeOtherAuthors(String first, int count) {
    return '$first 외 $count명';
  }

  @override
  String durationMinutes(int minutes) {
    return '$minutes분';
  }

  @override
  String get durationUnderMinute => '1분 미만';

  @override
  String get listeningNotStarted => '안 들음';

  @override
  String get listeningUnderMinute => '듣는 중 1분 미만';

  @override
  String listeningMinutes(int minutes) {
    return '듣는 중 $minutes분';
  }

  @override
  String get listeningFinished => '다 들음';

  @override
  String get settingsTitle => '설정';

  @override
  String get settingsAccount => '계정';

  @override
  String get settingsProfileError => '계정 정보를 불러오지 못했어요';

  @override
  String get settingsServer => '서버 주소';

  @override
  String get settingsMockServer => '목 데이터';

  @override
  String get settingsServerUnset => '설정되지 않았어요';

  @override
  String get settingsSignOut => '로그아웃';

  @override
  String get settingsSignOutConfirm => '로그아웃할까요?';

  @override
  String get settingsSignOutLoading => '로그아웃 중이에요';

  @override
  String get settingsSignOutError => '로그아웃하지 못했어요. 다시 시도해 주세요';

  @override
  String get settingsCancel => '취소';
}
