import 'package:material_ui/material_ui.dart';

/// Pass-through on web / unsupported platforms.
class CloseToTrayHandler extends StatelessWidget {
  const CloseToTrayHandler({super.key, required this.child});

  final Widget child;

  @override
  Widget build(BuildContext context) => child;
}
