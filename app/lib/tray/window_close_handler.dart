import 'package:material_ui/material_ui.dart';
import 'package:window_manager/window_manager.dart';

import '../shared/platform/platform.dart';

/// Wraps the widget tree of the desktop apps to intercept window close events
/// and hide the window instead of quitting, keeping the tray icon active.
///
/// Elsewhere this is a transparent pass-through.
class CloseToTrayHandler extends StatefulWidget {
  const CloseToTrayHandler({super.key, required this.child});

  final Widget child;

  @override
  State<CloseToTrayHandler> createState() => _CloseToTrayHandlerState();
}

class _CloseToTrayHandlerState extends State<CloseToTrayHandler>
    with WindowListener {
  @override
  void initState() {
    super.initState();
    if (!isDesktopApp) return;
    windowManager.addListener(this);
    windowManager.setPreventClose(true);
  }

  @override
  void dispose() {
    if (isDesktopApp) windowManager.removeListener(this);
    super.dispose();
  }

  @override
  void onWindowClose() async {
    if (!isDesktopApp) return;
    await windowManager.hide();
  }

  @override
  Widget build(BuildContext context) => widget.child;
}
