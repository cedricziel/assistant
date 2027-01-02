import 'package:assistant_app/shared/theme/assistant_colors.dart';
import 'package:assistant_ui/assistant_ui.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  test('AssistantColors.warning is the package warning token', () {
    expect(AssistantColors.warning, AssistantUiColors.warning);
  });
}
