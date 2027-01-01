import 'package:flutter/widgets.dart';

/// Shortens [text] to [maxLength] visible characters, ending in an ellipsis
/// when something was cut. Never splits an emoji or a combined character.
String ellipsize(String text, int maxLength) {
  final characters = text.characters;
  if (characters.length <= maxLength) return text;
  return '${characters.take(maxLength - 1)}…';
}
