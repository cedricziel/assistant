import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';

import 'package:assistant_api/assistant_api.dart';

import '../../shared/page_status.dart';
import '../../shared/platform/widgets.dart';
import 'persona_constants.dart';
import 'personas_provider.dart';

/// Screen that lists all personas.
///
/// Each row shows name, ID, and a default badge.
/// Tapping a row navigates to the persona detail screen.
class PersonasScreen extends ConsumerStatefulWidget {
  const PersonasScreen({super.key});

  @override
  ConsumerState<PersonasScreen> createState() => _PersonasScreenState();
}

class _PersonasScreenState extends ConsumerState<PersonasScreen> {
  final _searchController = TextEditingController();
  String _query = '';

  @override
  void dispose() {
    _searchController.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final personasAsync = ref.watch(personasProvider);

    void create() => context.go('/personas/new');

    final searchField = Padding(
      padding: const EdgeInsets.fromLTRB(16, 8, 16, 4),
      child: AdaptiveTextField(
        controller: _searchController,
        placeholder: 'Search Personas',
        searchStyle: true,
        textInputAction: TextInputAction.search,
        prefix: const Padding(
          padding: EdgeInsets.symmetric(horizontal: 8),
          child: Icon(Icons.search, size: 20),
        ),
        onChanged: (v) => setState(() => _query = v.toLowerCase()),
      ),
    );

    return AdaptiveScaffold(
      body: CustomScrollView(
        slivers: [
          AdaptiveSliverNavBar(
            create: (label: 'New Persona', onPressed: create),
            title: 'Personas',
            actions: [
              IconButton(
                tooltip: 'Refresh',
                icon: const Icon(Icons.refresh),
                onPressed: () => ref.read(personasProvider.notifier).refresh(),
              ),
            ],
          ),
          SliverToBoxAdapter(child: searchField),
          personasAsync.when(
            loading: () => const SliverFillRemaining(
              child: Center(child: CircularProgressIndicator.adaptive()),
            ),
            error: (err, _) => SliverFillRemaining(
              child: _ErrorView(
                error: err.toString(),
                onRetry: () => ref.read(personasProvider.notifier).refresh(),
              ),
            ),
            data: (state) {
              if (state.error != null) {
                return SliverFillRemaining(
                  child: _ErrorView(
                    error: state.error!,
                    onRetry: () =>
                        ref.read(personasProvider.notifier).refresh(),
                  ),
                );
              }
              final filtered = _query.isEmpty
                  ? state.personas
                  : state.personas
                        .where(
                          (p) =>
                              p.name.toLowerCase().contains(_query) ||
                              p.id.toLowerCase().contains(_query),
                        )
                        .toList();

              if (filtered.isEmpty) {
                if (_query.isNotEmpty) {
                  return EmptyList(
                    icon: Icons.search,
                    title: 'No matching Personas',
                    message: 'Try a different name or ID.',
                    action: AdaptiveButton.plain(
                      onPressed: () {
                        _searchController.clear();
                        setState(() => _query = '');
                      },
                      child: const Text('Clear search'),
                    ),
                  );
                }
                return EmptyList(
                  icon: Icons.person_outline,
                  title: 'No personas found',
                  message: 'Give a Persona its own instructions and skills.',
                  action: AdaptiveButton.filled(
                    onPressed: create,
                    child: const Text('Create Persona'),
                  ),
                );
              }
              return SliverList(
                delegate: SliverChildBuilderDelegate((context, index) {
                  if (index.isOdd) {
                    return const Divider(height: 1, indent: 72);
                  }
                  return _PersonaRow(persona: filtered[index ~/ 2]);
                }, childCount: filtered.length * 2 - 1),
              );
            },
          ),
        ],
      ),
    );
  }
}

class _PersonaRow extends StatelessWidget {
  const _PersonaRow({required this.persona});

  final PersonaSummary persona;

  @override
  Widget build(BuildContext context) {
    final isDefault = persona.id == kDefaultPersonaId;
    return AdaptiveListTile(
      leading: CircleAvatar(
        backgroundColor: isDefault
            ? Theme.of(context).colorScheme.secondaryContainer
            : Theme.of(context).colorScheme.surfaceContainerHighest,
        child: Text(
          persona.name.isNotEmpty ? persona.name[0].toUpperCase() : '?',
          style: TextStyle(
            color: isDefault
                ? Theme.of(context).colorScheme.onSecondaryContainer
                : Theme.of(context).colorScheme.onSurface,
            fontWeight: FontWeight.w600,
          ),
        ),
      ),
      title: Wrap(
        spacing: 8,
        crossAxisAlignment: WrapCrossAlignment.center,
        children: [
          Text(
            persona.name,
            style: const TextStyle(fontWeight: FontWeight.w600),
          ),
          if (isDefault)
            Container(
              padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 3),
              decoration: BoxDecoration(
                color: Theme.of(context).colorScheme.secondaryContainer,
                borderRadius: BorderRadius.circular(12),
              ),
              child: Text(
                'Default',
                style: TextStyle(
                  fontSize: 11,
                  fontWeight: FontWeight.w600,
                  color: Theme.of(context).colorScheme.onSecondaryContainer,
                ),
              ),
            ),
        ],
      ),
      subtitle: Text(
        persona.id,
        style: TextStyle(
          fontSize: 12,
          color: Theme.of(context).colorScheme.onSurfaceVariant,
        ),
      ),
      onTap: () => context.go('/personas/${persona.id}'),
    );
  }
}

class _ErrorView extends StatelessWidget {
  const _ErrorView({required this.error, required this.onRetry});

  final String error;
  final VoidCallback onRetry;

  @override
  Widget build(BuildContext context) {
    return Center(
      child: Column(
        mainAxisSize: MainAxisSize.min,
        children: [
          Icon(
            Icons.error_outline,
            color: Theme.of(context).colorScheme.error,
            size: 48,
          ),
          const SizedBox(height: 12),
          Text(error, textAlign: TextAlign.center),
          const SizedBox(height: 12),
          AdaptiveButton.filled(onPressed: onRetry, child: const Text('Retry')),
        ],
      ),
    );
  }
}
