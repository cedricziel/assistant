import 'package:cupertino_ui/cupertino_ui.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';

import '../../features/spaces/space_provider.dart';
import '../../router/app_router.dart';
import 'nav_destinations.dart';
import 'nav_logout.dart';

Future<void> openAppleMore(BuildContext context) async {
  final destination = await Navigator.of(context)
      .push<String>(CupertinoPageRoute(builder: (_) => const _MorePage()));
  if (!context.mounted || destination == null) return;
  if (destination == AppRoutes.spaceSelector) {
    await context.push<void>(destination, extra: true);
  } else {
    context.go(destination);
  }
}

class _MorePage extends ConsumerWidget {
  const _MorePage();

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    return CupertinoPageScaffold(
      navigationBar: CupertinoNavigationBar(
        middle: const Text('More'),
        leading: CupertinoButton(
          padding: EdgeInsets.zero,
          onPressed: () => Navigator.pop(context),
          child: const Text('Cancel'),
        ),
      ),
      child: SafeArea(
        child: ListView(
          children: [
            CupertinoListSection.insetGrouped(
              children: [
                if (!ref.watch(onlyDefaultSpaceProvider))
                  CupertinoListTile(
                    title: const Text('Switch space'),
                    trailing: const CupertinoListTileChevron(),
                    onTap: () =>
                        Navigator.pop(context, AppRoutes.spaceSelector),
                  ),
                for (final d in [...overflowDestinations, settingsDestination])
                  CupertinoListTile(
                    title: Text(d.label),
                    trailing: const CupertinoListTileChevron(),
                    onTap: () => Navigator.pop(context, d.path),
                  ),
              ],
            ),
            CupertinoButton(
              key: const Key('cupertino-more-logout'),
              onPressed: () => logoutAndShowLogin(context),
              child: const Text(
                'Log out',
                style: TextStyle(color: CupertinoColors.destructiveRed),
              ),
            ),
          ],
        ),
      ),
    );
  }
}
