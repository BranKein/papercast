import 'dart:async';
import 'dart:io';

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:http/http.dart' as http;

import '../../../core/api/api_client.dart';
import '../../../core/api/models.dart';
import '../../../core/config.dart';
import '../../../shared/providers/api_providers.dart';
import '../data/google_sign_in_service.dart';

enum SessionStatus { unknown, signedOut, signedIn }

enum SessionError { invitationDenied, network, unexpected }

final class SessionState {
  const SessionState.unknown()
    : status = SessionStatus.unknown,
      profile = null,
      isBusy = false,
      expired = false,
      error = null;

  const SessionState.signedOut({
    this.isBusy = false,
    this.expired = false,
    this.error,
  }) : status = SessionStatus.signedOut,
       profile = null;

  const SessionState.signedIn({this.profile, this.isBusy = false, this.error})
    : status = SessionStatus.signedIn,
      expired = false;

  final SessionStatus status;
  final UserProfile? profile;
  final bool isBusy;
  final bool expired;
  final SessionError? error;
}

final googleIdTokenSourceProvider = Provider<GoogleIdTokenSource>(
  (ref) => useMock ? const FakeGoogleIdTokenSource() : GoogleSignInSource(),
);

final sessionControllerProvider =
    NotifierProvider<SessionController, SessionState>(SessionController.new);

final class SessionController extends Notifier<SessionState> {
  @override
  SessionState build() {
    unawaited(_bootstrap());
    return const SessionState.unknown();
  }

  Future<void> _bootstrap() async {
    SessionState restored;
    try {
      final tokens = await ref.read(tokenStoreProvider).read();
      if (!ref.mounted) return;
      restored = tokens == null
          ? const SessionState.signedOut()
          : await _restoreProfile();
    } catch (_) {
      restored = const SessionState.signedOut(error: SessionError.unexpected);
    }
    if (ref.mounted) state = restored;
  }

  Future<SessionState> _restoreProfile() async {
    final store = ref.read(tokenStoreProvider);
    try {
      final profile = await ref.read(apiProvider).getProfile();
      return SessionState.signedIn(profile: profile);
    } on SessionExpired {
      await store.clear();
      return const SessionState.signedOut(expired: true);
    } on Exception {
      // A saved session remains usable when the profile request fails.
      return const SessionState.signedIn();
    }
  }

  Future<void> signInWithGoogle() async {
    if (state.status != SessionStatus.signedOut || state.isBusy) return;
    final expired = state.expired;
    final api = ref.read(apiProvider);
    final google = ref.read(googleIdTokenSourceProvider);
    state = SessionState.signedOut(isBusy: true, expired: expired);

    SessionState result;
    try {
      final token = await google.signIn();
      if (!ref.mounted) return;
      if (token == null) {
        result = SessionState.signedOut(expired: expired);
      } else {
        await api.signInWithGoogle(token);
        if (!ref.mounted) return;
        result = await _restoreProfile();
      }
    } catch (error) {
      result = SessionState.signedOut(
        expired: expired,
        error: switch (error) {
          ApiException(
            status: 403,
            code: 'not_invited' || 'sign_in_forbidden',
          ) =>
            SessionError.invitationDenied,
          http.ClientException() ||
          SocketException() ||
          TimeoutException() => SessionError.network,
          _ => SessionError.unexpected,
        },
      );
    }
    if (ref.mounted) state = result;
  }

  Future<void> signOut() async {
    if (state.status != SessionStatus.signedIn || state.isBusy) return;
    final profile = state.profile;
    final api = ref.read(apiProvider);
    final store = ref.read(tokenStoreProvider);
    final google = ref.read(googleIdTokenSourceProvider);
    state = SessionState.signedIn(profile: profile, isBusy: true);
    try {
      await api.logout();
    } catch (_) {
      // Local sign-out must work offline.
    }

    var result = const SessionState.signedOut();
    try {
      await store.clear();
    } catch (_) {
      result = SessionState.signedIn(
        profile: profile,
        error: SessionError.unexpected,
      );
    }
    try {
      await google.signOut();
    } catch (_) {
      // The Papercast session has already been cleared.
    }
    if (ref.mounted) state = result;
  }

  void expire() {
    if (state.status == SessionStatus.signedIn && !state.isBusy) {
      state = const SessionState.signedOut(expired: true);
    }
  }
}
