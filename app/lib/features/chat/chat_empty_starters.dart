import 'package:assistant_ui/assistant_ui.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../shared/platform/widgets.dart';
import '../../shared/theme/assistant_spacing.dart';
import '../personas/persona_starters_controller.dart';
import 'chat_provider.dart';

class ChatEmptyStarters extends ConsumerWidget {
  const ChatEmptyStarters({super.key, required this.composer});
  final Widget composer;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final prompts = ref.watch(activePersonaStarterPromptsProvider);
    final text = Theme.of(context).textTheme;
    return Center(
      child: SingleChildScrollView(
        padding: const EdgeInsets.all(AssistantSpacing.lg),
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            Text(
              'How can I help today?',
              textAlign: TextAlign.center,
              style:
                  MediaQuery.sizeOf(context).width < AssistantLayout.smallPane
                  ? text.headlineSmall
                  : text.headlineMedium,
            ),
            const SizedBox(height: AssistantSpacing.xl),
            composer,
            if (prompts.isNotEmpty) ...[
              const SizedBox(height: AssistantSpacing.lg),
              ConstrainedBox(
                constraints: const BoxConstraints(maxWidth: 720),
                child: StarterPrompts(
                  prompts: prompts,
                  onSelected: (prompt) =>
                      ref.read(chatProvider.notifier).sendMessage(prompt),
                ),
              ),
            ],
          ],
        ),
      ),
    );
  }
}
