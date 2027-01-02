import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:url_launcher/url_launcher.dart';

import '../features/connection/connection_provider.dart';
import 'platform/adaptive_button.dart';
import 'platform/adaptive_snack_bar.dart';

class SetupGuide extends ConsumerWidget {
  const SetupGuide({
    super.key,
    required this.label,
    required this.instructions,
  });
  final String label;
  final String instructions;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final server = ref.watch(activeProfileProvider)?.baseUrl;
    final url = server == null
        ? null
        : Uri.tryParse(server)?.resolve('/api/docs');
    return AdaptiveButton.plain(
      onPressed: () => showDialog<void>(
        context: context,
        builder: (context) => AlertDialog(
          scrollable: true,
          title: Text(label),
          content: Text(instructions),
          actions: [
            TextButton(
              onPressed: () => Navigator.pop(context),
              child: const Text('Close'),
            ),
            if (url != null &&
                url.host.isNotEmpty &&
                (url.scheme == 'https' || url.scheme == 'http'))
              TextButton(
                onPressed: () async {
                  try {
                    if (await launchUrl(url)) return;
                  } on Exception {
                    // The browser may reject a new window.
                  }
                  if (context.mounted) {
                    showAdaptiveSnackBar(
                      context,
                      'Open /api/docs on your Assistant server.',
                    );
                  }
                },
                child: const Text('API documentation'),
              ),
          ],
        ),
      ),
      child: Text(label),
    );
  }
}
