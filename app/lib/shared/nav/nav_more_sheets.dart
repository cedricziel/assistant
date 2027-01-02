import 'package:cupertino_ui/cupertino_ui.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';

import '../../features/spaces/space_provider.dart';
import '../../router/app_router.dart';
import 'nav_destinations.dart';
import 'nav_logout.dart';

/// Shows a Cupertino action sheet listing all overflow destinations.
void showCupertinoMoreSheet(BuildContext context) {
  showCupertinoModalPopup<void>(
    context: context,
    builder: (popupContext) => Consumer(
      builder: (_, ref, _) {
        return CupertinoActionSheet(
          title: const Text('More'),
          actions: [
            if (!ref.watch(onlyDefaultSpaceProvider))
              CupertinoActionSheetAction(
                onPressed: () {
                  Navigator.of(popupContext).pop();
                  context.go(AppRoutes.spaceSelector);
                },
                child: const Text('Switch space'),
              ),
            ...overflowDestinations.map(
              (d) => CupertinoActionSheetAction(
                onPressed: () {
                  Navigator.of(popupContext).pop();
                  context.go(d.path);
                },
                child: Text(d.label),
              ),
            ),
            CupertinoActionSheetAction(
              onPressed: () {
                Navigator.of(popupContext).pop();
                context.go(settingsDestination.path);
              },
              child: Text(settingsDestination.label),
            ),
            CupertinoActionSheetAction(
              key: const Key('cupertino-more-logout'),
              isDestructiveAction: true,
              onPressed: () async {
                Navigator.of(popupContext).pop();
                await logoutAndShowLogin(context);
              },
              child: const Text('Log out'),
            ),
          ],
          cancelButton: CupertinoActionSheetAction(
            isDefaultAction: true,
            onPressed: () => Navigator.of(popupContext).pop(),
            child: const Text('Cancel'),
          ),
        );
      },
    ),
  );
}
