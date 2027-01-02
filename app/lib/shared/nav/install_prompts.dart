import 'package:material_ui/material_ui.dart';

/// Shows a bottom sheet explaining iOS Safari's manual install steps.
void showSafariInstructions(BuildContext context) {
  showModalBottomSheet<void>(
    context: context,
    builder: (sheetContext) {
      final colorScheme = Theme.of(sheetContext).colorScheme;
      return SafeArea(
        child: Padding(
          padding: const EdgeInsets.fromLTRB(24, 24, 24, 32),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Text(
                'Add to Home Screen',
                style: Theme.of(sheetContext).textTheme.titleLarge,
              ),
              const SizedBox(height: 16),
              _SafariStep(
                number: '1',
                icon: Icons.ios_share,
                color: colorScheme.primary,
                text: 'Tap the Share button in the Safari toolbar.',
              ),
              const SizedBox(height: 12),
              _SafariStep(
                number: '2',
                icon: Icons.add_box_outlined,
                color: colorScheme.primary,
                text: 'Scroll down and tap "Add to Home Screen".',
              ),
              const SizedBox(height: 12),
              _SafariStep(
                number: '3',
                icon: Icons.check_circle_outline,
                color: colorScheme.primary,
                text: 'Tap "Add" to confirm.',
              ),
            ],
          ),
        ),
      );
    },
  );
}

class _SafariStep extends StatelessWidget {
  const _SafariStep({
    required this.number,
    required this.icon,
    required this.color,
    required this.text,
  });

  final String number;
  final IconData icon;
  final Color color;
  final String text;

  @override
  Widget build(BuildContext context) {
    return Row(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        CircleAvatar(
          radius: 14,
          backgroundColor: color,
          child: Text(
            number,
            style: TextStyle(
              color: Theme.of(context).colorScheme.onPrimary,
              fontWeight: FontWeight.bold,
              fontSize: 13,
            ),
          ),
        ),
        const SizedBox(width: 12),
        Icon(icon, color: color),
        const SizedBox(width: 8),
        Expanded(child: Text(text)),
      ],
    );
  }
}
