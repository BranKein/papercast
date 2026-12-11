import 'dart:convert';

import 'package:flutter_secure_storage/flutter_secure_storage.dart';

import '../api/models.dart';

abstract interface class TokenStore {
  Future<UserTokens?> read();
  Future<void> write(UserTokens tokens);
  Future<void> clear();
}

final class SecureTokenStore implements TokenStore {
  const SecureTokenStore();

  static const _key = 'papercast_user_tokens';
  static const _storage = FlutterSecureStorage(
    iOptions: IOSOptions(
      accessibility: KeychainAccessibility.first_unlock_this_device,
      synchronizable: false,
    ),
  );

  @override
  Future<UserTokens?> read() async {
    final value = await _storage.read(key: _key);
    return value == null
        ? null
        : UserTokens.fromJson(jsonDecode(value) as JsonObject);
  }

  @override
  Future<void> write(UserTokens tokens) =>
      _storage.write(key: _key, value: jsonEncode(tokens.toJson()));

  @override
  Future<void> clear() => _storage.delete(key: _key);
}

final class MemoryTokenStore implements TokenStore {
  MemoryTokenStore([this._tokens]);

  UserTokens? _tokens;

  @override
  Future<UserTokens?> read() async => _tokens;

  @override
  Future<void> write(UserTokens tokens) async => _tokens = tokens;

  @override
  Future<void> clear() async => _tokens = null;
}
