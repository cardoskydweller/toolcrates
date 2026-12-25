//! Text that a tool did not write (a file, a process name, a server's answer) can move the cursor, set the window
//! title, reorder a line or hide a part of it. These functions write each such character as a visible escape.

use std::fmt::Write;

/// `s` as one line: every hidden character is an escape (`\n`, `\r`, `\t`, `\u{1b}`, `\u{202e}`).
pub fn text(s: &str) -> String {
    escaped(s, &[], |out, c| out.extend(c.escape_default()))
}

/// [`text`] for text of several lines: newlines and tabs stay.
pub fn lines(s: &str) -> String {
    escaped(s, &['\n', '\t'], |out, c| out.extend(c.escape_default()))
}

/// [`text`], then cut to `max` characters, with the count of the characters that were cut.
pub fn text_cut(s: &str, max: usize) -> String {
    let shown = text(s);
    match shown.char_indices().nth(max) {
        None => shown,
        Some((at, _)) => format!("{}…(+{} chars)", &shown[..at], shown[at..].chars().count()),
    }
}

/// JSON text, as `serde_json` writes it (compact or pretty), with every hidden character as a `\uXXXX` escape (a
/// surrogate pair above U+FFFF). `serde_json` escapes only the characters below U+0020. In its output the others stand
/// only inside strings, so the result decodes to the same value. The newlines and tabs between the tokens stay.
pub fn json(json_text: &str) -> String {
    escaped(json_text, &['\n', '\t'], |out, c| {
        for unit in c.encode_utf16(&mut [0; 2]) {
            let _ = write!(out, "\\u{unit:04x}"); // a write to a String cannot fail
        }
    })
}

/// A character that drives a terminal, breaks a line or hides text, wherever it stands: a control character, a line or
/// paragraph separator, an annotation mark (U+FFF9–FFFB), or a Default_Ignorable_Code_Point (Unicode 17.0.0), which
/// includes every bidi control. The five that `marked` judges by their place are not here: U+00AD, U+200C, U+200D,
/// U+FE0E and U+FE0F.
fn hidden(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{34f}' | '\u{61c}' | '\u{115f}' | '\u{1160}' | '\u{17b4}' | '\u{17b5}' | '\u{180b}'..='\u{180f}'
            | '\u{200b}' | '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{3164}'
            | '\u{fe00}'..='\u{fe0d}' | '\u{feff}' | '\u{ffa0}' | '\u{fff0}'..='\u{fffb}' | '\u{1bca0}'..='\u{1bca3}'
            | '\u{1d173}'..='\u{1d17a}' | '\u{e0000}'..='\u{e0fff}')
}

/// Each character of `s`, with whether it is written as an escape: the `hidden` ones, and these where they carry no
/// meaning. A joiner (U+200C, U+200D) shapes emoji sequences and Persian and Indic words, U+FE0E and U+FE0F pick the
/// form of an emoji, and a soft hyphen (U+00AD) marks where a word may break, so one of them alone stays.
/// - One that directly follows another of them, or a selector U+FE00–FE0D, is written: a run carries hidden data. A
///   U+200D after a U+FE0E or U+FE0F is a real emoji sequence, and stays.
/// - A joiner with nothing to join is written: at the start, or after an ASCII character, a blank (U+2800, the braille
///   blank, too) or a character that was written.
fn marked(s: &str) -> impl Iterator<Item = (char, bool)> + '_ {
    let (mut after_shaping, mut after_emoji_form, mut nothing_to_join) = (false, false, true);
    s.chars().map(move |c| {
        let joiner = matches!(c, '\u{200c}' | '\u{200d}');
        let shaping = joiner || matches!(c, '\u{ad}' | '\u{fe00}'..='\u{fe0f}');
        let written = hidden(c)
            || (joiner && nothing_to_join)
            || (shaping && after_shaping && !(c == '\u{200d}' && after_emoji_form));
        after_shaping = shaping;
        after_emoji_form = matches!(c, '\u{fe0e}' | '\u{fe0f}');
        nothing_to_join = written || c.is_ascii() || c.is_whitespace() || c == '\u{2800}';
        (c, written)
    })
}

fn escaped(s: &str, keep: &[char], escape: impl Fn(&mut String, char)) -> String {
    let mut out = String::with_capacity(s.len());
    for (c, written) in marked(s) {
        if written && !keep.contains(&c) {
            escape(&mut out, c)
        } else {
            out.push(c)
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json as value};

    /// A character that must never reach the terminal raw, whatever stands beside it.
    fn raw(s: &str) -> usize {
        s.chars().filter(|&c| hidden(c)).count()
    }

    #[test]
    fn control_c1_bidi_and_zero_width_characters_become_visible_escapes() {
        assert_eq!(
            text("a\u{1b}[2Jb\u{7}\u{7f}\u{9b}31m"),
            "a\\u{1b}[2Jb\\u{7}\\u{7f}\\u{9b}31m"
        );
        assert_eq!(text("a\nb\rc\td"), "a\\nb\\rc\\td");
        assert_eq!(
            text("opted_\u{202e}tuo\u{200b}\u{feff}"),
            "opted_\\u{202e}tuo\\u{200b}\\u{feff}"
        );
        assert_eq!(
            text("a\u{2028}b\u{2029}c\u{e0041}d"),
            "a\\u{2028}b\\u{2029}c\\u{e0041}d"
        );
        assert_eq!(
            text("plain é ✓ naïve 🦀 'q' \"q\" \\"),
            "plain é ✓ naïve 🦀 'q' \"q\" \\"
        );
    }

    /// The count comes from Unicode's DerivedCoreProperties.txt, not from this file: README, "The crates of v0.4.0".
    #[test]
    fn the_hidden_set_is_the_one_that_unicode_gives() {
        assert_eq!(
            (0..=0x10ffff)
                .filter_map(char::from_u32)
                .filter(|&c| hidden(c))
                .count(),
            4239
        );
        for (first, last) in [
            ('\u{200e}', '\u{200f}'),
            ('\u{2028}', '\u{202e}'),
            ('\u{2060}', '\u{206f}'),
            ('\u{fe00}', '\u{fe0d}'),
            ('\u{fff0}', '\u{fffb}'),
            ('\u{180b}', '\u{180f}'),
            ('\u{e0000}', '\u{e0fff}'),
        ] {
            assert!(hidden(first) && hidden(last), "{first:?} {last:?}");
        }
        for text in [
            '\u{200a}', '\u{2010}', '\u{2027}', '\u{202f}', '\u{205f}', '\u{2070}', '\u{fffc}',
            '\u{fffd}',
        ] {
            assert!(!hidden(text), "{text:?}");
        }
    }

    #[test]
    fn no_character_reaches_the_output_raw_in_any_function() {
        for c in (0..=0x10ffff).filter_map(char::from_u32) {
            let s = format!("é{c}é");
            assert_eq!(raw(&text(&s)), 0, "{c:?}");
            assert_eq!(raw(&lines(&s).replace(['\n', '\t'], "")), 0, "{c:?}");
            let v = Value::String(s);
            let shown = json(&v.to_string());
            assert_eq!(raw(&shown), 0, "{c:?}");
            assert_eq!(serde_json::from_str::<Value>(&shown).unwrap(), v, "{c:?}");
        }
    }

    #[test]
    fn lines_keeps_newlines_and_tabs_only() {
        assert_eq!(lines("a\n\tb\r\u{1b}"), "a\n\tb\\r\\u{1b}");
    }

    #[test]
    fn a_cut_counts_the_escaped_characters_that_it_removed() {
        assert_eq!(text_cut("abcdef", 4), "abcd…(+2 chars)");
        assert_eq!(text_cut("abcd", 4), "abcd");
        assert_eq!(text_cut("éé\u{1b}", 2), "éé…(+6 chars)");
    }

    #[test]
    fn characters_that_shape_emoji_and_words_stay() {
        for kept in [
            "👩\u{200d}💻",
            "👨\u{200d}👩\u{200d}👧",
            "1\u{fe0f}\u{20e3}",
            "❤\u{fe0f}",
            "1\u{fe0e}",
            "❤\u{fe0f}\u{200d}🔥",
            "👁\u{fe0f}\u{200d}🗨\u{fe0f}",
            "می\u{200c}خواهم",
            "co\u{ad}operate",
        ] {
            assert_eq!(text(kept), kept);
            assert_eq!(json(&value!(kept).to_string()), value!(kept).to_string());
        }
    }

    #[test]
    fn a_run_of_shaping_characters_is_written() {
        for second in ['\u{fe0f}', '\u{fe0e}', '\u{200c}', '\u{ad}'] {
            let escape = second.escape_unicode();
            assert_eq!(
                text(&format!("❤\u{fe0f}{second}")),
                format!("❤\u{fe0f}{escape}")
            );
        }
        assert_eq!(
            text("é\u{200d}\u{200d}\u{200c}b"),
            "é\u{200d}\\u{200d}\\u{200c}b"
        );
        assert_eq!(
            text("😀\u{fe01}\u{ad}\u{fe02}"),
            "😀\\u{fe01}\\u{ad}\\u{fe02}"
        );
        assert_eq!(
            text("❤\u{fe0f}\u{200d}\u{fe0f}\u{200d}\u{fe0f}"),
            "❤\u{fe0f}\u{200d}\\u{fe0f}\\u{200d}\\u{fe0f}"
        );
        assert_eq!(
            json(&value!("é\u{200d}\u{200d}").to_string()),
            "\"é\u{200d}\\u200d\""
        );
    }

    #[test]
    fn a_joiner_with_nothing_to_join_is_written() {
        assert_eq!(text("\u{200d}name"), "\\u{200d}name");
        assert_eq!(text("a\u{200d}b"), "a\\u{200d}b");
        assert_eq!(
            text("x\u{a0}\u{200c}\u{2800}\u{200c}"),
            "x\u{a0}\\u{200c}\u{2800}\\u{200c}"
        );
        assert_eq!(text("é\u{202e}\u{200d}"), "é\\u{202e}\\u{200d}");
    }

    #[test]
    fn json_text_decodes_to_the_same_value_compact_and_pretty() {
        let stored =
            "a\u{7f}b\u{9b}c\u{202e}d\u{e0041}e \"q\" \\\u{202e} \n\t\u{1b} 👩\u{200d}💻 é";
        let v = value!({stored: [stored, 1, null]});
        let shown = json(&v.to_string());
        assert!(
            shown.contains(r"a\u007fb\u009bc\u202ed\udb40\udc41e"),
            "{shown}"
        );
        assert!(shown.contains("👩\u{200d}💻 é"), "{shown}");
        assert_eq!(serde_json::from_str::<Value>(&shown).unwrap(), v);

        let pretty = json(&serde_json::to_string_pretty(&v).unwrap());
        assert_eq!(pretty.lines().count(), 7, "{pretty}");
        assert_eq!(serde_json::from_str::<Value>(&pretty).unwrap(), v);
    }
}
