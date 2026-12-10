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
  String get episodesTitle => '에피소드';

  @override
  String get playerTitle => '재생';
}
