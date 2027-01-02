import 'package:assistant_api/assistant_api.dart';
import 'package:built_collection/built_collection.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';

import 'package:assistant_app/features/personas/personas_provider.dart';
import 'package:assistant_app/features/skills/skills_provider.dart';
import 'package:assistant_app/features/skills/skills_screen.dart';
import 'package:assistant_app/features/webhooks/webhooks_provider.dart';
import 'package:assistant_app/features/webhooks/webhooks_screen.dart';
import 'package:assistant_app/features/workflows/workflows_provider.dart';
import 'package:assistant_app/features/workflows/workflows_screen.dart';
import 'package:assistant_app/shared/theme/assistant_theme.dart';

import '../../support/contrast.dart';

void main() {
  final screens = <String, (Widget, List<String>)>{
    'skills': (const SkillsScreen(), ['Enabled', 'Disabled']),
    'webhooks': (const WebhooksScreen(), ['Active', 'Inactive']),
    'workflows': (const WorkflowsScreen(), ['Active', 'Inactive']),
  };

  for (final MapEntry(key: name, value: (screen, labels)) in screens.entries) {
    for (final theme in [assistantLightTheme(), assistantDarkTheme()]) {
      testWidgets('$name status chips pass AA in ${theme.brightness.name}', (
        tester,
      ) async {
        await tester.pumpWidget(
          ProviderScope(
            overrides: [
              skillsProvider.overrideWith(_FakeSkills.new),
              personasProvider.overrideWith(_FakePersonas.new),
              webhooksProvider.overrideWith(_FakeWebhooks.new),
              workflowsProvider.overrideWith(_FakeWorkflows.new),
            ],
            child: MaterialApp(theme: theme, home: screen),
          ),
        );
        await tester.pump();

        for (final label in labels) {
          final text = find.text(label);
          final chip = tester.widget<Container>(
            find.ancestor(of: text, matching: find.byType(Container)).first,
          );
          expect(
            contrastRatio(
              tester.widget<Text>(text).style!.color!,
              (chip.decoration! as BoxDecoration).color!,
            ),
            greaterThanOrEqualTo(4.5),
            reason: label,
          );
        }
      });
    }
  }
}

final _date = DateTime.utc(2026);

class _FakeSkills extends SkillsNotifier {
  @override
  Future<SkillsState> build() async => SkillsState(
    skills: [
      for (final enabled in [true, false])
        SkillEntryResponse(
          (b) => b
            ..name = 'skill-$enabled'
            ..description = ''
            ..enabled = enabled,
        ),
    ],
  );
}

class _FakePersonas extends PersonasNotifier {
  @override
  Future<PersonasState> build() async => const PersonasState();
}

class _FakeWebhooks extends WebhooksNotifier {
  @override
  Future<WebhooksState> build() async => WebhooksState(
    webhooks: [
      for (final active in [true, false])
        WebhookResponse(
          (b) => b
            ..id = '$active'
            ..name = 'hook-$active'
            ..url = 'https://example.com'
            ..active = active
            ..secret = 'secret'
            ..eventTypes = ListBuilder<String>(['message'])
            ..createdAt = _date
            ..updatedAt = _date,
        ),
    ],
  );
}

class _FakeWorkflows extends WorkflowsNotifier {
  @override
  Future<List<WorkflowSummary>> build() async => [
    for (final active in [true, false])
      WorkflowSummary(
        (b) => b
          ..id = '$active'
          ..name = 'flow-$active'
          ..description = ''
          ..active = active
          ..actionCount = 0
          ..edgeCount = 0
          ..maxSteps = 1
          ..maxVisitsPerNode = 1
          ..nodeCount = 1
          ..triggerCount = 0
          ..createdAt = _date
          ..updatedAt = _date,
      ),
  ];
}
