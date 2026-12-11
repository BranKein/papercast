import 'package:flutter/cupertino.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';

import '../../../core/api/models.dart';
import '../../../core/config.dart';
import '../../../l10n/app_localizations.dart';
import '../../../shared/providers/api_providers.dart';
import '../../../shared/router/app_router.dart';
import '../../../shared/theme/papercast_colors.dart';
import '../../../shared/theme/papercast_metrics.dart';
import '../../auth/application/session_controller.dart';

final _profileProvider = FutureProvider.autoDispose<UserProfile?>((ref) {
  final (status, profile) = ref.watch(
    sessionControllerProvider.select(
      (session) => (session.status, session.profile),
    ),
  );
  if (status != SessionStatus.signedIn) return null;
  return profile ?? ref.watch(apiProvider).getProfile();
}, retry: (_, _) => null);

class SettingsScreen extends ConsumerWidget {
  const SettingsScreen({super.key});

  Future<void> _confirmSignOut(BuildContext context, WidgetRef ref) async {
    final strings = AppLocalizations.of(context);
    final confirmed = await showCupertinoDialog<bool>(
      context: context,
      builder: (context) => CupertinoAlertDialog(
        title: Text(strings.settingsSignOutConfirm),
        actions: [
          CupertinoDialogAction(
            onPressed: () => Navigator.of(context).pop(false),
            child: Text(strings.settingsCancel),
          ),
          CupertinoDialogAction(
            isDestructiveAction: true,
            onPressed: () => Navigator.of(context).pop(true),
            child: Text(strings.settingsSignOut),
          ),
        ],
      ),
    );
    if (confirmed == true && context.mounted) {
      await ref.read(sessionControllerProvider.notifier).signOut();
    }
  }

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final strings = AppLocalizations.of(context);
    final theme = Theme.of(context);
    final colors = theme.extension<PapercastColors>()!;
    final session = ref.watch(sessionControllerProvider);
    final profileResult = ref.watch(_profileProvider);
    final profile = profileResult.value;
    final name = profile?.name;
    final host = Uri.tryParse(apiBaseUrl)?.host ?? '';
    final server = useMock
        ? strings.settingsMockServer
        : host.isEmpty
        ? strings.settingsServerUnset
        : host;
    final secondary = theme.textTheme.bodyMedium?.copyWith(color: colors.text2);

    return CupertinoPageScaffold(
      backgroundColor: colors.bg,
      navigationBar: CupertinoNavigationBar(
        backgroundColor: colors.bg,
        leading: CupertinoButton(
          padding: EdgeInsets.zero,
          minimumSize: const Size.square(PapercastSpacing.minTouchTarget),
          onPressed: () {
            if (context.canPop()) {
              context.pop();
            } else {
              context.go(AppRoutes.episodes);
            }
          },
          child: Icon(
            Icons.arrow_back_ios_new,
            color: colors.accent,
            semanticLabel: strings.episodesTitle,
          ),
        ),
        middle: Text(strings.settingsTitle),
      ),
      child: SafeArea(
        child: ListView(
          padding: const EdgeInsets.all(PapercastSpacing.sp5),
          children: [
            Semantics(
              header: true,
              child: Text(
                strings.settingsAccount,
                style: theme.textTheme.titleLarge,
              ),
            ),
            const SizedBox(height: PapercastSpacing.sp2),
            if (name != null && name.isNotEmpty)
              Text(name, style: theme.textTheme.bodyLarge),
            if (profile != null)
              Text(profile.email, style: secondary)
            else if (profileResult.hasError)
              Text(strings.settingsProfileError, style: secondary)
            else if (profileResult.isLoading)
              Text(strings.sessionLoading, style: secondary),
            const SizedBox(height: PapercastSpacing.sp5),
            Divider(color: colors.line),
            const SizedBox(height: PapercastSpacing.sp3),
            Semantics(
              header: true,
              child: Text(
                strings.settingsServer,
                style: theme.textTheme.titleLarge,
              ),
            ),
            const SizedBox(height: PapercastSpacing.sp2),
            Text(server, style: secondary),
            const SizedBox(height: PapercastSpacing.sp5),
            Divider(color: colors.line),
            CupertinoButton(
              alignment: Alignment.centerLeft,
              padding: EdgeInsets.zero,
              minimumSize: const Size.square(PapercastSpacing.minTouchTarget),
              onPressed: session.isBusy
                  ? null
                  : () => _confirmSignOut(context, ref),
              child: Text(
                session.isBusy
                    ? strings.settingsSignOutLoading
                    : strings.settingsSignOut,
                style: theme.textTheme.bodyLarge?.copyWith(color: colors.fail),
              ),
            ),
            if (session.error != null)
              Semantics(
                liveRegion: true,
                child: Text(
                  strings.settingsSignOutError,
                  style: secondary?.copyWith(color: colors.fail),
                ),
              ),
          ],
        ),
      ),
    );
  }
}
