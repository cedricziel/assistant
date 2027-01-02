/// [text] as a person must read it before approving it: characters that draw
/// nothing, or reorder what is around them, are written out as `\u202e`.
///
/// Ordinary text is left alone, including right-to-left scripts, the joiners
/// that Arabic and Indic writing need, and emoji sequences. With
/// [keepNewlines] a newline stays one; without, it is written out, so that a
/// second command cannot read as arguments of the first.
String visibleText(String text, {bool keepNewlines = false}) {
  final runes = text.runes.toList(growable: false);
  final out = StringBuffer();
  for (var i = 0; i < runes.length; i++) {
    final rune = runes[i];
    if (rune == 0x0a) {
      out.write(keepNewlines ? '\n' : r'\n');
    } else if (_isHidden(runes, i)) {
      final hex = rune.toRadixString(16).padLeft(4, '0');
      out.write(
        rune > 0xffff
            ? '\\u{$hex}'
            : rune == 0x0d
            ? r'\r'
            : '\\u$hex',
      );
    } else {
      out.writeCharCode(rune);
    }
  }
  return out.toString();
}

bool _isHidden(List<int> runes, int i) {
  final rune = runes[i];
  if (rune == 0x09) return false;
  if (rune < 0x20 || _in(rune, 0x7f, 0x9f)) return true;
  return _isIgnorable(rune) && !_belongsToText(runes, i);
}

bool _in(int rune, int from, int to) => rune >= from && rune <= to;

/// Unicode's default-ignorable code points, plus the line separators.
bool _isIgnorable(int r) =>
    r == 0xad ||
    r == 0x34f ||
    r == 0x61c ||
    _in(r, 0x115f, 0x1160) ||
    _in(r, 0x17b4, 0x17b5) ||
    _in(r, 0x180b, 0x180f) ||
    _in(r, 0x200b, 0x200f) ||
    _in(r, 0x2028, 0x202e) ||
    _in(r, 0x2060, 0x206f) ||
    r == 0x3164 ||
    _in(r, 0xfe00, 0xfe0f) ||
    r == 0xfeff ||
    r == 0xffa0 ||
    _in(r, 0xfff0, 0xfffb) ||
    _in(r, 0x1bca0, 0x1bca3) ||
    _in(r, 0x1d173, 0x1d17a) ||
    _in(r, 0xe0000, 0xe0fff);

/// Whether the ignorable character at [i] does its ordinary job there.
bool _belongsToText(List<int> runes, int i) {
  final rune = runes[i];
  final before = i > 0 ? runes[i - 1] : 0;
  final after = i + 1 < runes.length ? runes[i + 1] : 0;

  // Zero-width non-joiner and joiner.
  if (rune == 0x200c || rune == 0x200d) {
    if (_joins(before) && _joins(after)) return true;
    if (rune == 0x200c) return false;
    final afterEmoji =
        _isPictograph(before) ||
        _in(before, 0x1f3fb, 0x1f3ff) ||
        before == 0xfe0f;
    return _isVirama(before) || (afterEmoji && _isPictograph(after));
  }
  // Variation selectors: emoji or text style, and ideograph variants.
  if (rune == 0xfe0e || rune == 0xfe0f) {
    final keycap =
        after == 0x20e3 &&
        (before == 0x23 || before == 0x2a || _in(before, 0x30, 0x39));
    return keycap || _isPictograph(before) || _isIdeograph(before);
  }
  if (_in(rune, 0xfe00, 0xfe0d) || _in(rune, 0xe0100, 0xe01ef)) {
    return _isIdeograph(before);
  }
  if (_in(rune, 0x180b, 0x180f)) return _in(before, 0x1820, 0x18af);
  if (_isTag(rune)) return _inFlag(runes, i);
  return false;
}

/// Letters of scripts whose shaping the joiners control.
bool _joins(int r) =>
    !_isIgnorable(r) &&
    (_in(r, 0x0620, 0x06ff) ||
        _in(r, 0x0700, 0x08ff) ||
        _in(r, 0x0900, 0x0dff) ||
        _in(r, 0x1820, 0x18af) ||
        _in(r, 0xfb50, 0xfdff) ||
        _in(r, 0xfe70, 0xfefc));

bool _isVirama(int r) => const {
  0x094d,
  0x09cd,
  0x0a4d,
  0x0acd,
  0x0b4d,
  0x0bcd,
  0x0c4d,
  0x0ccd,
  0x0d4d,
  0x0dca,
}.contains(r);

bool _isPictograph(int r) =>
    r == 0xa9 ||
    r == 0xae ||
    r == 0x203c ||
    r == 0x2049 ||
    r == 0x2122 ||
    r == 0x2139 ||
    _in(r, 0x2194, 0x21aa) ||
    _in(r, 0x2300, 0x23ff) ||
    _in(r, 0x25a0, 0x27bf) ||
    _in(r, 0x2900, 0x297f) ||
    _in(r, 0x2b00, 0x2bff) ||
    r == 0x3030 ||
    r == 0x303d ||
    r == 0x3297 ||
    r == 0x3299 ||
    _in(r, 0x1f000, 0x1faff);

bool _isIdeograph(int r) =>
    _in(r, 0x3400, 0x9fff) ||
    _in(r, 0xf900, 0xfaff) ||
    _in(r, 0x20000, 0x3ffff);

bool _isTag(int r) => _in(r, 0xe0020, 0xe007f);

/// A tag draws only as part of a subdivision flag: a black flag, up to six
/// tag letters or digits, then the cancel tag. Any other tags after a flag
/// would be hidden text.
bool _inFlag(List<int> runes, int i) {
  var start = i;
  while (start > 0 && _isTag(runes[start - 1])) {
    start--;
  }
  if (start == 0 || runes[start - 1] != 0x1f3f4) return false;
  var end = start;
  while (end < runes.length && end - start < 6 && _isTagName(runes[end])) {
    end++;
  }
  return end > start && end < runes.length && runes[end] == 0xe007f && i <= end;
}

/// A tag digit or small letter.
bool _isTagName(int r) => _in(r, 0xe0030, 0xe0039) || _in(r, 0xe0061, 0xe007a);
