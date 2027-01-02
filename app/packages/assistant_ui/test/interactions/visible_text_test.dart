import 'package:assistant_ui/src/interactions/visible_text.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  group('a character that cannot be seen is written out', () {
    const hidden = {
      'bidirectional controls':
          '\u202a\u202b\u202c\u202d\u202e\u2066\u2067\u2068\u2069',
      'direction marks': '\u200e\u200f\u061c',
      'zero width': '\u200b\u2060\u2061\ufeff',
      'fillers and soft hyphen': '\u00ad\u034f\u115f\u3164\uffa0',
      'line separators': '\u2028\u2029',
      'delete and C1 controls': '\u007f\u0085\u009b',
    };

    for (final entry in hidden.entries) {
      test(entry.key, () {
        for (final rune in entry.value.runes) {
          final escape = '\\u${rune.toRadixString(16).padLeft(4, '0')}';
          expect(visibleText('a${String.fromCharCode(rune)}b'), 'a${escape}b');
        }
      });
    }

    test('beyond the basic plane', () {
      expect(visibleText('a\u{e0041}b'), r'a\u{e0041}b');
    });

    test('a joiner or selector where no text needs one', () {
      expect(visibleText('r\u200dm'), r'r\u200dm');
      expect(visibleText('r\u200cm'), r'r\u200cm');
      expect(visibleText('a\ufe0f'), r'a\ufe0f');
      expect(visibleText('a\u{e0100}'), r'a\u{e0100}');
      expect(
        visibleText('😀\u200dx'),
        '😀'
        r'\u200dx',
      );
    });

    test('tags after a black flag that do not name a subdivision', () {
      const flag = '🏴';
      const cancel = '\u{e007f}';
      String tags(String ascii) =>
          String.fromCharCodes(ascii.codeUnits.map((c) => 0xe0000 + c));
      String written(String hidden) =>
          hidden.runes.map((r) => '\\u{${r.toRadixString(16)}}').join();

      for (final hidden in [
        '${tags('ignoreit')}$cancel',
        '${tags('rm -rf')}$cancel',
        '${tags('GB')}$cancel',
        cancel,
        tags('gbsct'),
      ]) {
        expect(visibleText('$flag$hidden'), '$flag${written(hidden)}');
      }
      // Hidden text behind a real flag is written out; the flag stays.
      final real = '$flag${tags('gbsct')}$cancel';
      final extra = '${tags('rm')}$cancel';
      expect(visibleText('$real$extra'), '$real${written(extra)}');
      // Six letters and digits are the longest name.
      final longest = '$flag${tags('us1234')}$cancel';
      expect(visibleText(longest), longest);
    });

    test('a newline, unless the layout is kept', () {
      expect(visibleText('ok\rrm'), r'ok\rrm');
      expect(visibleText('ls\nrm'), r'ls\nrm');
      expect(visibleText('ls\nrm', keepNewlines: true), 'ls\nrm');
    });
  });

  test('ordinary text stays as it is', () {
    const ordinary = [
      'git status --short\t"naïve café" — e\u0301',
      'שלום עולם',
      'مرحبا',
      // Persian needs the non-joiner, Devanagari the joiner.
      'می\u200cخواهم',
      'क्\u200dष',
      // Emoji: a ZWJ sequence with a skin tone, a flag, a keycap, a tag flag.
      '👩🏽\u200d💻',
      '🏳\ufe0f\u200d🌈',
      '❤\ufe0f',
      '1\ufe0f\u20e3',
      '🏴\u{e0067}\u{e0062}\u{e0073}\u{e0063}\u{e0074}\u{e007f}',
      '葛\u{e0100}',
    ];

    for (final text in ordinary) {
      expect(visibleText(text), text);
    }
  });
}
