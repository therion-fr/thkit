//! Physical and logical lines of a file, with their bytes (rules S-01, S-02 and P-06).
//!
//! A logical line keeps the bytes of its physical lines, line ends included, so that the lines
//! of a file, in order, cover all its bytes. Its segments are the bytes that Therion reads:
//! each physical line trimmed at the end (rule S-01), without the joining `\` (rule S-02).

use std::ops::Range;

use crate::lex::is_trimmed;

/// One piece of a logical line: the bytes that Therion reads on one physical line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Segment {
    /// Number of the physical line, from 1.
    pub line: usize,
    /// Byte where the physical line starts.
    pub line_start: usize,
    /// Bytes read on this physical line.
    pub bytes: Range<usize>,
}

/// One logical line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawLine {
    /// Bytes of all its physical lines, line ends included.
    pub span: Range<usize>,
    /// Number of the first physical line, from 1.
    pub first: usize,
    /// Number of the last physical line, from 1: Therion reports this one.
    pub last: usize,
    /// The bytes that Therion reads, one segment per physical line.
    pub segments: Vec<Segment>,
    /// `true` if the file ends inside the joined line: Therion drops it.
    pub dropped: bool,
}

impl RawLine {
    /// `true` if Therion reads nothing on the line: it is empty after trimming.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.segments.iter().all(|segment| segment.bytes.is_empty())
    }
}

/// The logical lines of a file. Every physical line belongs to one logical line; an empty
/// physical line outside a joined line is a logical line of its own.
#[must_use]
pub fn logical_lines(bytes: &[u8]) -> Vec<RawLine> {
    let mut lines = Vec::new();
    let mut current: Option<RawLine> = None;
    let mut start = 0;
    let mut number = 0;
    while start < bytes.len() {
        number += 1;
        let newline = bytes[start..]
            .iter()
            .position(|&byte| byte == b'\n')
            .map(|offset| start + offset);
        let (content_end, next) = newline.map_or((bytes.len(), bytes.len()), |end| (end, end + 1));
        let kept = bytes[start..content_end]
            .iter()
            .rposition(|&byte| !is_trimmed(byte))
            .map_or(start, |last| start + last + 1);
        let joins = kept > start && bytes[kept - 1] == b'\\';
        let read_end = if joins { kept - 1 } else { kept };
        let line = current.get_or_insert_with(|| RawLine {
            span: start..start,
            first: number,
            last: number,
            segments: Vec::new(),
            dropped: false,
        });
        line.span.end = next;
        line.last = number;
        line.segments.push(Segment {
            line: number,
            line_start: start,
            bytes: start..read_end,
        });
        if !joins {
            lines.extend(current.take());
        }
        start = next;
    }
    if let Some(mut line) = current {
        line.dropped = true;
        lines.push(line);
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::logical_lines;

    #[test]
    fn joins_backslash_lines_and_covers_every_byte() {
        let bytes = b"a \\\n  b\r\n\nc\\";
        let lines = logical_lines(bytes);
        let spans: Vec<_> = lines.iter().map(|line| line.span.clone()).collect();
        assert_eq!(spans, [0..9, 9..10, 10..12]);
        assert_eq!((lines[0].first, lines[0].last), (1, 2));
        let read: Vec<&[u8]> = lines[0]
            .segments
            .iter()
            .map(|segment| &bytes[segment.bytes.clone()])
            .collect();
        assert_eq!(read, [&b"a "[..], &b"  b"[..]]);
        assert!(lines[1].is_empty());
        assert!(lines[2].dropped);
    }
}
