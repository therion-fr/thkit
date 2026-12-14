//! Lines, words and arguments of a Therion file, cut as Therion 6.4.1 cuts them.
//!
//! References: `thinput::read_line` (`thinput.cxx`), `thsplit_word` and `thsplit_args`
//! (`thparse.cxx`).

use std::ops::Range;

use encoding_rs::Encoding;

use crate::lines::{RawLine, logical_lines};

/// One logical line: physical lines joined by a trailing `\`, decoded with the encoding of the
/// file at that point.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogicalLine {
    /// Number of the last physical line of the logical line, from 1, as Therion reports it.
    pub number: usize,
    /// The text, without the line end, the trailing blanks and the joining backslashes.
    pub text: String,
}

/// Reads the logical lines of a file, one at a time, so that the caller can change the encoding
/// between two lines (command `encoding`). Empty lines and a line that the end of the file cuts
/// are skipped, as Therion skips them.
#[derive(Debug)]
pub struct LineReader<'a> {
    bytes: &'a [u8],
    lines: std::vec::IntoIter<RawLine>,
    encoding: &'static Encoding,
}

impl<'a> LineReader<'a> {
    /// A reader at the start of `bytes`, in UTF-8.
    #[must_use]
    pub fn new(bytes: &'a [u8]) -> Self {
        Self {
            bytes,
            lines: logical_lines(bytes).into_iter(),
            encoding: encoding_rs::UTF_8,
        }
    }

    /// Sets the encoding of the next lines from a Therion encoding name. Returns `false`, and keeps
    /// the current encoding, if the name is unknown.
    pub fn set_encoding(&mut self, name: &str) -> bool {
        match encoding_from_therion_name(name) {
            Some(encoding) => {
                self.encoding = encoding;
                true
            }
            None => false,
        }
    }
}

impl Iterator for LineReader<'_> {
    type Item = LogicalLine;

    fn next(&mut self) -> Option<LogicalLine> {
        loop {
            let line = self.lines.next()?;
            if line.dropped {
                return None;
            }
            if line.is_empty() && line.first == line.last {
                continue;
            }
            return Some(LogicalLine {
                number: line.last,
                text: decode_line(self.bytes, &line, self.encoding),
            });
        }
    }
}

/// The text of a logical line: its segments decoded one by one with `encoding`.
#[must_use]
pub fn decode_line(bytes: &[u8], line: &RawLine, encoding: &'static Encoding) -> String {
    line.segments
        .iter()
        .map(|segment| {
            let (text, _) = encoding.decode_without_bom_handling(&bytes[segment.bytes.clone()]);
            text.into_owned()
        })
        .collect()
}

/// Encodings that Therion 6.4.1 knows (`therion --print-encodings`), with their equivalent in the
/// Encoding Standard. ASCII and ISO-8859-1 decode as windows-1252, a superset of both.
const THERION_ENCODINGS: [(&str, &Encoding); 10] = [
    ("ascii", encoding_rs::WINDOWS_1252),
    ("cp1250", encoding_rs::WINDOWS_1250),
    ("cp1251", encoding_rs::WINDOWS_1251),
    ("cp1252", encoding_rs::WINDOWS_1252),
    ("cp1253", encoding_rs::WINDOWS_1253),
    ("iso8859-1", encoding_rs::WINDOWS_1252),
    ("iso8859-2", encoding_rs::ISO_8859_2),
    ("iso8859-5", encoding_rs::ISO_8859_5),
    ("iso8859-7", encoding_rs::ISO_8859_7),
    ("utf-8", encoding_rs::UTF_8),
];

/// The Therion name of an encoding, as Therion lists it (`iso8859-1`), in any case.
#[must_use]
pub fn therion_encoding_name(name: &str) -> Option<&'static str> {
    THERION_ENCODINGS
        .iter()
        .find(|(therion, _)| therion.eq_ignore_ascii_case(name))
        .map(|&(therion, _)| therion)
}

/// `true` if Therion writes `text` in the encoding of this Therion name. `ascii` and `iso8859-1`
/// decode as windows-1252, a superset: they hold fewer characters than it.
#[must_use]
pub fn therion_writes(name: &str, text: &str) -> bool {
    match name {
        "ascii" => text.is_ascii(),
        "iso8859-1" => text.chars().all(|character| u32::from(character) <= 0xFF),
        _ => true,
    }
}

/// The encoding that a Therion encoding name designates, in any case (`UTF-8`, `iso8859-2`…).
#[must_use]
pub fn encoding_from_therion_name(name: &str) -> Option<&'static Encoding> {
    THERION_ENCODINGS
        .iter()
        .find(|(therion, _)| therion.eq_ignore_ascii_case(name))
        .map(|&(_, encoding)| encoding)
}

fn is_blank(character: char) -> bool {
    u32::from(character) < 33
}

/// Splits a line into its first word (the command) and the rest, trimmed (`thsplit_word`).
#[must_use]
pub fn split_word(line: &str) -> (&str, &str) {
    let line = line.trim_start_matches(is_blank);
    let end = line.find(is_blank).unwrap_or(line.len());
    let (word, rest) = line.split_at(end);
    (word, rest.trim_matches(is_blank))
}

/// Splits the rest of a line into arguments (`thsplit_args`, rule S-04).
///
/// - `"…"` is one argument; `""` inside it stands for one quote.
/// - `[…]` is one argument; brackets nest.
/// - `#` at the start of an argument ends the line.
#[must_use]
pub fn split_args(rest: &str) -> Vec<String> {
    split_args_at(rest)
        .into_iter()
        .map(|(arg, _)| arg)
        .collect()
}

/// A command and its arguments, each with the character index where it starts in its line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandParts {
    /// The command: the first word.
    pub name: (String, usize),
    /// The arguments.
    pub args: Vec<(String, usize)>,
}

/// The command of a line, its character index, and its arguments with their character index
/// in `line` (rules S-03 and S-04). `None` if the line holds only blanks.
#[must_use]
pub fn command_parts(line: &str) -> Option<CommandParts> {
    let chars: Vec<char> = line.chars().collect();
    let start = chars.iter().position(|&character| !is_blank(character))?;
    let end = chars[start..]
        .iter()
        .position(|&character| is_blank(character))
        .map_or(chars.len(), |offset| start + offset);
    let name: String = chars[start..end].iter().collect();
    let rest: String = chars[end..].iter().collect();
    let args = split_args_at(&rest)
        .into_iter()
        .map(|(arg, index)| (arg, end + index))
        .collect();
    Some(CommandParts {
        name: (name, start),
        args,
    })
}

/// The class of a unit of text for [`token_ranges`]: the ASCII byte, or `0xff` for any other
/// unit. Every delimiter of Therion is ASCII, so bytes in any Therion encoding and the characters
/// that they decode to give the same classes at the same places of the tokens.
#[must_use]
pub fn ascii_class(unit: u32) -> u8 {
    u8::try_from(unit).ok().filter(u8::is_ascii).unwrap_or(0xff)
}

/// The ranges of the command and of each argument of a line, in units of `classes` (see
/// [`ascii_class`]): the same cut as [`command_parts`], quotes and brackets included in the range
/// of an argument. `None` if the line holds only blanks.
#[must_use]
pub fn token_ranges(classes: &[u8]) -> Option<(Range<usize>, Vec<Range<usize>>)> {
    let blank = |class: u8| class < 33;
    let start = classes.iter().position(|&class| !blank(class))?;
    let end = classes[start..]
        .iter()
        .position(|&class| blank(class))
        .map_or(classes.len(), |offset| start + offset);
    let mut args = Vec::new();
    let mut index = end;
    while index < classes.len() {
        let first = classes[index];
        if blank(first) {
            index += 1;
            continue;
        }
        let begin = index;
        match first {
            b'#' => break,
            b'"' => {
                index += 1;
                while index < classes.len() {
                    if classes[index] == b'"' {
                        if classes.get(index + 1) == Some(&b'"') {
                            index += 2;
                            continue;
                        }
                        index += 1;
                        break;
                    }
                    index += 1;
                }
            }
            b'[' => {
                let mut depth = 0_usize;
                while index < classes.len() {
                    let class = classes[index];
                    index += 1;
                    match class {
                        b'[' => depth += 1,
                        b']' => {
                            depth -= 1;
                            if depth == 0 {
                                break;
                            }
                        }
                        _ => {}
                    }
                }
            }
            _ => {
                while index < classes.len() && !blank(classes[index]) {
                    index += 1;
                }
            }
        }
        args.push(begin..index);
    }
    Some((start..end, args))
}

/// [`split_args`], with the character index in `rest` where each argument starts.
fn split_args_at(rest: &str) -> Vec<(String, usize)> {
    let mut args = Vec::new();
    let mut chars = rest.chars().enumerate().peekable();
    while let Some(&(index, first)) = chars.peek() {
        if is_blank(first) {
            chars.next();
            continue;
        }
        match first {
            '#' => break,
            '"' => {
                chars.next();
                let mut arg = String::new();
                while let Some((_, character)) = chars.next() {
                    if character == '"' {
                        if chars.peek().map(|&(_, next)| next) == Some('"') {
                            chars.next();
                            arg.push('"');
                            continue;
                        }
                        break;
                    }
                    arg.push(character);
                }
                args.push((arg, index));
            }
            '[' => {
                chars.next();
                let mut depth = 1;
                let mut arg = String::new();
                for (_, character) in chars.by_ref() {
                    match character {
                        '[' => depth += 1,
                        ']' => {
                            depth -= 1;
                            if depth == 0 {
                                break;
                            }
                        }
                        _ => {}
                    }
                    arg.push(character);
                }
                args.push((arg, index));
            }
            _ => {
                let mut arg = String::new();
                while let Some(&(_, character)) = chars.peek() {
                    if is_blank(character) {
                        break;
                    }
                    arg.push(character);
                    chars.next();
                }
                args.push((arg, index));
            }
        }
    }
    args
}

#[cfg(test)]
mod tests {
    use super::{LineReader, LogicalLine, split_args, split_word};

    fn lines(bytes: &[u8]) -> Vec<(usize, String)> {
        LineReader::new(bytes)
            .map(|LogicalLine { number, text }| (number, text))
            .collect()
    }

    #[test]
    fn skips_empty_lines_and_trims_ends() {
        assert_eq!(
            lines(b"a\r\n\n  \t\nb  \n"),
            [(1, "a".to_owned()), (4, "b".to_owned())]
        );
    }

    #[test]
    fn joins_backslash_lines() {
        assert_eq!(
            lines(b"input a\\\nb.th\nc\\\n\nd\n"),
            [
                (2, "input ab.th".to_owned()),
                (4, "c".to_owned()),
                (5, "d".to_owned())
            ]
        );
    }

    #[test]
    fn trims_trailing_bytes_above_127_as_therion_on_x86_64() {
        assert_eq!(
            lines("input café\n".as_bytes()),
            [(1, "input caf".to_owned())]
        );
        assert_eq!(
            lines("input é.th\n".as_bytes()),
            [(1, "input é.th".to_owned())]
        );
    }

    #[test]
    fn decodes_with_the_current_encoding() {
        let mut reader = LineReader::new(b"a \xe9t\xe9.th\nb \xe9t\xe9.th\n");
        assert_eq!(
            reader.next().map(|line| line.text),
            Some("a \u{fffd}t\u{fffd}.th".to_owned())
        );
        assert!(reader.set_encoding("iso8859-2"));
        assert_eq!(
            reader.next().map(|line| line.text),
            Some("b été.th".to_owned())
        );
        assert!(!reader.set_encoding("klingon"));
    }

    #[test]
    fn splits_the_command_word() {
        assert_eq!(split_word("  input  a b  "), ("input", "a b"));
        assert_eq!(split_word("endlayout"), ("endlayout", ""));
        assert_eq!(split_word(""), ("", ""));
    }

    #[test]
    fn splits_arguments_as_therion() {
        assert_eq!(split_args("a.th ### comment"), ["a.th"]);
        assert_eq!(split_args("a#b c"), ["a#b", "c"]);
        assert_eq!(
            split_args(r#""a b" "say ""hi""" """#),
            ["a b", r#"say "hi""#, ""]
        );
        assert_eq!(split_args("[1 [2] 3] x"), ["1 [2] 3", "x"]);
        assert_eq!(split_args("-o ../plan.pdf"), ["-o", "../plan.pdf"]);
        assert_eq!(split_args(""), Vec::<String>::new());
    }
}
