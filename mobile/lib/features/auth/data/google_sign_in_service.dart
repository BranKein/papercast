import 'dart:io';

import 'package:flutter/services.dart';
import 'package:google_sign_in/google_sign_in.dart';

import '../../../core/config.dart';

abstract interface class GoogleIdTokenSource {
  Future<String?> signIn();
  Future<void> signOut();
}

final class GoogleSignInSource implements GoogleIdTokenSource {
  final _google = GoogleSignIn.instance;
  Future<void>? _initialization;

  Future<void> _initialize() {
    if (googleIosClientId.isEmpty) {
      throw StateError('PAPERCAST_GOOGLE_IOS_CLIENT_ID is required');
    }
    return _initialization ??= _google.initialize(clientId: googleIosClientId);
  }

  @override
  Future<String?> signIn() async {
    await _initialize();
    try {
      final account = await _google.authenticate(
        scopeHint: ['email', 'openid'],
      );
      final token = account.authentication.idToken;
      if (token == null || token.isEmpty) {
        throw StateError('Google did not return an ID token');
      }
      return token;
    } on GoogleSignInException catch (error) {
      if (error.code == GoogleSignInExceptionCode.canceled) return null;
      if (error.details case {
        'NSUnderlyingError': {'domain': 'NSURLErrorDomain'},
      }) {
        throw const SocketException('Google sign-in network error');
      }
      rethrow;
    } on PlatformException catch (error) {
      if (error.code.startsWith('NSURLErrorDomain:')) {
        throw const SocketException('Google sign-in network error');
      }
      rethrow;
    }
  }

  @override
  Future<void> signOut() async {
    await _initialize();
    await _google.signOut();
  }
}

final class FakeGoogleIdTokenSource implements GoogleIdTokenSource {
  const FakeGoogleIdTokenSource();

  @override
  Future<String?> signIn() async => 'mock-google-id-token';

  @override
  Future<void> signOut() async {}
}
