import 'platform/widgets.dart';
import 'theme/assistant_spacing.dart';

/// Centered icon, optional title, message and action for empty and error
/// states.
class PageStatus extends StatelessWidget {
  const PageStatus({
    super.key,
    required this.icon,
    required this.iconColor,
    required this.message,
    this.title,
    this.action,
  });

  /// A failed load, with a retry action.
  PageStatus.error({
    super.key,
    required BuildContext context,
    required this.message,
    required VoidCallback onRetry,
  }) : icon = Icons.error_outline,
       iconColor = Theme.of(context).colorScheme.error,
       title = null,
       action = AdaptiveButton.filled(
         onPressed: onRetry,
         child: const Text('Retry'),
       );

  final IconData icon;
  final Color iconColor;
  final String? title;
  final String message;
  final Widget? action;

  @override
  Widget build(BuildContext context) {
    final muted = Theme.of(context).colorScheme.onSurfaceVariant;
    return Padding(
      padding: const EdgeInsets.all(AssistantSpacing.lg),
      child: Column(
        mainAxisSize: MainAxisSize.min,
        children: [
          Icon(icon, size: 36, color: iconColor),
          const SizedBox(height: AssistantSpacing.lg),
          if (title != null) ...[
            Text(
              title!,
              textAlign: TextAlign.center,
              style: const TextStyle(fontSize: 18, fontWeight: FontWeight.w600),
            ),
            const SizedBox(height: AssistantSpacing.sm),
          ],
          Text(
            message,
            textAlign: TextAlign.center,
            style: title == null ? null : TextStyle(color: muted),
          ),
          if (action != null) ...[
            const SizedBox(height: AssistantSpacing.lg),
            action!,
          ],
        ],
      ),
    );
  }
}

class EmptyList extends StatelessWidget {
  const EmptyList({
    super.key,
    required this.icon,
    required this.title,
    required this.message,
    required this.action,
  });
  final IconData icon;
  final String title;
  final String message;
  final Widget action;

  @override
  Widget build(BuildContext context) => SliverFillRemaining(
    hasScrollBody: false,
    child: Center(
      child: PageStatus(
        icon: icon,
        title: title,
        message: message,
        action: action,
        iconColor: Theme.of(context).colorScheme.onSurfaceVariant,
      ),
    ),
  );
}
