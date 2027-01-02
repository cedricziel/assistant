import 'dart:async';
import 'dart:convert';
import 'dart:math' as math;

import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import '../models/interaction_record.dart';
import '../theme/assistant_ui_spacing.dart';
import 'visible_text.dart';

/// A tool approval the turn is waiting on, rendered inline with the tool call.
///
/// Pending, it shows the tool, one line per argument, what is incomplete or not
/// a parameter of the tool, expandable full arguments, the reason, the time
/// left, and one button per option the server offered. A tap calls
/// [onDecision]; the element never answers anything itself. While [InteractionRecord.status] is
/// [InteractionStatus.submitting] the buttons are disabled. Once answered,
/// expired or cancelled, the card is a read-only receipt with no buttons.
///
/// [now] is injected so the countdown is deterministic; the app rebuilds the
/// card as time passes.
///
/// Enter on the focused card means "Allow once", on every platform. Escape is
/// not bound, so a stray key cannot deny a call. Enter on a focused button
/// still activates that button.
///
/// A card that has just appeared, or just after another card was answered,
/// withdrawn or taken away, ignores every activation for a moment, so the second half of a
/// double click cannot answer a request nobody has read. Give each request its
/// own key.
class ApprovalCard extends StatefulWidget {
  const ApprovalCard({
    super.key,
    required this.record,
    required this.now,
    required this.onDecision,
  });

  final InteractionRecord record;
  final DateTime now;
  final ValueChanged<ApprovalDecision> onDecision;

  @override
  State<ApprovalCard> createState() => _ApprovalCardState();
}

class _ApprovalCardState extends State<ApprovalCard> {
  static const _armAfter = Duration(milliseconds: 700);

  /// Tells every card that one was answered, withdrawn or taken away, as the
  /// others may move into its place.
  static final _changed = ValueNotifier<int>(0);

  final FocusNode _focusNode = FocusNode(debugLabel: 'ApprovalCard');
  bool _argumentsExpanded = false;

  /// Running while activation is ignored. The buttons stay enabled, so nothing
  /// flickers and screen readers do not announce them as unavailable.
  Timer? _arming;

  @override
  void initState() {
    super.initState();
    _changed.addListener(_disarm);
    _disarm();
  }

  @override
  void didUpdateWidget(ApprovalCard oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.record.id != widget.record.id) {
      _argumentsExpanded = false;
      _disarm();
    } else if (oldWidget.record.isOpen && !widget.record.isOpen) {
      // It shrinks to a receipt.
      _changed.value++;
    }
  }

  @override
  void dispose() {
    _changed.removeListener(_disarm);
    _arming?.cancel();
    // Taken away while still open. Listeners only start timers, so this is
    // safe while the tree is locked.
    if (widget.record.isOpen) _changed.value++;
    _focusNode.dispose();
    super.dispose();
  }

  void _disarm() {
    _arming?.cancel();
    _arming = Timer(_armAfter, () => _arming = null);
  }

  void _decide(ApprovalDecision decision) {
    if (_arming != null) return;
    _changed.value++;
    widget.onDecision(decision);
  }

  KeyEventResult _onKeyEvent(FocusNode node, KeyEvent event) {
    final record = widget.record;
    final isEnter =
        event.logicalKey == LogicalKeyboardKey.enter ||
        event.logicalKey == LogicalKeyboardKey.numpadEnter;
    if (event is! KeyDownEvent ||
        !isEnter ||
        !node.hasPrimaryFocus ||
        record.status != InteractionStatus.pending ||
        !record.options.contains(ApprovalDecision.allowOnce)) {
      return KeyEventResult.ignored;
    }
    _decide(ApprovalDecision.allowOnce);
    return KeyEventResult.handled;
  }

  @override
  Widget build(BuildContext context) {
    final record = widget.record;
    final scheme = Theme.of(context).colorScheme;
    final isReceipt = !record.isOpen;

    return Focus(
      focusNode: _focusNode,
      canRequestFocus: !isReceipt,
      onKeyEvent: _onKeyEvent,
      child: Semantics(
        key: const Key('approval_card_focus'),
        container: true,
        child: DecoratedBox(
          decoration: BoxDecoration(
            color: scheme.surfaceContainerLow,
            border: Border.all(color: scheme.outlineVariant),
            borderRadius: BorderRadius.circular(AssistantUiSpacing.md),
          ),
          child: Padding(
            padding: const EdgeInsets.all(AssistantUiSpacing.md),
            child: isReceipt ? _buildReceipt(context) : _buildPending(context),
          ),
        ),
      ),
    );
  }

  // -- Pending --

  Widget _buildPending(BuildContext context) {
    final record = widget.record;
    final theme = Theme.of(context);
    final scheme = theme.colorScheme;
    final reason = record.reason;
    final offered = [
      for (final d in ApprovalDecision.values)
        if (record.options.contains(d)) d,
    ];
    final offersAlways = offered.any((d) => d.isAlways);
    final submitting = record.status == InteractionStatus.submitting;

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      mainAxisSize: MainAxisSize.min,
      children: [
        Row(
          children: [
            Icon(Icons.shield_outlined, size: 18, color: scheme.primary),
            const SizedBox(width: AssistantUiSpacing.sm),
            Expanded(
              child: Text(
                visibleText(record.toolName ?? 'Unknown tool'),
                style: theme.textTheme.titleSmall,
                overflow: TextOverflow.ellipsis,
              ),
            ),
            Text(
              _countdown(record.expiresAt.difference(widget.now)),
              style: theme.textTheme.labelSmall?.copyWith(
                color: scheme.onSurfaceVariant,
              ),
            ),
          ],
        ),
        ..._buildArgumentLines(context),
        if (record.argumentsTruncated) ..._buildIncompleteNotice(context),
        if (reason != null && reason.isNotEmpty) ...[
          const SizedBox(height: AssistantUiSpacing.xs),
          Text(
            visibleText(reason),
            style: theme.textTheme.bodySmall?.copyWith(
              color: scheme.onSurfaceVariant,
            ),
          ),
        ],
        if (record.arguments.isNotEmpty) ..._buildArguments(context),
        const SizedBox(height: AssistantUiSpacing.md),
        Wrap(
          spacing: AssistantUiSpacing.sm,
          runSpacing: AssistantUiSpacing.sm,
          children: [
            for (final d in offered) _buildButton(d, enabled: !submitting),
          ],
        ),
        if (offersAlways) ...[
          const SizedBox(height: AssistantUiSpacing.sm),
          if (record.suggestedRule case final rule?) ...[
            Text(visibleText(rule), style: _mono(theme.textTheme.bodySmall)),
            Text(
              _coverage(visibleText(record.toolName ?? 'tool'), rule),
              style: theme.textTheme.bodySmall,
            ),
          ],
          Text(
            'Always allow or always reject applies to all your turns in this '
            'space, including scheduled tasks and messenger chats.',
            style: theme.textTheme.bodySmall?.copyWith(
              color: scheme.onSurfaceVariant,
            ),
          ),
        ],
      ],
    );
  }

  /// One line per argument, so that no line stands for the whole call.
  List<Widget> _buildArgumentLines(BuildContext context) {
    final record = widget.record;
    if (record.arguments.isEmpty) return const [];
    final theme = Theme.of(context);
    final scheme = theme.colorScheme;
    final unknown = record.unknownArguments.toSet();
    final order = _order(record);
    final declared = [...order.where((n) => !unknown.contains(n))];
    final undeclared = [...order.where(unknown.contains)];
    // Keep room for two undeclared ones, however many arguments there are.
    final declaredShown = math.min<int>(
      declared.length,
      _maxLines - math.min<int>(undeclared.length, 2),
    );
    final undeclaredShown = math.min<int>(
      undeclared.length,
      _maxLines - declaredShown,
    );
    final rest = [
      ...declared.skip(declaredShown),
      for (final name in undeclared.skip(undeclaredShown))
        '$name (not a parameter)',
    ];

    return [
      const SizedBox(height: AssistantUiSpacing.xs),
      for (final name in [
        ...declared.take(declaredShown),
        ...undeclared.take(undeclaredShown),
      ]) ...[
        Text(
          order.length == 1 && !unknown.contains(name)
              ? _value(record.arguments[name])
              : '${_oneLine(name)}: ${_value(record.arguments[name])}',
          // The first one says most about the call, so its end matters.
          maxLines: name == order.first ? 3 : 1,
          overflow: TextOverflow.ellipsis,
          style: _mono(theme.textTheme.bodyMedium),
        ),
        if (unknown.contains(name))
          Text(
            'Not a parameter of '
            '${visibleText(record.toolName ?? 'this tool')}',
            style: theme.textTheme.bodySmall?.copyWith(color: scheme.error),
          ),
      ],
      if (rest.isNotEmpty)
        Text('Also: ${_names(rest)}', style: theme.textTheme.bodySmall),
    ];
  }

  List<Widget> _buildIncompleteNotice(BuildContext context) {
    final theme = Theme.of(context);
    return [
      const SizedBox(height: AssistantUiSpacing.xs),
      Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Icon(
            Icons.warning_amber_rounded,
            size: 16,
            color: theme.colorScheme.error,
          ),
          const SizedBox(width: AssistantUiSpacing.sm),
          Expanded(
            child: Text(
              'Some arguments are too long to show here. The tool gets them '
              'in full.',
              style: theme.textTheme.bodySmall,
            ),
          ),
        ],
      ),
    ];
  }

  List<Widget> _buildArguments(BuildContext context) {
    final record = widget.record;
    final theme = Theme.of(context);
    final scheme = theme.colorScheme;
    return [
      Align(
        alignment: AlignmentDirectional.centerStart,
        child: TextButton.icon(
          key: const Key('approval_arguments_toggle'),
          onPressed: () =>
              setState(() => _argumentsExpanded = !_argumentsExpanded),
          icon: Icon(
            _argumentsExpanded ? Icons.expand_less : Icons.expand_more,
            size: 18,
          ),
          label: Text(_argumentsExpanded ? 'Hide arguments' : 'Show arguments'),
        ),
      ),
      if (_argumentsExpanded)
        Container(
          key: const Key('approval_arguments'),
          padding: const EdgeInsets.all(AssistantUiSpacing.sm),
          decoration: BoxDecoration(
            color: scheme.surfaceContainerHighest,
            borderRadius: BorderRadius.circular(AssistantUiSpacing.sm),
          ),
          child: Text(
            visibleText(
              const JsonEncoder.withIndent('  ').convert(record.arguments),
              keepNewlines: true,
            ),
            style: _mono(theme.textTheme.bodySmall),
          ),
        ),
    ];
  }

  Widget _buildButton(ApprovalDecision decision, {required bool enabled}) {
    final tool = visibleText(widget.record.toolName ?? 'tool');
    final (label, semantics) = switch (decision) {
      ApprovalDecision.allowOnce => ('Allow once', 'Allow $tool once'),
      ApprovalDecision.allowAlways => ('Always allow', 'Always allow $tool'),
      ApprovalDecision.rejectOnce => ('Reject once', 'Reject $tool once'),
      ApprovalDecision.rejectAlways => ('Always reject', 'Always reject $tool'),
    };
    final key = Key('approval_${decision.wire}');
    final onPressed = enabled ? () => _decide(decision) : null;
    final text = Text(label);
    final button = switch (decision) {
      ApprovalDecision.allowOnce => FilledButton(
        key: key,
        onPressed: onPressed,
        child: text,
      ),
      ApprovalDecision.rejectOnce => OutlinedButton(
        key: key,
        onPressed: onPressed,
        child: text,
      ),
      ApprovalDecision.allowAlways || ApprovalDecision.rejectAlways =>
        TextButton(key: key, onPressed: onPressed, child: text),
    };
    return Semantics(
      label: semantics,
      button: true,
      enabled: enabled,
      onTap: onPressed,
      excludeSemantics: true,
      child: button,
    );
  }

  // -- Receipt --

  Widget _buildReceipt(BuildContext context) {
    final record = widget.record;
    final theme = Theme.of(context);
    final scheme = theme.colorScheme;
    final (icon, title) = _receipt(record);
    final order = _order(record);
    final subject = [
      if (record.toolName case final tool?) visibleText(tool),
      if (order.isNotEmpty) _value(record.arguments[order.first]),
    ].join(' · ');
    final others = order.length - 1;
    final subjectStyle = theme.textTheme.bodySmall?.copyWith(
      color: scheme.onSurfaceVariant,
    );

    return Row(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Icon(icon, size: 18, color: scheme.onSurfaceVariant),
        const SizedBox(width: AssistantUiSpacing.sm),
        Expanded(
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Text(title, style: theme.textTheme.titleSmall),
              if (subject.isNotEmpty)
                Row(
                  children: [
                    Flexible(
                      child: Text(
                        subject,
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: subjectStyle,
                      ),
                    ),
                    // Outside the ellipsis, so a long value cannot hide it.
                    if (others > 0)
                      Text(
                        ' · +$others more argument${others == 1 ? '' : 's'}',
                        style: subjectStyle,
                      ),
                  ],
                ),
            ],
          ),
        ),
      ],
    );
  }

  static (IconData, String) _receipt(InteractionRecord record) {
    final rule = record.suggestedRule;
    String withRule(String text) =>
        rule == null ? text : '$text · ${visibleText(rule)}';
    return switch (record.status) {
      InteractionStatus.resolved => switch (record.decision) {
        ApprovalDecision.allowOnce => (
          Icons.check_circle_outline,
          'Allowed once',
        ),
        ApprovalDecision.allowAlways => (
          Icons.check_circle_outline,
          withRule('Always allowed'),
        ),
        ApprovalDecision.rejectOnce => (Icons.block, 'Rejected once'),
        ApprovalDecision.rejectAlways => (
          Icons.block,
          withRule('Always rejected'),
        ),
        null => (Icons.check_circle_outline, 'Answered'),
      },
      InteractionStatus.expired => (
        Icons.schedule,
        'Expired without an answer',
      ),
      InteractionStatus.cancelled => (Icons.cancel_outlined, 'Cancelled'),
      InteractionStatus.pending || InteractionStatus.submitting => (
        Icons.shield_outlined,
        'Approval needed',
      ),
    };
  }

  // -- Helpers --

  static const _summaryKeys = ['command', 'url', 'path', 'query', 'pattern'];
  static const _maxLines = 6;
  static const _maxListed = 30;

  /// Argument names in reading order: what usually says most about a call,
  /// then the other parameters, then what the tool does not declare.
  static List<String> _order(InteractionRecord record) {
    final unknown = record.unknownArguments.toSet();
    int rank(String name) {
      if (unknown.contains(name)) return _summaryKeys.length + 1;
      final index = _summaryKeys.indexOf(name);
      return index < 0 ? _summaryKeys.length : index;
    }

    return [
      for (var r = 0; r <= _summaryKeys.length + 1; r++)
        ...record.arguments.keys.where((name) => rank(name) == r),
    ];
  }

  static String _value(Object? value) =>
      _oneLine(value is String ? value : jsonEncode(value));

  static String _names(List<String> names) {
    final listed = _oneLine(names.take(_maxListed).join(', '));
    final more = names.length - _maxListed;
    return more > 0 ? '$listed and $more more' : listed;
  }

  /// What an "always" answer reaches, in words: a rule that is only a tool
  /// name does not look at the arguments.
  static String _coverage(String tool, String rule) => rule.contains('(')
      ? 'Covers $tool calls that match this rule.'
      : 'Covers every $tool call, with any arguments.';

  /// Only plain spaces and tabs are collapsed: any other break or space is
  /// part of what runs.
  static String _oneLine(String text) =>
      visibleText(text).replaceAll(RegExp(r'[ \t]+'), ' ');

  static String _countdown(Duration remaining) {
    if (remaining <= Duration.zero) return 'Expiring…';
    final minutes = remaining.inMinutes;
    final seconds = (remaining.inSeconds % 60).toString().padLeft(2, '0');
    return 'Expires in $minutes:$seconds';
  }

  static TextStyle? _mono(TextStyle? base) =>
      base?.copyWith(fontFamily: 'monospace');
}
