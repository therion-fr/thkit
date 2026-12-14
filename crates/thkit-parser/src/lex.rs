//! Lossless lexer of a Therion file (rules P-01 and P-02 of `docs/specs/spec-parseur.md`).
//!
//! Every byte of the file belongs to one token, and the tokens, put end to end, give the file
//! back. The tokens carry no meaning of their own: the meaning of a line follows Therion
//! (rule P-03, module [`crate::text`]). The tree does not use them: it rewrites a file from its
//! lines ([`crate::lines`]) and computes positions from the decoded text. The tokens are for a
//! tool that needs the detail of a line, such as an editor or a visitor of the tree (#6).

use std::ops::Range;

/// Kind of a token (rule P-02).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TokenKind {
    /// `\n`.
    Newline,
    /// Bytes below 33, except `\n`.
    Blank,
    /// From `#` at the start of a token to the end of the physical line.
    Comment,
    /// From `"` to its closing `"` (`""` stands for one quote), on one physical line.
    Quoted,
    /// From `[` to the `]` that balances it, on one physical line.
    Bracketed,
    /// A `\` followed only by bytes that Therion trims, up to the end of the line: it joins the
    /// next line (rule S-02).
    Continuation,
    /// Any other run of bytes, up to a blank or a line end.
    Word,
}

/// One token: its kind and its bytes in the file.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Token {
    /// Kind of the token.
    pub kind: TokenKind,
    /// Bytes of the token in the file.
    pub span: Range<usize>,
}

/// `true` for a byte that Therion trims at the end of a line (rule S-01).
#[must_use]
pub fn is_trimmed(byte: u8) -> bool {
    !(33..128).contains(&byte)
}

/// The tokens of a file.
#[must_use]
pub fn tokens(bytes: &[u8]) -> Vec<Token> {
    let mut tokens = Vec::new();
    let mut start = 0;
    while start < bytes.len() {
        let (kind, end) = token_at(bytes, start);
        tokens.push(Token {
            kind,
            span: start..end,
        });
        start = end;
    }
    tokens
}

/// End of the physical line that holds `from`: the index of its `\n`, or the end of the file.
fn line_end(bytes: &[u8], from: usize) -> usize {
    bytes[from..]
        .iter()
        .position(|&byte| byte == b'\n')
        .map_or(bytes.len(), |offset| from + offset)
}

fn token_at(bytes: &[u8], start: usize) -> (TokenKind, usize) {
    let end_of_line = line_end(bytes, start);
    match bytes[start] {
        b'\n' => (TokenKind::Newline, start + 1),
        byte if byte < 33 => {
            let end = bytes[start..end_of_line]
                .iter()
                .position(|&byte| byte >= 33)
                .map_or(end_of_line, |offset| start + offset);
            (TokenKind::Blank, end)
        }
        b'#' => (TokenKind::Comment, end_of_line),
        b'"' => (TokenKind::Quoted, quoted_end(bytes, start, end_of_line)),
        b'[' => (
            TokenKind::Bracketed,
            bracketed_end(bytes, start, end_of_line),
        ),
        b'\\'
            if bytes[start + 1..end_of_line]
                .iter()
                .all(|&byte| is_trimmed(byte)) =>
        {
            (TokenKind::Continuation, end_of_line)
        }
        _ => {
            let end = bytes[start..end_of_line]
                .iter()
                .position(|&byte| byte < 33)
                .map_or(end_of_line, |offset| start + offset);
            (TokenKind::Word, end)
        }
    }
}

fn quoted_end(bytes: &[u8], start: usize, end_of_line: usize) -> usize {
    let mut index = start + 1;
    while index < end_of_line {
        if bytes[index] == b'"' {
            if bytes.get(index + 1) == Some(&b'"') && index + 1 < end_of_line {
                index += 2;
                continue;
            }
            return index + 1;
        }
        index += 1;
    }
    end_of_line
}

fn bracketed_end(bytes: &[u8], start: usize, end_of_line: usize) -> usize {
    let mut depth = 0_usize;
    for (index, &byte) in bytes.iter().enumerate().take(end_of_line).skip(start) {
        match byte {
            b'[' => depth += 1,
            b']' => {
                depth -= 1;
                if depth == 0 {
                    return index + 1;
                }
            }
            _ => {}
        }
    }
    end_of_line
}

#[cfg(test)]
mod tests {
    use super::{TokenKind, tokens};
    use proptest::prelude::*;

    fn kinds(bytes: &[u8]) -> Vec<(TokenKind, &str)> {
        tokens(bytes)
            .into_iter()
            .map(|token| {
                (
                    token.kind,
                    std::str::from_utf8(&bytes[token.span]).unwrap_or("?"),
                )
            })
            .collect()
    }

    #[test]
    fn cuts_a_line_into_tokens() {
        use TokenKind::{Blank, Bracketed, Comment, Continuation, Newline, Quoted, Word};
        assert_eq!(
            kinds(b"fix 1 [0 0 \"a\"] \"x \"\"y\"\" z\" # note\r\ndata \\  \n"),
            [
                (Word, "fix"),
                (Blank, " "),
                (Word, "1"),
                (Blank, " "),
                (Bracketed, "[0 0 \"a\"]"),
                (Blank, " "),
                (Quoted, "\"x \"\"y\"\" z\""),
                (Blank, " "),
                (Comment, "# note\r"),
                (Newline, "\n"),
                (Word, "data"),
                (Blank, " "),
                (Continuation, "\\  "),
                (Newline, "\n"),
            ]
        );
    }

    #[test]
    fn stops_open_quotes_and_brackets_at_the_line_end() {
        use TokenKind::{Blank, Bracketed, Newline, Quoted, Word};
        assert_eq!(
            kinds(b"a \"b c\n[d [e]\nf\\g"),
            [
                (Word, "a"),
                (Blank, " "),
                (Quoted, "\"b c"),
                (Newline, "\n"),
                (Bracketed, "[d [e]"),
                (Newline, "\n"),
                (Word, "f\\g"),
            ]
        );
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(2000))]

        /// Rule P-01: the tokens cover the file, in order, without overlap, and are not empty.
        #[test]
        fn tokens_give_the_file_back(bytes in proptest::collection::vec(any::<u8>(), 0..400)) {
            let mut end = 0;
            let mut joined = Vec::new();
            for token in tokens(&bytes) {
                prop_assert_eq!(token.span.start, end);
                prop_assert!(token.span.end > token.span.start);
                joined.extend_from_slice(&bytes[token.span.clone()]);
                end = token.span.end;
            }
            prop_assert_eq!(joined, bytes);
        }

        /// The same on text that looks like Therion: commands, quotes, brackets, comments.
        #[test]
        fn tokens_give_therion_text_back(
            text in "([a-z0-9@.\\-]{1,6}|\"[^\"\n]{0,5}\"?|\\[[^\n]{0,6}\\]?|#[^\n]{0,8}|[ \t\r]{1,3}|\\\\|\n){0,60}"
        ) {
            let bytes = text.as_bytes();
            let joined: Vec<u8> = tokens(bytes)
                .iter()
                .flat_map(|token| bytes[token.span.clone()].iter().copied())
                .collect();
            prop_assert_eq!(joined, bytes.to_vec());
        }
    }
}
