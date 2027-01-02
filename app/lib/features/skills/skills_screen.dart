import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';

import 'package:assistant_api/assistant_api.dart';

import '../../shared/page_status.dart';
import '../../shared/platform/widgets.dart';
import '../personas/personas_provider.dart';
import 'skills_provider.dart';

/// Read-only skill discovery screen.
///
/// Shows skills available to the active persona with name, description,
/// and enabled/disabled badge.
class SkillsScreen extends ConsumerWidget {
  const SkillsScreen({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final skillsAsync = ref.watch(skillsProvider);
    final personasAsync = ref.watch(personasProvider);
    final activePersonaName =
        personasAsync.value?.activePersona?.name ?? 'Active Persona';

    void create() => context.go('/skills/new');

    return AdaptiveScaffold(
      body: CustomScrollView(
        slivers: [
          AdaptiveSliverNavBar(
            create: (label: 'New skill', onPressed: create),
            title: 'Skills',
            actions: [
              IconButton(
                tooltip: 'Refresh',
                icon: const Icon(Icons.refresh),
                onPressed: () => ref.read(skillsProvider.notifier).refresh(),
              ),
            ],
          ),
          SliverToBoxAdapter(
            child: Padding(
              padding: const EdgeInsets.fromLTRB(16, 4, 16, 8),
              child: Text(
                'Persona · $activePersonaName',
                style: Theme.of(context).textTheme.bodyMedium?.copyWith(
                  color: Theme.of(context).colorScheme.onSurfaceVariant,
                ),
              ),
            ),
          ),
          skillsAsync.when(
            loading: () => const SliverFillRemaining(
              child: Center(child: CircularProgressIndicator.adaptive()),
            ),
            error: (err, _) => SliverFillRemaining(
              child: _ErrorView(
                error: err.toString(),
                onRetry: () => ref.read(skillsProvider.notifier).refresh(),
              ),
            ),
            data: (state) {
              if (state.error != null) {
                return SliverFillRemaining(
                  child: _ErrorView(
                    error: state.error!,
                    onRetry: () => ref.read(skillsProvider.notifier).refresh(),
                  ),
                );
              }
              if (state.skills.isEmpty) {
                return EmptyList(
                  icon: Icons.extension_outlined,
                  title: 'No skills configured',
                  message:
                      'Give $activePersonaName reusable instructions for a task.',
                  action: AdaptiveButton.filled(
                    onPressed: create,
                    child: const Text('Create skill'),
                  ),
                );
              }
              return SliverList(
                delegate: SliverChildBuilderDelegate((context, index) {
                  if (index.isOdd) {
                    return const Divider(height: 1, indent: 72);
                  }
                  return _SkillRow(skill: state.skills[index ~/ 2]);
                }, childCount: state.skills.length * 2 - 1),
              );
            },
          ),
        ],
      ),
    );
  }
}

/// A single skill list row. Tapping expands the description; the detail
/// icon opens the full skill detail screen.
class _SkillRow extends StatefulWidget {
  const _SkillRow({required this.skill});

  final SkillEntryResponse skill;

  @override
  State<_SkillRow> createState() => _SkillRowState();
}

class _SkillRowState extends State<_SkillRow> {
  bool _expanded = false;

  @override
  Widget build(BuildContext context) {
    final skill = widget.skill;
    final colorScheme = Theme.of(context).colorScheme;
    // Enabled uses the tertiary (success) container pair; disabled uses the dim
    // surface/outline pair.
    final swatch = skill.enabled
        ? colorScheme.onTertiaryContainer
        : colorScheme.onSurfaceVariant;
    final softFill = skill.enabled
        ? colorScheme.tertiaryContainer
        : colorScheme.surfaceContainerHighest;

    return InkWell(
      onTap: () => setState(() => _expanded = !_expanded),
      child: Padding(
        padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 10),
        child: Row(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            CircleAvatar(
              backgroundColor: softFill,
              child: Icon(
                skill.enabled ? Icons.extension : Icons.extension_off_outlined,
                size: 20,
                color: swatch,
              ),
            ),
            const SizedBox(width: 16),
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Row(
                    children: [
                      Expanded(
                        child: Text(
                          skill.name,
                          style: const TextStyle(
                            fontWeight: FontWeight.w600,
                            fontSize: 14,
                          ),
                        ),
                      ),
                      Container(
                        padding: const EdgeInsets.symmetric(
                          horizontal: 8,
                          vertical: 3,
                        ),
                        decoration: BoxDecoration(
                          color: softFill,
                          borderRadius: BorderRadius.circular(12),
                          border: Border.all(
                            color: swatch.withValues(alpha: 0.4),
                          ),
                        ),
                        child: Text(
                          skill.enabled ? 'Enabled' : 'Disabled',
                          style: TextStyle(
                            fontSize: 11,
                            fontWeight: FontWeight.w600,
                            color: swatch,
                          ),
                        ),
                      ),
                      const SizedBox(width: 4),
                      IconButton(
                        icon: const Icon(Icons.arrow_forward_ios, size: 14),
                        tooltip: 'View detail',
                        visualDensity: VisualDensity.compact,
                        onPressed: () => context.go('/skills/${skill.name}'),
                      ),
                    ],
                  ),
                  if (skill.description.isNotEmpty) ...[
                    const SizedBox(height: 2),
                    Text(
                      skill.description,
                      maxLines: _expanded ? null : 2,
                      overflow: _expanded ? null : TextOverflow.ellipsis,
                      style: const TextStyle(fontSize: 12),
                    ),
                    if (!_expanded)
                      Text(
                        'Tap to expand',
                        style: TextStyle(
                          fontSize: 11,
                          color: colorScheme.onSurfaceVariant,
                          fontStyle: FontStyle.italic,
                        ),
                      ),
                  ],
                ],
              ),
            ),
          ],
        ),
      ),
    );
  }
}

// -- Utility widgets ---------------------------------------------------------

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
