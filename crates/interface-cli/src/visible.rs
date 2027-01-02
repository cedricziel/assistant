//! Text as a person must read it before approving it.
//!
//! Characters that draw nothing, reorder what is around them or steer the
//! terminal are written out as `\u202e`. Ordinary text is left alone,
//! including right-to-left scripts, the joiners that Arabic and Indic writing
//! need, and emoji sequences. The web card follows the same rules in
//! `visible_text.dart`.

/// `text` with every unseen character written out. With `keep_newlines` a
/// newline stays one; without, it is written out too.
pub fn visible(text: &str, keep_newlines: bool) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    for (i, &c) in chars.iter().enumerate() {
        match c {
            '\n' if keep_newlines => out.push('\n'),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push('\t'),
            c if c.is_control() || (is_ignorable(c) && !belongs_to_text(&chars, i)) => {
                let code = u32::from(c);
                if code > 0xffff {
                    out.push_str(&format!("\\u{{{code:x}}}"));
                } else {
                    out.push_str(&format!("\\u{code:04x}"));
                }
            }
            c => out.push(c),
        }
    }
    out
}

/// Unicode's default-ignorable code points, plus the line separators.
fn is_ignorable(c: char) -> bool {
    matches!(
        u32::from(c),
        0xad | 0x34f
            | 0x61c
            | 0x115f..=0x1160
            | 0x17b4..=0x17b5
            | 0x180b..=0x180f
            | 0x200b..=0x200f
            | 0x2028..=0x202e
            | 0x2060..=0x206f
            | 0x3164
            | 0xfe00..=0xfe0f
            | 0xfeff
            | 0xffa0
            | 0xfff0..=0xfffb
            | 0x1bca0..=0x1bca3
            | 0x1d173..=0x1d17a
            | 0xe0000..=0xe0fff
    )
}

/// Whether the ignorable character at `i` does its ordinary job there.
fn belongs_to_text(chars: &[char], i: usize) -> bool {
    let at = |j: usize| chars.get(j).copied().unwrap_or('\0');
    let before = i.checked_sub(1).map_or('\0', at);
    let after = at(i + 1);
    match u32::from(chars[i]) {
        // Zero-width non-joiner and joiner.
        0x200c => joins(before) && joins(after),
        0x200d => {
            let after_emoji =
                is_pictograph(before) || matches!(before, '\u{1f3fb}'..='\u{1f3ff}' | '\u{fe0f}');
            (joins(before) && joins(after))
                || is_virama(before)
                || (after_emoji && is_pictograph(after))
        }
        // Variation selectors: emoji or text style, and ideograph variants.
        0xfe0e | 0xfe0f => {
            let keycap = after == '\u{20e3}' && matches!(before, '#' | '*' | '0'..='9');
            keycap || is_pictograph(before) || is_ideograph(before)
        }
        0xfe00..=0xfe0d | 0xe0100..=0xe01ef => is_ideograph(before),
        0x180b..=0x180f => matches!(before, '\u{1820}'..='\u{18af}'),
        0xe0020..=0xe007f => in_flag(chars, i),
        _ => false,
    }
}

/// Letters of scripts whose shaping the joiners control.
fn joins(c: char) -> bool {
    !is_ignorable(c)
        && matches!(
            u32::from(c),
            0x620..=0xdff | 0x1820..=0x18af | 0xfb50..=0xfdff | 0xfe70..=0xfefc
        )
}

fn is_virama(c: char) -> bool {
    matches!(
        u32::from(c),
        0x94d | 0x9cd | 0xa4d | 0xacd | 0xb4d | 0xbcd | 0xc4d | 0xccd | 0xd4d | 0xdca
    )
}

fn is_pictograph(c: char) -> bool {
    matches!(
        u32::from(c),
        0xa9 | 0xae
            | 0x203c
            | 0x2049
            | 0x2122
            | 0x2139
            | 0x2194..=0x21aa
            | 0x2300..=0x23ff
            | 0x25a0..=0x27bf
            | 0x2900..=0x297f
            | 0x2b00..=0x2bff
            | 0x3030
            | 0x303d
            | 0x3297
            | 0x3299
            | 0x1f000..=0x1faff
    )
}

fn is_ideograph(c: char) -> bool {
    matches!(u32::from(c), 0x3400..=0x9fff | 0xf900..=0xfaff | 0x20000..=0x3ffff)
}

/// A tag draws only as part of a subdivision flag: a black flag, up to six
/// tag letters or digits, then the cancel tag. Any other tags after a flag
/// would be hidden text.
fn in_flag(chars: &[char], i: usize) -> bool {
    let is_tag = |c: &char| matches!(c, '\u{e0020}'..='\u{e007f}');
    let is_name = |c: &char| matches!(c, '\u{e0030}'..='\u{e0039}' | '\u{e0061}'..='\u{e007a}');
    let Some(flag) = chars[..i].iter().rposition(|c| !is_tag(c)) else {
        return false;
    };
    let name = &chars[flag + 1..];
    let len = name.iter().take(6).take_while(|c| is_name(c)).count();
    chars[flag] == '\u{1f3f4}'
        && len > 0
        && name.get(len) == Some(&'\u{e007f}')
        && i <= flag + 1 + len
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unseen_characters_are_written_out() {
        let hidden = [
            "\u{202a}\u{202b}\u{202c}\u{202d}\u{202e}\u{2066}\u{2067}\u{2068}\u{2069}",
            "\u{200e}\u{200f}\u{61c}\u{200b}\u{2060}\u{feff}\u{ad}\u{3164}",
            "\u{2028}\u{2029}\u{7f}\u{85}\u{9b}\u{1b}",
        ];
        for c in hidden.concat().chars() {
            let written = format!("a\\u{:04x}b", u32::from(c));
            assert_eq!(visible(&format!("a{c}b"), true), written, "{c:?}");
        }
        assert_eq!(visible("a\u{e0041}b", true), "a\\u{e0041}b");
        assert_eq!(visible("r\u{200d}m", true), "r\\u200dm");
        assert_eq!(visible("r\u{200c}m", true), "r\\u200cm");
        assert_eq!(visible("a\u{fe0f}", true), "a\\ufe0f");
        assert_eq!(visible("ls\nrm\r", false), "ls\\nrm\\r");
        assert_eq!(visible("ls\nrm", true), "ls\nrm");
    }

    #[test]
    fn tags_after_a_black_flag_that_name_no_subdivision_are_written_out() {
        let flag = "\u{1f3f4}";
        let cancel = '\u{e007f}';
        let tags = |ascii: &str| -> String {
            ascii
                .bytes()
                .filter_map(|b| char::from_u32(0xe0000 + u32::from(b)))
                .collect()
        };
        let written = |hidden: &str| -> String {
            hidden
                .chars()
                .map(|c| format!("\\u{{{:x}}}", u32::from(c)))
                .collect()
        };

        for hidden in [
            format!("{}{cancel}", tags("ignoreit")),
            format!("{}{cancel}", tags("rm -rf")),
            format!("{}{cancel}", tags("GB")),
            cancel.to_string(),
            tags("gbsct"),
        ] {
            let shown = visible(&format!("{flag}{hidden}"), false);
            assert_eq!(shown, format!("{flag}{}", written(&hidden)));
        }
        // Hidden text behind a real flag is written out; the flag stays.
        let real = format!("{flag}{}{cancel}", tags("gbsct"));
        let extra = format!("{}{cancel}", tags("rm"));
        assert_eq!(
            visible(&format!("{real}{extra}"), false),
            format!("{real}{}", written(&extra))
        );
        // Six letters and digits are the longest name.
        let longest = format!("{flag}{}{cancel}", tags("us1234"));
        assert_eq!(visible(&longest, false), longest);
    }

    #[test]
    fn ordinary_text_stays_as_it_is() {
        for text in [
            "git status\t\"naïve café\" e\u{301}",
            "שלום עולם مرحبا",
            "می\u{200c}خواهم क्\u{200d}ष",
            "👩🏽\u{200d}💻 🏳\u{fe0f}\u{200d}🌈 ❤\u{fe0f} 1\u{fe0f}\u{20e3} 葛\u{e0100}",
            "🏴\u{e0067}\u{e0062}\u{e0073}\u{e0063}\u{e0074}\u{e007f}",
        ] {
            assert_eq!(visible(text, false), text);
        }
    }
}
