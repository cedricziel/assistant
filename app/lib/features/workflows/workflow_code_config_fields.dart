import 'package:material_ui/material_ui.dart';

import '../../shared/theme/assistant_typography.dart';
import 'workflow_editor_model.dart';

/// The settings of a code step: its Python and the results it can read.
class CodeConfigFields extends StatelessWidget {
  const CodeConfigFields({
    super.key,
    required this.controller,
    this.sources = const [],
  });

  final TextEditingController controller;

  /// The other steps that record an output.
  final List<EditorNode> sources;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final codeStyle = AssistantTypography.codeEditor;

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        TextFormField(
          key: const ValueKey('code-step-field'),
          controller: controller,
          minLines: 8,
          maxLines: 16,
          keyboardType: TextInputType.multiline,
          style: codeStyle,
          // Keyboards must not rewrite what Python has to parse.
          autocorrect: false,
          enableSuggestions: false,
          smartDashesType: SmartDashesType.disabled,
          smartQuotesType: SmartQuotesType.disabled,
          autovalidateMode: AutovalidateMode.onUserInteraction,
          validator: (code) =>
              (code ?? '').trim().isEmpty ? 'Enter the code to run' : null,
          decoration: const InputDecoration(
            labelText: 'Python code',
            hintText: 'result = {"keys": list(trigger)}',
            helperText:
                'Set `result` to pass a value to later steps. `trigger` is '
                'the run payload; `steps` holds earlier results.',
            helperMaxLines: 3,
            border: OutlineInputBorder(),
            alignLabelWithHint: true,
            floatingLabelBehavior: FloatingLabelBehavior.always,
          ),
        ),
        if (sources.isNotEmpty) ...[
          const SizedBox(height: 12),
          Text(
            'Results of other steps, once they have run',
            style: theme.textTheme.labelMedium,
          ),
          const SizedBox(height: 4),
          for (final node in sources)
            SelectableText(
              'steps["${node.id}"]  (${node.label})',
              style: codeStyle.copyWith(
                color: theme.colorScheme.onSurfaceVariant,
              ),
            ),
        ],
      ],
    );
  }
}
