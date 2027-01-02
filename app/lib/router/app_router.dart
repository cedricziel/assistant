import 'package:flutter/foundation.dart';
import 'package:flutter/widgets.dart' show FadeTransition;
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';

import '../features/account/account_screen.dart';
import '../features/agents/agent_detail_screen.dart';
import '../features/agents/agents_screen.dart';
import '../features/admin/admin_screen.dart';
import '../features/api_keys/api_keys_screen.dart';
import '../features/chat/chat_screen.dart';
import '../features/connection/connection_screen.dart';
import '../features/contexts/models/context_model.dart';
import '../features/contexts/providers/context_providers.dart';
import '../features/contexts/screens/context_switcher_screen.dart';
import '../features/auth/browser_sign_in.dart';
import '../features/login/login_callback_screen.dart';
import '../features/login/login_screen.dart';
import '../features/onboarding/onboarding_provider.dart';
import '../features/onboarding/onboarding_screen.dart';
import '../features/spaces/space_selector_screen.dart';
import '../features/personas/persona_create_screen.dart';
import '../features/personas/persona_detail_screen.dart';
import '../features/personas/persona_file_editor_screen.dart';
import '../features/personas/persona_starters_editor_screen.dart';
import '../features/personas/personas_screen.dart';
import '../features/settings/settings_screen.dart';
import '../features/integrations/catalog_browser_screen.dart';
import '../features/integrations/connections_screen.dart';
import '../features/integrations/org_integrations_screen.dart';
import '../features/integrations/space_integrations_screen.dart';
import '../features/skills/skill_create_edit_screen.dart';
import '../features/skills/skill_detail_screen.dart';
import '../features/skills/skills_screen.dart';
import '../features/webhooks/webhook_detail_screen.dart';
import '../features/webhooks/webhooks_screen.dart';
import '../features/workflows/workflow_detail_screen.dart';
import '../features/workflows/workflow_editor_screen.dart';
import '../features/workflows/workflow_run_detail_screen.dart';
import '../features/workflows/workflows_screen.dart';
import '../shared/loading_screen.dart';
import '../shared/nav_shell.dart';

/// Named route constants.
class AppRoutes {
  static const loading = '/loading';
  static const login = '/login';
  static const loginCallback = browserSignInCallbackPath;
  static const setup = '/setup';
  static const contexts = '/contexts';
  static const chat = '/chat';
  static const skills = '/skills';
  static const personas = '/personas';
  static const workflows = '/workflows';
  static const webhooks = '/webhooks';
  static const agents = '/agents';
  static const settings = '/settings';
  static const settingsAccount = '/settings/account';
  static const connections = '/settings/account/connections';
  static const integrations = '/integrations';
  static const admin = '/admin';
  static const adminIntegrations = '/admin/integrations';
  static const adminSpaceIntegrations = '/admin/spaces/:spaceId/integrations';

  /// The integrations page of one space.
  static String adminSpaceIntegrationsFor(String spaceId) =>
      '/admin/spaces/$spaceId/integrations';
  static const apiKeys = '/api-keys';
  static const spaceSelector = '/spaces';
  static const onboarding = '/onboarding';
}

/// Provider that creates a single [GoRouter] instance for the application
/// lifetime. Creating this as a [Provider] ensures the router is not
/// re-instantiated on every widget rebuild, which would lose navigation state.
final routerProvider = Provider<GoRouter>((ref) {
  final notifier = _RouterRefreshNotifier(ref);
  ref.onDispose(notifier.dispose);

  // Stores the intended deep-link destination while activeContextProvider is
  // still loading.  Closure-scoped to avoid triggering provider state changes
  // inside the synchronous redirect callback.
  String? pendingRedirect;

  return GoRouter(
    initialLocation: AppRoutes.chat,
    refreshListenable: notifier,
    redirect: (context, state) {
      final activeContextAsync = ref.read(activeContextProvider);
      final matchedPath = state.fullPath;
      final requestedUri = state.uri.toString();
      final onLoading = matchedPath == AppRoutes.loading;

      // While the context is still loading from storage, show the loading
      // scaffold — the router will re-evaluate once the AsyncNotifier settles.
      //
      // Exception: /setup must NOT be redirected away — ConnectionScreen reads
      // the `_token` query parameter in initState() for auto-connect, and
      // redirecting to /loading would prevent it from ever running.
      //
      // /login/callback must not either: its query carries the one-time
      // authorization code from the server's sign-in page.
      final onLoginCallback = matchedPath == AppRoutes.loginCallback;
      if (activeContextAsync.isLoading) {
        final onSetupEarly = matchedPath == AppRoutes.setup;
        if (onLoading || onSetupEarly || onLoginCallback) return null;
        // Preserve the intended destination so we can restore it later.
        if (requestedUri != AppRoutes.loading) {
          pendingRedirect = requestedUri;
        }
        return AppRoutes.loading;
      }

      final activeContext = activeContextAsync.value;
      final hasContext = activeContext != null;
      // A context whose secure-storage entries failed to decrypt is
      // treated as unauthenticated for routing purposes (but the metadata
      // is NOT deleted — re-login refreshes credentials in place).
      final hasUsableContext =
          hasContext && !activeContext.credentialsCorrupted;
      final onContextSwitcher = matchedPath == AppRoutes.contexts;
      final onSetup = matchedPath == AppRoutes.setup;
      final onLogin = matchedPath == AppRoutes.login;

      // Once loading is done, navigate away from the loading scaffold to
      // the correct destination (restoring any pending deep-link).
      if (onLoading) {
        final pending = pendingRedirect;
        pendingRedirect = null;
        final loginFallback = (hasContext && activeContext.credentialsCorrupted)
            ? '${AppRoutes.login}?reason=session-ended'
            : AppRoutes.login;
        final fallback = hasUsableContext ? AppRoutes.chat : loginFallback;
        return hasUsableContext && pending != null ? pending : fallback;
      }

      // No usable context AND not already on an auth screen → /login.
      // For corrupted contexts, append `?reason=session-ended` so the
      // login screen can surface an explanatory banner.
      if (!hasUsableContext &&
          !onLogin &&
          !onLoginCallback &&
          !onContextSwitcher &&
          !onSetup) {
        if (hasContext && activeContext.credentialsCorrupted) {
          return '${AppRoutes.login}?reason=session-ended';
        }
        return AppRoutes.login;
      }

      // Already authenticated — redirect away from login/setup screens.
      if (hasUsableContext && (onLogin || onSetup)) {
        return AppRoutes.chat;
      }

      // Only the home screen sends a new user to onboarding, so deep links
      // still open.
      if (hasUsableContext &&
          matchedPath == AppRoutes.chat &&
          ref.read(needsOnboardingProvider)) {
        return AppRoutes.onboarding;
      }

      return null;
    },
    routes: [
      // -- Loading scaffold: shown while async providers initialise -----------
      GoRoute(
        path: AppRoutes.loading,
        builder: (context, state) => const LoadingScreen(),
      ),

      // -- Web login: token-only entry point (web platform only) -------------
      GoRoute(
        path: AppRoutes.login,
        builder: (context, state) => const LoginScreen(),
      ),

      // -- Return from the server's sign-in page (web) -----------------------
      GoRoute(
        path: AppRoutes.loginCallback,
        builder: (context, state) =>
            LoginCallbackScreen(query: state.uri.queryParameters),
      ),

      // -- Space selector: org + space picker after OAuth2 login -------------
      GoRoute(
        path: AppRoutes.spaceSelector,
        pageBuilder: (context, state) => state.extra == true
            ? CustomTransitionPage<void>(
                key: state.pageKey,
                opaque: false,
                child: const SpaceSelectorScreen(asDialog: true),
                transitionsBuilder: (_, animation, _, child) =>
                    FadeTransition(opacity: animation, child: child),
              )
            : NoTransitionPage<void>(
                key: state.pageKey,
                child: const SpaceSelectorScreen(),
              ),
      ),

      // -- Onboarding: persona creation for new users -----------------------
      GoRoute(
        path: AppRoutes.onboarding,
        builder: (context, state) => const OnboardingScreen(),
      ),

      // -- Legacy setup route (kept for deep-link compatibility) -------------
      GoRoute(
        path: AppRoutes.setup,
        builder: (context, state) => const ConnectionScreen(),
      ),

      // -- Shell: all main screens use the navigation shell ------------------
      ShellRoute(
        builder: (context, state, child) => NavShell(child: child),
        routes: [
          // -- Context Switcher ----------------------------------------------
          GoRoute(
            path: AppRoutes.contexts,
            builder: (context, state) => const ContextSwitcherScreen(),
          ),

          // -- Chat ----------------------------------------------------------
          GoRoute(
            path: AppRoutes.chat,
            builder: (context, state) => const ChatScreen(),
            routes: [
              GoRoute(
                path: ':id',
                builder: (context, state) {
                  final id = state.pathParameters['id'];
                  return ChatScreen(conversationId: id);
                },
              ),
            ],
          ),

          // -- Skills --------------------------------------------------------
          GoRoute(
            path: AppRoutes.skills,
            builder: (context, state) => const SkillsScreen(),
            routes: [
              GoRoute(
                path: 'new',
                builder: (context, state) => const SkillCreateEditScreen(),
              ),
              GoRoute(
                path: ':name',
                builder: (context, state) {
                  final name = state.pathParameters['name']!;
                  return SkillDetailScreen(skillName: name);
                },
                routes: [
                  GoRoute(
                    path: 'edit',
                    builder: (context, state) {
                      final name = state.pathParameters['name']!;
                      return SkillCreateEditScreen(skillName: name);
                    },
                  ),
                ],
              ),
            ],
          ),

          // -- Personas -------------------------------------------------------
          GoRoute(
            path: AppRoutes.personas,
            builder: (context, state) => const PersonasScreen(),
            routes: [
              GoRoute(
                path: 'new',
                builder: (context, state) => const PersonaCreateScreen(),
              ),
              GoRoute(
                path: ':id',
                builder: (context, state) {
                  final id = state.pathParameters['id']!;
                  return PersonaDetailScreen(personaId: id);
                },
                routes: [
                  GoRoute(
                    path: 'starters',
                    builder: (context, state) => PersonaStartersEditorScreen(
                      personaId: state.pathParameters['id']!,
                    ),
                  ),
                  GoRoute(
                    path: 'files/:filename',
                    builder: (context, state) {
                      final id = state.pathParameters['id']!;
                      final filename = state.pathParameters['filename']!;
                      return PersonaFileEditorScreen(
                        personaId: id,
                        filename: filename,
                      );
                    },
                  ),
                ],
              ),
            ],
          ),

          // -- Workflows -----------------------------------------------------
          GoRoute(
            path: AppRoutes.workflows,
            builder: (context, state) => const WorkflowsScreen(),
            routes: [
              GoRoute(
                path: 'new',
                builder: (context, state) => const WorkflowEditorScreen(),
              ),
              GoRoute(
                path: ':id',
                builder: (context, state) {
                  final id = state.pathParameters['id']!;
                  return WorkflowDetailScreen(workflowId: id);
                },
                routes: [
                  GoRoute(
                    path: 'edit',
                    builder: (context, state) {
                      final id = state.pathParameters['id']!;
                      return WorkflowEditorScreen(workflowId: id);
                    },
                  ),
                  GoRoute(
                    path: 'runs/:runId',
                    builder: (context, state) {
                      final id = state.pathParameters['id']!;
                      final runId = state.pathParameters['runId']!;
                      return WorkflowRunDetailScreen(
                        workflowId: id,
                        runId: runId,
                      );
                    },
                  ),
                ],
              ),
            ],
          ),

          // -- Webhooks ------------------------------------------------------
          GoRoute(
            path: AppRoutes.webhooks,
            builder: (context, state) => const WebhooksScreen(),
            routes: [
              GoRoute(
                path: ':id',
                builder: (context, state) {
                  final id = state.pathParameters['id']!;
                  return WebhookDetailScreen(webhookId: id);
                },
              ),
            ],
          ),

          // -- Agents -------------------------------------------------------
          GoRoute(
            path: AppRoutes.agents,
            builder: (context, state) => const AgentsScreen(),
            routes: [
              GoRoute(
                path: ':id',
                builder: (context, state) {
                  final id = state.pathParameters['id']!;
                  return AgentDetailScreen(agentId: id);
                },
              ),
            ],
          ),

          // -- Integrations --------------------------------------------------
          GoRoute(
            path: AppRoutes.integrations,
            builder: (context, state) => const CatalogBrowserScreen(),
          ),

          // -- Admin ---------------------------------------------------------
          GoRoute(
            path: AppRoutes.admin,
            builder: (context, state) => const AdminScreen(),
            routes: [
              GoRoute(
                path: 'integrations',
                builder: (context, state) => const OrgIntegrationsScreen(),
              ),
              GoRoute(
                path: 'spaces/:spaceId/integrations',
                builder: (context, state) => SpaceIntegrationsScreen(
                  spaceId: state.pathParameters['spaceId']!,
                ),
              ),
            ],
          ),

          // -- API Keys -----------------------------------------------------
          GoRoute(
            path: AppRoutes.apiKeys,
            builder: (context, state) => const ApiKeysScreen(),
          ),

          // -- Settings -----------------------------------------------------
          GoRoute(
            path: AppRoutes.settings,
            builder: (context, state) => const SettingsScreen(),
            routes: [
              GoRoute(
                path: 'account',
                builder: (context, state) => const AccountScreen(),
                routes: [
                  GoRoute(
                    path: 'connections',
                    builder: (context, state) => const ConnectionsScreen(),
                  ),
                ],
              ),
            ],
          ),
        ],
      ),
    ],
  );
});

/// A [ChangeNotifier] that tells go_router to re-evaluate redirects whenever
/// the active context changes.
class _RouterRefreshNotifier extends ChangeNotifier {
  _RouterRefreshNotifier(Ref ref) {
    // Listen to the raw async state so the router re-evaluates on every
    // transition (loading→data, data→data, etc.), not just bool changes.
    _sub = ref.listen<AsyncValue<AssistantContext?>>(
      activeContextProvider,
      (prev, next) => notifyListeners(),
    );
    _onboardingSub = ref.listen(
      needsOnboardingProvider,
      (prev, next) => notifyListeners(),
    );
  }

  late final ProviderSubscription<AsyncValue<AssistantContext?>> _sub;
  late final ProviderSubscription<bool> _onboardingSub;

  @override
  void dispose() {
    _sub.close();
    _onboardingSub.close();
    super.dispose();
  }
}
