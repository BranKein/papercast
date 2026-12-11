import 'package:flutter/cupertino.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../../l10n/app_localizations.dart';
import '../../../shared/theme/papercast_colors.dart';
import '../../../shared/theme/papercast_metrics.dart';
import '../application/session_controller.dart';

class SignInScreen extends ConsumerWidget {
  const SignInScreen({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final session = ref.watch(sessionControllerProvider);
    final strings = AppLocalizations.of(context);
    final theme = Theme.of(context);
    final colors = theme.extension<PapercastColors>()!;
    final error = switch (session.error) {
      SessionError.invitationDenied => strings.signInInvitationDenied,
      SessionError.network => strings.signInConnectionError,
      SessionError.unexpected => strings.signInError,
      null => null,
    };

    return Scaffold(
      body: SafeArea(
        minimum: const EdgeInsets.all(PapercastSpacing.sp5),
        child: LayoutBuilder(
          builder: (context, constraints) => SingleChildScrollView(
            child: ConstrainedBox(
              constraints: BoxConstraints(minHeight: constraints.maxHeight),
              child: Center(
                child: ConstrainedBox(
                  constraints: const BoxConstraints(maxWidth: 360),
                  child: Column(
                    mainAxisSize: MainAxisSize.min,
                    crossAxisAlignment: CrossAxisAlignment.stretch,
                    children: [
                      Semantics(
                        header: true,
                        child: Text(
                          strings.appTitle,
                          style: theme.textTheme.headlineSmall,
                        ),
                      ),
                      const SizedBox(height: PapercastSpacing.sp2),
                      Text(
                        strings.signInDescription,
                        style: theme.textTheme.bodyLarge?.copyWith(
                          color: colors.text2,
                        ),
                      ),
                      const SizedBox(height: PapercastSpacing.sp5),
                      if (session.expired)
                        Padding(
                          padding: const EdgeInsets.only(
                            bottom: PapercastSpacing.sp3,
                          ),
                          child: Semantics(
                            liveRegion: true,
                            child: DecoratedBox(
                              decoration: BoxDecoration(
                                border: Border.all(color: colors.line),
                                borderRadius: const BorderRadius.all(
                                  Radius.circular(PapercastRadius.lg),
                                ),
                              ),
                              child: Padding(
                                padding: const EdgeInsets.all(
                                  PapercastSpacing.sp3,
                                ),
                                child: Text(strings.signInSessionExpired),
                              ),
                            ),
                          ),
                        ),
                      CupertinoButton(
                        minimumSize: const Size.square(
                          PapercastSpacing.minTouchTarget,
                        ),
                        borderRadius: const BorderRadius.all(
                          Radius.circular(PapercastRadius.lg),
                        ),
                        color: colors.accent,
                        disabledColor: colors.selection,
                        onPressed: session.isBusy
                            ? null
                            : ref
                                  .read(sessionControllerProvider.notifier)
                                  .signInWithGoogle,
                        child: Semantics(
                          liveRegion: session.isBusy,
                          child: Row(
                            mainAxisAlignment: MainAxisAlignment.center,
                            mainAxisSize: MainAxisSize.min,
                            children: [
                              if (session.isBusy) ...[
                                CupertinoActivityIndicator(color: colors.text),
                                const SizedBox(width: PapercastSpacing.sp2),
                              ],
                              Text(
                                session.isBusy
                                    ? strings.signInLoading
                                    : strings.signInWithGoogle,
                                textAlign: TextAlign.center,
                                style: theme.textTheme.titleMedium?.copyWith(
                                  color: session.isBusy
                                      ? colors.text
                                      : colors.accentInk,
                                ),
                              ),
                            ],
                          ),
                        ),
                      ),
                      if (error != null)
                        Padding(
                          padding: const EdgeInsets.only(
                            top: PapercastSpacing.sp3,
                          ),
                          child: Semantics(
                            liveRegion: true,
                            child: Text(
                              error,
                              style: theme.textTheme.bodyMedium?.copyWith(
                                color: colors.fail,
                              ),
                            ),
                          ),
                        ),
                    ],
                  ),
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }
}
