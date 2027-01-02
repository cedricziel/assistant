import 'package:assistant_api/assistant_api.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:shared_preferences/shared_preferences.dart';

import '../connection/connection_provider.dart';
import '../contexts/providers/context_providers.dart';
import '../spaces/space_provider.dart';

/// SharedPreferences key that records a finished or skipped onboarding of the
/// context [contextId] on this device.
String onboardingDoneKey(String contextId) =>
    'assistant.onboardingDone.$contextId';

/// Whether the current user is done with onboarding: they have a persona of
/// their own, or they finished or skipped the screen on this device.
class OnboardingNotifier extends AsyncNotifier<bool> {
  @override
  Future<bool> build() async {
    final api = ref.watch(apiClientProvider);
    if (api == null) return true; // No connection — assume onboarded.

    try {
      final contextId = (await ref.watch(activeContextProvider.future))?.id;
      if (contextId != null) {
        final prefs = await SharedPreferences.getInstance();
        if (prefs.getBool(onboardingDoneKey(contextId)) ?? false) return true;
      }
      final response = await api.templates.onboardingStatus();
      return response.data?.hasPersona ?? true;
    } catch (_) {
      // If the endpoint isn't available, assume onboarded.
      return true;
    }
  }

  /// Ends onboarding, so the app does not open the screen again.
  Future<void> finish() async {
    state = const AsyncData(true);
    try {
      final contextId = (await ref.read(activeContextProvider.future))?.id;
      if (contextId == null) return;
      final prefs = await SharedPreferences.getInstance();
      await prefs.setBool(onboardingDoneKey(contextId), true);
    } catch (e, st) {
      debugPrint('OnboardingNotifier write failed: $e\n$st');
    }
  }
}

final onboardingStatusProvider =
    AsyncNotifierProvider<OnboardingNotifier, bool>(OnboardingNotifier.new);

/// Fetches available persona templates from the org catalog.
class TemplatesNotifier extends AsyncNotifier<List<TemplateResponse>> {
  @override
  Future<List<TemplateResponse>> build() async {
    final api = ref.watch(apiClientProvider);
    final selection = ref.watch(spaceSelectionProvider);
    if (api == null || selection.orgId == null) return [];

    try {
      final response = await api.templates.listTemplates(
        orgId: selection.orgId!,
      );
      return response.data?.toList() ?? [];
    } catch (_) {
      return [];
    }
  }
}

final templatesProvider =
    AsyncNotifierProvider<TemplatesNotifier, List<TemplateResponse>>(
      TemplatesNotifier.new,
    );

/// Convenience: true when user needs onboarding (no persona yet).
final needsOnboardingProvider = Provider<bool>((ref) {
  final status = ref.watch(onboardingStatusProvider);
  // While loading, don't block — assume no onboarding needed.
  return status.value == false;
});
