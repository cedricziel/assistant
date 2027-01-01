import 'package:window_manager/window_manager.dart';

import '../shared/platform/platform.dart';
import 'tray_service.dart';

/// Initializes desktop-only features: window manager and tray icon.
///
/// Must be called after [WidgetsFlutterBinding.ensureInitialized].
Future<void> initDesktopFeatures() async {
  if (!isDesktopApp) return;

  await windowManager.ensureInitialized();

  const windowOptions = WindowOptions(titleBarStyle: TitleBarStyle.normal);
  await windowManager.waitUntilReadyToShow(windowOptions, showMainWindow);

  await TrayService().initIcon();
}

/// Brings the window to the front, also when it is hidden in the tray.
Future<void> showMainWindow() async {
  await windowManager.show();
  await windowManager.focus();
}
