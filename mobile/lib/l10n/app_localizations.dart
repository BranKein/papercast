import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_localizations/flutter_localizations.dart';
import 'package:intl/intl.dart' as intl;

import 'app_localizations_ko.dart';

// ignore_for_file: type=lint

/// Callers can lookup localized strings with an instance of AppLocalizations
/// returned by `AppLocalizations.of(context)`.
///
/// Applications need to include `AppLocalizations.delegate()` in their app's
/// `localizationDelegates` list, and the locales they support in the app's
/// `supportedLocales` list. For example:
///
/// ```dart
/// import 'l10n/app_localizations.dart';
///
/// return MaterialApp(
///   localizationsDelegates: AppLocalizations.localizationsDelegates,
///   supportedLocales: AppLocalizations.supportedLocales,
///   home: MyApplicationHome(),
/// );
/// ```
///
/// ## Update pubspec.yaml
///
/// Please make sure to update your pubspec.yaml to include the following
/// packages:
///
/// ```yaml
/// dependencies:
///   # Internationalization support.
///   flutter_localizations:
///     sdk: flutter
///   intl: any # Use the pinned version from flutter_localizations
///
///   # Rest of dependencies
/// ```
///
/// ## iOS Applications
///
/// iOS applications define key application metadata, including supported
/// locales, in an Info.plist file that is built into the application bundle.
/// To configure the locales supported by your app, you’ll need to edit this
/// file.
///
/// First, open your project’s ios/Runner.xcworkspace Xcode workspace file.
/// Then, in the Project Navigator, open the Info.plist file under the Runner
/// project’s Runner folder.
///
/// Next, select the Information Property List item, select Add Item from the
/// Editor menu, then select Localizations from the pop-up menu.
///
/// Select and expand the newly-created Localizations item then, for each
/// locale your application supports, add a new item and select the locale
/// you wish to add from the pop-up menu in the Value field. This list should
/// be consistent with the languages listed in the AppLocalizations.supportedLocales
/// property.
abstract class AppLocalizations {
  AppLocalizations(String locale)
    : localeName = intl.Intl.canonicalizedLocale(locale.toString());

  final String localeName;

  static AppLocalizations of(BuildContext context) {
    return Localizations.of<AppLocalizations>(context, AppLocalizations)!;
  }

  static const LocalizationsDelegate<AppLocalizations> delegate =
      _AppLocalizationsDelegate();

  /// A list of this localizations delegate along with the default localizations
  /// delegates.
  ///
  /// Returns a list of localizations delegates containing this delegate along with
  /// GlobalMaterialLocalizations.delegate, GlobalCupertinoLocalizations.delegate,
  /// and GlobalWidgetsLocalizations.delegate.
  ///
  /// Additional delegates can be added by appending to this list in
  /// MaterialApp. This list does not have to be used at all if a custom list
  /// of delegates is preferred or required.
  static const List<LocalizationsDelegate<dynamic>> localizationsDelegates =
      <LocalizationsDelegate<dynamic>>[
        delegate,
        GlobalMaterialLocalizations.delegate,
        GlobalCupertinoLocalizations.delegate,
        GlobalWidgetsLocalizations.delegate,
      ];

  /// A list of this localizations delegate's supported locales.
  static const List<Locale> supportedLocales = <Locale>[Locale('ko')];

  /// No description provided for @appTitle.
  ///
  /// In ko, this message translates to:
  /// **'Papercast'**
  String get appTitle;

  /// No description provided for @signInDescription.
  ///
  /// In ko, this message translates to:
  /// **'논문 팟캐스트를 휴대폰에서 들어요'**
  String get signInDescription;

  /// No description provided for @signInWithGoogle.
  ///
  /// In ko, this message translates to:
  /// **'Google로 로그인'**
  String get signInWithGoogle;

  /// No description provided for @signInLoading.
  ///
  /// In ko, this message translates to:
  /// **'로그인 중이에요'**
  String get signInLoading;

  /// No description provided for @sessionLoading.
  ///
  /// In ko, this message translates to:
  /// **'세션을 확인하는 중이에요'**
  String get sessionLoading;

  /// No description provided for @signInSessionExpired.
  ///
  /// In ko, this message translates to:
  /// **'세션이 만료됐어요'**
  String get signInSessionExpired;

  /// No description provided for @signInInvitationDenied.
  ///
  /// In ko, this message translates to:
  /// **'초대된 계정으로만 로그인할 수 있어요'**
  String get signInInvitationDenied;

  /// No description provided for @signInConnectionError.
  ///
  /// In ko, this message translates to:
  /// **'연결을 확인해 주세요'**
  String get signInConnectionError;

  /// No description provided for @signInError.
  ///
  /// In ko, this message translates to:
  /// **'로그인하지 못했어요. 다시 시도해 주세요'**
  String get signInError;

  /// No description provided for @episodesTitle.
  ///
  /// In ko, this message translates to:
  /// **'듣기'**
  String get episodesTitle;

  /// No description provided for @playerTitle.
  ///
  /// In ko, this message translates to:
  /// **'재생'**
  String get playerTitle;

  /// No description provided for @playerBack.
  ///
  /// In ko, this message translates to:
  /// **'듣기로'**
  String get playerBack;

  /// No description provided for @playerLoading.
  ///
  /// In ko, this message translates to:
  /// **'오디오를 불러오는 중이에요'**
  String get playerLoading;

  /// No description provided for @playerConnecting.
  ///
  /// In ko, this message translates to:
  /// **'서버에서 오디오 주소를 받는 중이에요'**
  String get playerConnecting;

  /// No description provided for @playerPreparing.
  ///
  /// In ko, this message translates to:
  /// **'오디오를 준비하는 중이에요'**
  String get playerPreparing;

  /// No description provided for @playerBuffering.
  ///
  /// In ko, this message translates to:
  /// **'버퍼링 중이에요'**
  String get playerBuffering;

  /// No description provided for @playerBufferingPercent.
  ///
  /// In ko, this message translates to:
  /// **'버퍼링 중이에요 {percent}%'**
  String playerBufferingPercent(int percent);

  /// No description provided for @playerError.
  ///
  /// In ko, this message translates to:
  /// **'오디오를 불러오지 못했어요'**
  String get playerError;

  /// No description provided for @playerPlay.
  ///
  /// In ko, this message translates to:
  /// **'재생 시작'**
  String get playerPlay;

  /// No description provided for @playerPause.
  ///
  /// In ko, this message translates to:
  /// **'일시 정지'**
  String get playerPause;

  /// No description provided for @playerSkipBack.
  ///
  /// In ko, this message translates to:
  /// **'15초 되감기'**
  String get playerSkipBack;

  /// No description provided for @playerSkipForward.
  ///
  /// In ko, this message translates to:
  /// **'15초 빨리 감기'**
  String get playerSkipForward;

  /// No description provided for @playerSkipSeconds.
  ///
  /// In ko, this message translates to:
  /// **'15'**
  String get playerSkipSeconds;

  /// No description provided for @playerPosition.
  ///
  /// In ko, this message translates to:
  /// **'재생 위치'**
  String get playerPosition;

  /// No description provided for @playerSpeed.
  ///
  /// In ko, this message translates to:
  /// **'재생 속도'**
  String get playerSpeed;

  /// No description provided for @playerSpeedValue.
  ///
  /// In ko, this message translates to:
  /// **'{speed}배속'**
  String playerSpeedValue(String speed);

  /// No description provided for @playerSubtitles.
  ///
  /// In ko, this message translates to:
  /// **'자막'**
  String get playerSubtitles;

  /// No description provided for @playerSubtitlesUnavailable.
  ///
  /// In ko, this message translates to:
  /// **'이 에피소드에는 자막이 없어요'**
  String get playerSubtitlesUnavailable;

  /// No description provided for @episodesLoading.
  ///
  /// In ko, this message translates to:
  /// **'에피소드를 불러오는 중이에요'**
  String get episodesLoading;

  /// No description provided for @episodesEmptyTitle.
  ///
  /// In ko, this message translates to:
  /// **'아직 들을 에피소드가 없어요'**
  String get episodesEmptyTitle;

  /// No description provided for @episodesEmptyDescription.
  ///
  /// In ko, this message translates to:
  /// **'Mac에서 만든 에피소드가 여기에 나타나요'**
  String get episodesEmptyDescription;

  /// No description provided for @episodesError.
  ///
  /// In ko, this message translates to:
  /// **'에피소드를 불러오지 못했어요'**
  String get episodesError;

  /// No description provided for @episodesMoreError.
  ///
  /// In ko, this message translates to:
  /// **'다음 에피소드를 불러오지 못했어요'**
  String get episodesMoreError;

  /// No description provided for @episodesOffline.
  ///
  /// In ko, this message translates to:
  /// **'인터넷 연결을 확인해 주세요'**
  String get episodesOffline;

  /// No description provided for @episodesContinue.
  ///
  /// In ko, this message translates to:
  /// **'이어 듣기'**
  String get episodesContinue;

  /// No description provided for @episodesLoadMore.
  ///
  /// In ko, this message translates to:
  /// **'더 보기'**
  String get episodesLoadMore;

  /// No description provided for @episodesRetry.
  ///
  /// In ko, this message translates to:
  /// **'다시 시도'**
  String get episodesRetry;

  /// No description provided for @episodeImported.
  ///
  /// In ko, this message translates to:
  /// **'가져옴'**
  String get episodeImported;

  /// No description provided for @episodeOtherAuthors.
  ///
  /// In ko, this message translates to:
  /// **'{first} 외 {count}명'**
  String episodeOtherAuthors(String first, int count);

  /// No description provided for @durationMinutes.
  ///
  /// In ko, this message translates to:
  /// **'{minutes}분'**
  String durationMinutes(int minutes);

  /// No description provided for @durationUnderMinute.
  ///
  /// In ko, this message translates to:
  /// **'1분 미만'**
  String get durationUnderMinute;

  /// No description provided for @listeningNotStarted.
  ///
  /// In ko, this message translates to:
  /// **'안 들음'**
  String get listeningNotStarted;

  /// No description provided for @listeningUnderMinute.
  ///
  /// In ko, this message translates to:
  /// **'듣는 중 1분 미만'**
  String get listeningUnderMinute;

  /// No description provided for @listeningMinutes.
  ///
  /// In ko, this message translates to:
  /// **'듣는 중 {minutes}분'**
  String listeningMinutes(int minutes);

  /// No description provided for @listeningFinished.
  ///
  /// In ko, this message translates to:
  /// **'다 들음'**
  String get listeningFinished;

  /// No description provided for @settingsTitle.
  ///
  /// In ko, this message translates to:
  /// **'설정'**
  String get settingsTitle;

  /// No description provided for @settingsAccount.
  ///
  /// In ko, this message translates to:
  /// **'계정'**
  String get settingsAccount;

  /// No description provided for @settingsProfileError.
  ///
  /// In ko, this message translates to:
  /// **'계정 정보를 불러오지 못했어요'**
  String get settingsProfileError;

  /// No description provided for @settingsServer.
  ///
  /// In ko, this message translates to:
  /// **'서버 주소'**
  String get settingsServer;

  /// No description provided for @settingsMockServer.
  ///
  /// In ko, this message translates to:
  /// **'목 데이터'**
  String get settingsMockServer;

  /// No description provided for @settingsServerUnset.
  ///
  /// In ko, this message translates to:
  /// **'설정되지 않았어요'**
  String get settingsServerUnset;

  /// No description provided for @settingsSignOut.
  ///
  /// In ko, this message translates to:
  /// **'로그아웃'**
  String get settingsSignOut;

  /// No description provided for @settingsSignOutConfirm.
  ///
  /// In ko, this message translates to:
  /// **'로그아웃할까요?'**
  String get settingsSignOutConfirm;

  /// No description provided for @settingsSignOutLoading.
  ///
  /// In ko, this message translates to:
  /// **'로그아웃 중이에요'**
  String get settingsSignOutLoading;

  /// No description provided for @settingsSignOutError.
  ///
  /// In ko, this message translates to:
  /// **'로그아웃하지 못했어요. 다시 시도해 주세요'**
  String get settingsSignOutError;

  /// No description provided for @settingsCancel.
  ///
  /// In ko, this message translates to:
  /// **'취소'**
  String get settingsCancel;
}

class _AppLocalizationsDelegate
    extends LocalizationsDelegate<AppLocalizations> {
  const _AppLocalizationsDelegate();

  @override
  Future<AppLocalizations> load(Locale locale) {
    return SynchronousFuture<AppLocalizations>(lookupAppLocalizations(locale));
  }

  @override
  bool isSupported(Locale locale) =>
      <String>['ko'].contains(locale.languageCode);

  @override
  bool shouldReload(_AppLocalizationsDelegate old) => false;
}

AppLocalizations lookupAppLocalizations(Locale locale) {
  // Lookup logic when only language code is specified.
  switch (locale.languageCode) {
    case 'ko':
      return AppLocalizationsKo();
  }

  throw FlutterError(
    'AppLocalizations.delegate failed to load unsupported locale "$locale". This is likely '
    'an issue with the localizations generation tool. Please file an issue '
    'on GitHub with a reproducible sample app and the gen-l10n configuration '
    'that was used.',
  );
}
