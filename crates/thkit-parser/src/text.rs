//! Lines, words and arguments of a Therion file, cut as Therion 6.4.1 cuts them.
//!
//! References: `thinput::read_line` (`thinput.cxx`), `thsplit_word` and `thsplit_args`
//! (`thparse.cxx`).

use encoding_rs::Encoding;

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
/// between two lines (command `encoding`).
#[derive(Debug)]
pub struct LineReader<'a> {
    rest: &'a [u8],
    number: usize,
    encoding: &'static Encoding,
}

impl<'a> LineReader<'a> {
    /// A reader at the start of `bytes`, in UTF-8.
    #[must_use]
    pub fn new(bytes: &'a [u8]) -> Self {
        Self {
            rest: bytes,
            number: 0,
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

    /// Next physical line, trimmed at the end as Therion trims it (rule S-01).
    fn physical_line(&mut self) -> Option<&'a [u8]> {
        if self.rest.is_empty() {
            return None;
        }
        let (line, rest) = match self.rest.iter().position(|&byte| byte == b'\n') {
            Some(end) => (&self.rest[..end], &self.rest[end + 1..]),
            None => (self.rest, &self.rest[self.rest.len()..]),
        };
        self.rest = rest;
        self.number += 1;
        // Therion compares a signed `char` with 33 on x86-64: bytes 128 to 255 are negative, so
        // they are trimmed like blanks.
        let kept = line
            .iter()
            .rposition(|&byte| (33..128).contains(&byte))
            .map_or(0, |last| last + 1);
        Some(&line[..kept])
    }

    fn decode(&self, bytes: &[u8]) -> String {
        let (text, _) = self.encoding.decode_without_bom_handling(bytes);
        text.into_owned()
    }
}

impl Iterator for LineReader<'_> {
    type Item = LogicalLine;

    fn next(&mut self) -> Option<LogicalLine> {
        let mut joined: Option<Vec<u8>> = None;
        loop {
            let Some(line) = self.physical_line() else {
                // End of file inside a joined line: Therion drops it.
                return None;
            };
            if line.is_empty() && joined.is_none() {
                continue;
            }
            if let Some(head) = line.strip_suffix(b"\\") {
                joined.get_or_insert_with(Vec::new).extend_from_slice(head);
                continue;
            }
            let bytes = match joined {
                Some(mut head) => {
                    head.extend_from_slice(line);
                    head
                }
                None => line.to_vec(),
            };
            return Some(LogicalLine {
                number: self.number,
                text: self.decode(&bytes),
            });
        }
    }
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
    let mut args = Vec::new();
    let mut chars = rest.chars().peekable();
    while let Some(&first) = chars.peek() {
        if is_blank(first) {
            chars.next();
            continue;
        }
        match first {
            '#' => break,
            '"' => {
                chars.next();
                let mut arg = String::new();
                while let Some(character) = chars.next() {
                    if character == '"' {
                        if chars.peek() == Some(&'"') {
                            chars.next();
                            arg.push('"');
                            continue;
                        }
                        break;
                    }
                    arg.push(character);
                }
                args.push(arg);
            }
            '[' => {
                chars.next();
                let mut depth = 1;
                let mut arg = String::new();
                for character in chars.by_ref() {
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
                args.push(arg);
            }
            _ => {
                let mut arg = String::new();
                while let Some(&character) = chars.peek() {
                    if is_blank(character) {
                        break;
                    }
                    arg.push(character);
                    chars.next();
                }
                args.push(arg);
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
