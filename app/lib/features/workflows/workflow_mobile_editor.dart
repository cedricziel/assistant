import 'package:material_ui/material_ui.dart';

import 'workflow_editor_model.dart';

// ---------------------------------------------------------------------------
// Mobile workflow editor

class MobileWorkflowEditor extends StatelessWidget {
  const MobileWorkflowEditor({
    super.key,
    required this.nodes,
    required this.edges,
    required this.onNodesChanged,
    required this.onAddNode,
    required this.onEditNode,
    required this.onDeleteNode,
  });

  final List<EditorNode> nodes;
  final List<EditorEdge> edges;
  final void Function(List<EditorNode> nodes) onNodesChanged;
  final VoidCallback onAddNode;
  final void Function(EditorNode node) onEditNode;
  final void Function(String nodeId) onDeleteNode;

  @override
  Widget build(BuildContext context) {
    final complex = isComplexDag(nodes, edges);

    return Column(
      children: [
        // Complex-graph banner
        if (complex)
          Container(
            width: double.infinity,
            padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 10),
            color: Colors.orange.withAlpha(20),
            child: Row(
              children: [
                const Icon(Icons.info_outline, size: 16, color: Colors.orange),
                const SizedBox(width: 8),
                Expanded(
                  child: Text(
                    'Complex graph — edit branching on a wider screen',
                    style: TextStyle(fontSize: 12, color: Colors.orange),
                  ),
                ),
              ],
            ),
          ),

        // Reorderable card list
        Expanded(
          child: ReorderableListView.builder(
            buildDefaultDragHandles: false,
            padding: const EdgeInsets.fromLTRB(16, 8, 16, 8),
            itemCount: nodes.length,
            // Flutter 3.44 deprecated `onReorder` in favour of
            // `onReorderItem` (which adjusts `newIndex` automatically). The
            // new callback isn't available in Flutter 3.41, so we keep the
            // manual `newIndex--` adjustment behind a deprecation ignore.
            // Migrate to `onReorderItem` once the minimum Flutter version
            // is bumped to >= 3.42.
            // ignore: deprecated_member_use
            onReorder: (oldIndex, newIndex) {
              if (newIndex > oldIndex) newIndex--;
              final updated = List<EditorNode>.from(nodes);
              final item = updated.removeAt(oldIndex);
              updated.insert(newIndex, item);
              onNodesChanged(updated);
            },
            itemBuilder: (context, index) {
              final node = nodes[index];
              return MobileNodeCard(
                key: ValueKey(node.id),
                node: node,
                index: index,
                onEdit: () => onEditNode(node),
                onDelete: () => onDeleteNode(node.id),
              );
            },
          ),
        ),

        // Add step button
        Padding(
          padding: const EdgeInsets.fromLTRB(16, 8, 16, 24),
          child: FilledButton.icon(
            onPressed: onAddNode,
            icon: const Icon(Icons.add),
            label: const Text('Add step'),
            style: FilledButton.styleFrom(
              minimumSize: const Size.fromHeight(48),
            ),
          ),
        ),
      ],
    );
  }
}

// ---------------------------------------------------------------------------
// Mobile node card

class MobileNodeCard extends StatelessWidget {
  const MobileNodeCard({
    super.key,
    required this.node,
    required this.index,
    required this.onEdit,
    required this.onDelete,
  });

  final EditorNode node;
  final int index;
  final VoidCallback onEdit;
  final VoidCallback onDelete;

  @override
  Widget build(BuildContext context) {
    final color = node.color;
    final isDisabled = node.disabled;

    return Opacity(
      opacity: isDisabled ? 0.5 : 1.0,
      child: Card(
        margin: const EdgeInsets.only(bottom: 8),
        shape: RoundedRectangleBorder(
          borderRadius: BorderRadius.circular(12),
          side: BorderSide(color: color.withValues(alpha: 0.4), width: 1.5),
        ),
        child: ListTile(
          onTap: onEdit,
          contentPadding: const EdgeInsets.only(left: 12, right: 4),
          horizontalTitleGap: 8,
          minLeadingWidth: 24,
          leading: Icon(node.icon, color: color, size: 22),
          title: Text(
            node.label,
            style: const TextStyle(fontSize: 14, fontWeight: FontWeight.w600),
          ),
          subtitle: Wrap(
            spacing: 8,
            children: [
              Text(node.kindLabel),
              if (isDisabled) const Text('Disabled'),
            ],
          ),
          trailing: Row(
            mainAxisSize: MainAxisSize.min,
            children: [
              PopupMenuButton<String>(
                tooltip: 'Step actions',
                icon: const Icon(Icons.more_horiz),
                onSelected: (action) =>
                    action == 'edit' ? onEdit() : onDelete(),
                itemBuilder: (_) => const [
                  PopupMenuItem(value: 'edit', child: Text('Edit')),
                  PopupMenuItem(value: 'delete', child: Text('Delete')),
                ],
              ),
              ReorderableDragStartListener(
                index: index,
                child: const Tooltip(
                  message: 'Reorder step',
                  child: SizedBox.square(
                    dimension: 48,
                    child: Icon(Icons.drag_handle),
                  ),
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }
}
