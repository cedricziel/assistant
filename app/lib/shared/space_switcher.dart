import 'package:material_ui/material_ui.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';

import '../features/spaces/space_provider.dart';
import '../router/app_router.dart';

class SpaceSwitcher extends ConsumerWidget {
  const SpaceSwitcher({super.key, this.onSelected});
  final VoidCallback? onSelected;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    if (ref.watch(onlyDefaultSpaceProvider)) return const SizedBox.shrink();
    final selection = ref.watch(spaceSelectionProvider);

    final orgName = selection.orgName?.trim() ?? '';
    final spaceName = selection.spaceName?.trim() ?? '';
    final title = spaceName.isEmpty ? 'Select space' : spaceName;
    final tooltipText = orgName.isEmpty ? title : '$orgName / $title';

    final router = GoRouter.of(context);
    return MenuItemButton(
      leadingIcon: const Icon(Icons.workspaces_outlined),
      trailingIcon: const Icon(Icons.swap_horiz, size: 18),
      onPressed: () {
        onSelected?.call();
        router.push<void>(AppRoutes.spaceSelector, extra: true);
      },
      child: Tooltip(
        message: tooltipText,
        child: ConstrainedBox(
          constraints: const BoxConstraints(maxWidth: 180),
          child: Text(title, maxLines: 1, overflow: TextOverflow.ellipsis),
        ),
      ),
    );
  }
}
