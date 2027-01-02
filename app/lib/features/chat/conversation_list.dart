import 'package:assistant_ui/assistant_ui.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';
import 'package:material_ui/material_ui.dart';

import '../../shared/layout/breakpoints.dart';
import 'chat_provider.dart';
import 'conversation_row_actions.dart';
import 'conversation_search_field.dart';
import 'conversation_search_provider.dart';

class ConversationSidebarScope extends InheritedWidget {
  const ConversationSidebarScope({
    super.key,
    required this.visible,
    this.openDrawer,
    required super.child,
  });

  final bool visible;
  final VoidCallback? openDrawer;

  static Widget? menuButton(BuildContext context) {
    final open = context
        .dependOnInheritedWidgetOfExactType<ConversationSidebarScope>()
        ?.openDrawer;
    if (open == null) return null;
    return IconButton(
      tooltip: 'Open conversations',
      icon: const Icon(Icons.menu),
      onPressed: open,
    );
  }

  static bool? maybeVisibleOf(BuildContext context) => context
      .dependOnInheritedWidgetOfExactType<ConversationSidebarScope>()
      ?.visible;

  @override
  bool updateShouldNotify(ConversationSidebarScope oldWidget) =>
      visible != oldWidget.visible || openDrawer != oldWidget.openDrawer;
}

/// Sidebar/drawer pane that shows the list of conversations.
///
/// Adapter around the pure [ConversationListView]: it reads
/// [conversationListProvider], maps entries to [ConversationListItem]s, and
/// supplies navigation and the delete confirmation.
class ConversationListPane extends ConsumerWidget {
  const ConversationListPane({
    super.key,
    this.onConversationSelected,
    this.selectedId,
    this.headerAction,
  });

  /// Id of the open conversation, highlighted in the list.
  final String? selectedId;
  final Widget? headerAction;

  /// Optional callback invoked when a conversation is tapped (e.g. to close
  /// the drawer on mobile).
  final VoidCallback? onConversationSelected;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final searching = ref.watch(
      conversationSearchQueryProvider.select((q) => q.trim().isNotEmpty),
    );
    // Watched even while idle so the search provider exists before the first
    // keystroke and sees the query change.
    final search = ref.watch(conversationSearchProvider);
    // The header stays outside the swapped body so the search field keeps its
    // state and focus while results replace the list.
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        _buildHeader(context),
        Expanded(
          child: searching
              ? _buildSearchBody(context, ref, search)
              : _buildListBody(context, ref),
        ),
      ],
    );
  }

  Widget _buildSearchBody(
    BuildContext context,
    WidgetRef ref,
    ConversationSearchState search,
  ) {
    return switch (search) {
      ConversationSearchIdle() || ConversationSearchLoading() => const Center(
        child: CircularProgressIndicator.adaptive(),
      ),
      ConversationSearchError() => _errorBody(
        context,
        'Search failed',
        ref.read(conversationSearchProvider.notifier).retry,
      ),
      ConversationSearchData(:final results) => ConversationSearchResultsView(
        results: results,
        onSelect: (id) {
          ref.read(conversationSearchQueryProvider.notifier).clear();
          context.go('/chat/$id');
          onConversationSelected?.call();
        },
      ),
    };
  }

  Widget _buildListBody(BuildContext context, WidgetRef ref) {
    final listAsync = ref.watch(conversationListProvider);
    return listAsync.when(
      loading: () => const Center(child: CircularProgressIndicator.adaptive()),
      error: (err, _) => _errorBody(
        context,
        'Failed to load conversations',
        ref.read(conversationListProvider.notifier).refresh,
      ),
      data: (listState) {
        final items = [
          for (final conv in listState.conversations)
            ConversationListItem(
              id: conv.id,
              title: conv.title,
              updatedAt: conv.updatedAt,
              pinnedAt: conv.pinnedAt,
            ),
        ];
        final archived = listState.archived;
        final archivedItems = [
          for (final conv in archived.conversations)
            ConversationListItem(
              id: conv.id,
              title: conv.title,
              updatedAt: conv.updatedAt,
              archivedAt: conv.archivedAt,
            ),
        ];
        final notifier = ref.read(conversationListProvider.notifier);
        Future<bool> deleteById(String id) {
          final title = [
            ...items,
            ...archivedItems,
          ].where((i) => i.id == id).firstOrNull?.title;
          return confirmAndDeleteConversation(context, ref, id, title ?? '');
        }

        void open(String id) {
          context.go('/chat/$id');
          onConversationSelected?.call();
        }

        void showActions(ConversationActionRequest request) =>
            showConversationRowActions(context, ref, request);

        final dock = MediaQuery.sizeOf(context).width >= Breakpoints.wide;
        final archive = ConversationArchivedSection(
          expanded: archived.expanded,
          onExpandedChanged: notifier.setArchivedExpanded,
          items: archivedItems,
          loading: archived.loading,
          error: archived.error,
          onRetry: notifier.loadArchived,
          selectedId: selectedId,
          onSelect: open,
          onDelete: deleteById,
          onRequestActions: showActions,
        );
        final list = ConversationListView(
          items: items,
          selectedId: selectedId,
          emptyState: Center(
            child: Padding(
              padding: const EdgeInsets.all(16),
              child: Text(
                'No conversations yet.\nUse the pencil to start a chat.',
                textAlign: TextAlign.center,
                style: TextStyle(
                  color: Theme.of(context).colorScheme.onSurfaceVariant,
                ),
              ),
            ),
          ),
          onSelect: open,
          onDelete: deleteById,
          onRequestActions: showActions,
          archivedSection: dock ? null : archive,
        );
        if (!dock) return list;
        return LayoutBuilder(
          builder: (context, constraints) => Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Expanded(child: list),
              ConstrainedBox(
                constraints: BoxConstraints(
                  maxHeight: constraints.maxHeight / 2,
                ),
                child: SingleChildScrollView(primary: false, child: archive),
              ),
            ],
          ),
        );
      },
    );
  }

  Widget _errorBody(BuildContext context, String message, VoidCallback retry) {
    return Center(
      child: Column(
        mainAxisSize: MainAxisSize.min,
        children: [
          Icon(Icons.error_outline, color: Theme.of(context).colorScheme.error),
          const SizedBox(height: 8),
          Text(
            message,
            style: TextStyle(
              color: Theme.of(context).colorScheme.onErrorContainer,
            ),
          ),
          TextButton(onPressed: retry, child: const Text('Retry')),
        ],
      ),
    );
  }

  Widget _buildHeader(BuildContext context) {
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Padding(
          padding: const EdgeInsets.fromLTRB(16, 4, 4, 4),
          child: Row(
            children: [
              Expanded(
                child: Text(
                  'Conversations',
                  style: Theme.of(context).textTheme.titleMedium
                      ?.copyWith(fontWeight: FontWeight.bold),
                ),
              ),
              headerAction ?? const SizedBox(height: 40),
            ],
          ),
        ),
        const ConversationSearchField(),
        const SizedBox(height: 8),
      ],
    );
  }
}

class NewChatButton extends ConsumerWidget {
  const NewChatButton({super.key, this.onCreated});
  final VoidCallback? onCreated;

  @override
  Widget build(BuildContext context, WidgetRef ref) => IconButton(
    tooltip: 'New Chat',
    key: const Key('new_chat_button'),
    onPressed: () async {
      final notifier = ref.read(conversationListProvider.notifier);
      final createdId = await notifier.createConversation();
      if (createdId != null && context.mounted) {
        ref.read(chatProvider.notifier).clearConversation();
        context.go('/chat/$createdId');
        onCreated?.call();
      }
    },
    icon: const Icon(Icons.edit_outlined),
  );
}
