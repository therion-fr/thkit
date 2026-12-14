//! Lossless tree of a Therion file (rules P-05 to P-19 of `docs/specs/spec-parseur.md`).
//!
//! [`parse`] builds the tree of one file; [`SourceFile::write`] gives its bytes back, unchanged.
//! The tree follows Therion 6.4.1: in a data file, `survey` and `scrap` hold other blocks, and
//! the other blocks (`centreline`, `line`, `map`…) hold flat lines, as `thdatareader.cxx` reads
//! them.

use std::ops::Range;
use std::path::{Path, PathBuf};

use encoding_rs::Encoding;

use crate::lines::{RawLine, logical_lines};
use crate::text::{
    CommandParts, ascii_class, command_parts, decode_line, encoding_from_therion_name, split_args,
    therion_encoding_name, token_ranges,
};
use crate::typed::{TypedOption, type_command, type_options, xtherion_image};

/// Kind of a file: it decides its blocks (rules P-07 and P-08).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FileKind {
    /// A `thconfig`, or a configuration file that it loads with `input`.
    Config,
    /// A data file: `.th`, `.th2`, or any file that `source` loads.
    Data,
}

/// A place in a file: physical line and column, both from 1 (rule P-17).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Position {
    /// Physical line, from 1.
    pub line: usize,
    /// Decoded character of the physical line, from 1.
    pub column: usize,
}

/// One logical line of the file, with its bytes and the text that Therion reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    /// Bytes of its physical lines, line ends included.
    pub span: Range<usize>,
    /// Number of the first physical line.
    pub first: usize,
    /// Number of the last physical line: Therion reports this one.
    pub last: usize,
    /// The text that Therion reads: trimmed, joined, decoded.
    pub text: String,
    /// The encoding of the line: a new text for it is written in this encoding.
    pub encoding: &'static Encoding,
    /// The Therion name of this encoding (`utf-8`, `iso8859-1`…): `ascii` and `iso8859-1` share
    /// the windows-1252 decoder, but hold fewer characters.
    pub encoding_name: &'static str,
}

/// Kind of a line without a command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LineKind {
    /// Nothing to read: empty or blank.
    Empty,
    /// A comment: the first word starts with `#`.
    Comment,
    /// A `##XTHERION##` line; `image` is the path of a background image (rule P-15).
    XTherion {
        /// Path of the image of `xth_me_image_insert`, if the line inserts one.
        image: Option<Arg>,
    },
    /// A line of TeX or MetaPost code in a `layout`, after `code`: its text is not cut (rule
    /// P-09).
    Code,
    /// A joined line that the end of the file cuts: Therion drops it.
    Dropped,
}

/// A line without a command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextLine {
    /// The line.
    pub line: Line,
    /// Its kind.
    pub kind: LineKind,
}

/// An argument of a command, with its place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Arg {
    /// The argument as Therion reads it: without quotes or brackets.
    pub text: String,
    /// Where it starts: its first character, quote or bracket included.
    pub position: Position,
    /// Its bytes in the file, quotes or brackets included; `None` if a joined line cuts it.
    pub span: Option<Range<usize>>,
}

/// The role of a typed command, with the index of its arguments in [`Command::args`] (rule
/// P-13).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Typed {
    /// Any other command: its arguments are kept as they are.
    Generic,
    /// `survey <id>`.
    Survey {
        /// The name.
        id: usize,
    },
    /// `scrap <id>`.
    Scrap {
        /// The name.
        id: usize,
    },
    /// `map <id>`.
    Map {
        /// The name.
        id: usize,
    },
    /// `input <file>`.
    Input {
        /// The path.
        path: usize,
    },
    /// `source <file>` in a configuration file.
    Source {
        /// The path.
        path: usize,
    },
    /// `import <file>`.
    Import {
        /// The path.
        path: usize,
    },
    /// `export <type> …`.
    Export {
        /// The value of `-o` or `-output`.
        output: Option<usize>,
    },
    /// `equate <stations>`.
    Equate {
        /// The stations.
        stations: Vec<usize>,
    },
    /// `join <objects> [options]`.
    Join {
        /// The objects, up to the first option.
        objects: Vec<usize>,
    },
    /// `fix <station> …`.
    Fix {
        /// The station.
        station: usize,
    },
    /// `cs <system>`.
    Cs {
        /// The coordinate system.
        system: usize,
    },
    /// `select <object> …` or `unselect <object> …`.
    Select {
        /// The object.
        object: usize,
    },
    /// `bitmap <file> …` in a `surface` block.
    Bitmap {
        /// The path.
        path: usize,
    },
    /// `map-image <x> <y> <anchor> <file>` in a `layout` block.
    MapImage {
        /// The path.
        path: usize,
    },
}

/// A line whose first word is a command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Command {
    /// The line.
    pub line: Line,
    /// The command: the first word.
    pub name: String,
    /// Where the command starts.
    pub position: Position,
    /// The bytes of the command in the file; `None` if a joined line cuts it.
    pub name_span: Option<Range<usize>>,
    /// The arguments (rule S-04).
    pub args: Vec<Arg>,
    /// The role of the command.
    pub typed: Typed,
    /// The typed options of the command (rule P-14).
    pub options: Vec<TypedOption>,
}

impl Command {
    /// The argument at `index`, if any.
    #[must_use]
    pub fn arg(&self, index: usize) -> Option<&Arg> {
        self.args.get(index)
    }
}

/// Kind of a block (rules P-07 and P-08).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BlockKind {
    /// `survey` … `endsurvey`.
    Survey,
    /// `centreline` (or `centerline`) … `endcentreline` (or `endcenterline`).
    Centreline,
    /// `scrap` … `endscrap`.
    Scrap,
    /// `line` … `endline`, in a scrap.
    Line,
    /// `area` … `endarea`, in a scrap.
    Area,
    /// `map` … `endmap`.
    Map,
    /// `surface` … `endsurface`.
    Surface,
    /// `layout` … `endlayout`.
    Layout,
    /// `lookup` … `endlookup`.
    Lookup,
    /// `comment` … `endcomment`.
    Comment,
    /// `source` … `endsource`, in a configuration file: data lines.
    Source,
}

impl BlockKind {
    /// The words that close the block.
    #[must_use]
    pub fn end_words(self) -> &'static [&'static str] {
        match self {
            Self::Survey => &["endsurvey"],
            Self::Centreline => &["endcentreline", "endcenterline"],
            Self::Scrap => &["endscrap"],
            Self::Line => &["endline"],
            Self::Area => &["endarea"],
            Self::Map => &["endmap"],
            Self::Surface => &["endsurface"],
            Self::Layout => &["endlayout"],
            Self::Lookup => &["endlookup"],
            Self::Comment => &["endcomment"],
            Self::Source => &["endsource"],
        }
    }

    /// `true` if the block holds other blocks; the other blocks hold flat lines.
    #[must_use]
    pub fn nests(self) -> bool {
        matches!(self, Self::Survey | Self::Scrap | Self::Source)
    }
}

/// A block: its opening command, its nodes and its closing command (rule P-05).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    /// Kind of the block.
    pub kind: BlockKind,
    /// The opening command.
    pub open: Command,
    /// The nodes inside the block.
    pub nodes: Vec<Node>,
    /// The closing command, if the file has one (rules P-10 and P-11).
    pub close: Option<Command>,
}

/// A node of the tree (rule P-05).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Node {
    /// A line without a command.
    Line(TextLine),
    /// A command.
    Command(Command),
    /// A block.
    Block(Box<Block>),
}

impl Node {
    /// Where the node starts.
    #[must_use]
    pub fn position(&self) -> Position {
        match self {
            Self::Line(line) => Position {
                line: line.line.first,
                column: 1,
            },
            Self::Command(command) => command.position,
            Self::Block(block) => block.open.position,
        }
    }
}

/// Level of a diagnostic (rule P-18).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Severity {
    /// A doubtful value: Therion goes on.
    Warning,
    /// A structure that Therion refuses.
    Error,
}

/// A problem that the parser notes; it never stops the reading (rule P-11).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseDiagnostic {
    /// Level.
    pub severity: Severity,
    /// Where.
    pub position: Position,
    /// What, in English.
    pub message: String,
}

/// The tree of one file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceFile {
    /// Path of the file.
    pub path: PathBuf,
    /// Kind of the file.
    pub kind: FileKind,
    /// The bytes of the file.
    pub bytes: Vec<u8>,
    /// The nodes, in the order of the file.
    pub nodes: Vec<Node>,
    /// The problems noted.
    pub diagnostics: Vec<ParseDiagnostic>,
}

impl SourceFile {
    /// The bytes of the tree, in order: the file, unchanged (rule P-19).
    #[must_use]
    pub fn write(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.bytes.len());
        for node in &self.nodes {
            write_node(&self.bytes, node, &mut out);
        }
        out
    }

    /// The arguments whose bytes do not read back as their text: decoded with the encoding of
    /// their line and cut by Therion, the bytes of an argument give one argument, its text. The
    /// parser keeps this true; the list is empty.
    #[must_use]
    pub fn span_mismatches(&self) -> Vec<Position> {
        let mut found = Vec::new();
        for (_, command) in self.commands() {
            let encoding = command.line.encoding;
            let reads = |span: &Range<usize>, text: &str, split: bool| {
                let (decoded, _) = encoding.decode_without_bom_handling(&self.bytes[span.clone()]);
                if split {
                    split_args(&decoded) == [text]
                } else {
                    decoded == text
                }
            };
            if let Some(span) = &command.name_span
                && !reads(span, &command.name, false)
            {
                found.push(command.position);
            }
            for arg in &command.args {
                if let Some(span) = &arg.span
                    && !reads(span, &arg.text, true)
                {
                    found.push(arg.position);
                }
            }
        }
        found
    }

    /// Every command of the file, blocks included, in the order of the file, with the kinds of
    /// the blocks that hold it, outermost first.
    #[must_use]
    pub fn commands(&self) -> Vec<(Vec<BlockKind>, &Command)> {
        let mut found = Vec::new();
        let mut blocks = Vec::new();
        collect_commands(&self.nodes, &mut blocks, &mut found);
        found
    }
}

fn collect_commands<'a>(
    nodes: &'a [Node],
    blocks: &mut Vec<BlockKind>,
    found: &mut Vec<(Vec<BlockKind>, &'a Command)>,
) {
    for node in nodes {
        match node {
            Node::Line(_) => {}
            Node::Command(command) => found.push((blocks.clone(), command)),
            Node::Block(block) => {
                found.push((blocks.clone(), &block.open));
                blocks.push(block.kind);
                collect_commands(&block.nodes, blocks, found);
                if let Some(close) = &block.close {
                    found.push((blocks.clone(), close));
                }
                blocks.pop();
            }
        }
    }
}

fn write_node(bytes: &[u8], node: &Node, out: &mut Vec<u8>) {
    match node {
        Node::Line(line) => out.extend_from_slice(&bytes[line.line.span.clone()]),
        Node::Command(command) => out.extend_from_slice(&bytes[command.line.span.clone()]),
        Node::Block(block) => {
            out.extend_from_slice(&bytes[block.open.line.span.clone()]);
            for node in &block.nodes {
                write_node(bytes, node, out);
            }
            if let Some(close) = &block.close {
                out.extend_from_slice(&bytes[close.line.span.clone()]);
            }
        }
    }
}

/// Reads a file from disk and builds its tree.
///
/// # Errors
///
/// The error of the file system.
pub fn parse_file(path: &Path, kind: FileKind) -> std::io::Result<SourceFile> {
    let bytes = std::fs::read(path)?;
    Ok(parse(path, bytes, kind))
}

/// Builds the tree of a file. The reading never fails: a line that the parser does not
/// understand becomes a generic command, with a diagnostic (rule P-11).
#[must_use]
pub fn parse(path: &Path, bytes: Vec<u8>, kind: FileKind) -> SourceFile {
    let mut builder = Builder {
        kind,
        encoding: encoding_rs::UTF_8,
        encoding_name: "utf-8",
        root: Vec::new(),
        open: Vec::new(),
        diagnostics: Vec::new(),
        code: false,
    };
    for raw in logical_lines(&bytes) {
        builder.line(&bytes, &raw);
    }
    builder.finish();
    SourceFile {
        path: path.to_path_buf(),
        kind,
        bytes,
        nodes: builder.root,
        diagnostics: builder.diagnostics,
    }
}

struct Builder {
    kind: FileKind,
    encoding: &'static Encoding,
    encoding_name: &'static str,
    root: Vec<Node>,
    open: Vec<Block>,
    diagnostics: Vec<ParseDiagnostic>,
    /// `true` after `code` in a `layout`, until `endcode` (rule P-09).
    code: bool,
}

/// The text of a logical line, with where each of its physical lines starts in the text.
struct Decoded {
    text: String,
    /// For each physical line: its number and the index of its first character in `text`.
    starts: Vec<(usize, usize)>,
}

impl Decoded {
    fn new(bytes: &[u8], raw: &RawLine, encoding: &'static Encoding) -> Self {
        let mut text = String::new();
        let mut starts = Vec::with_capacity(raw.segments.len());
        let mut count = 0;
        for segment in &raw.segments {
            let (piece, _) = encoding.decode_without_bom_handling(&bytes[segment.bytes.clone()]);
            starts.push((segment.line, count));
            count += piece.chars().count();
            text.push_str(&piece);
        }
        debug_assert_eq!(text, decode_line(bytes, raw, encoding));
        Self { text, starts }
    }

    /// The position of the character at `index` in the text.
    fn place(&self, index: usize, raw: &RawLine) -> Position {
        let segment = self.starts.partition_point(|&(_, start)| start <= index);
        segment
            .checked_sub(1)
            .and_then(|segment| self.starts.get(segment))
            .map_or(
                Position {
                    line: raw.first,
                    column: 1,
                },
                |&(line, start)| Position {
                    line,
                    column: index - start + 1,
                },
            )
    }
}

/// The bytes that Therion reads on a logical line, joined, with the place of each in the file.
struct Joined {
    classes: Vec<u8>,
    offsets: Vec<usize>,
}

impl Joined {
    fn new(bytes: &[u8], raw: &RawLine) -> Self {
        let mut classes = Vec::new();
        let mut offsets = Vec::new();
        for segment in &raw.segments {
            for offset in segment.bytes.clone() {
                classes.push(ascii_class(u32::from(bytes[offset])));
                offsets.push(offset);
            }
        }
        Self { classes, offsets }
    }

    /// The bytes in the file of a range of joined bytes, if they follow each other there.
    fn span(&self, range: &Range<usize>) -> Option<Range<usize>> {
        let first = *self.offsets.get(range.start)?;
        let last = *self.offsets.get(range.end.checked_sub(1)?)?;
        (last + 1 - first == range.len()).then_some(first..last + 1)
    }
}

/// The background image of a `##XTHERION##` line, as an argument (rule P-15).
fn xtherion_arg(decoded: &Decoded, joined: &Joined, raw: &RawLine) -> Option<Arg> {
    let chars: Vec<char> = decoded.text.chars().collect();
    let classes: Vec<u8> = chars
        .iter()
        .map(|&character| ascii_class(u32::from(character)))
        .collect();
    let (range, inner) = xtherion_image(&classes)?;
    let span = xtherion_image(&joined.classes).and_then(|(bytes, _)| joined.span(&bytes));
    Some(Arg {
        text: chars[inner].iter().collect(),
        position: decoded.place(range.start, raw),
        span,
    })
}

impl Builder {
    fn target(&mut self) -> &mut Vec<Node> {
        match self.open.last_mut() {
            Some(block) => &mut block.nodes,
            None => &mut self.root,
        }
    }

    fn diagnostic(&mut self, severity: Severity, position: Position, message: String) {
        self.diagnostics.push(ParseDiagnostic {
            severity,
            position,
            message,
        });
    }

    fn innermost(&self) -> Option<BlockKind> {
        self.open.last().map(|block| block.kind)
    }

    fn line(&mut self, bytes: &[u8], raw: &RawLine) {
        let decoded = Decoded::new(bytes, raw, self.encoding);
        let joined = Joined::new(bytes, raw);
        let line = Line {
            span: raw.span.clone(),
            first: raw.first,
            last: raw.last,
            text: decoded.text.clone(),
            encoding: self.encoding,
            encoding_name: self.encoding_name,
        };
        if raw.dropped {
            self.push_text(line, LineKind::Dropped);
            return;
        }
        let Some(CommandParts {
            name: (name, name_index),
            args,
        }) = command_parts(&decoded.text)
        else {
            self.push_text(line, LineKind::Empty);
            return;
        };
        // In a data file, `thinput` reads `input` and `encoding` before the layout sees them.
        let read_by_input = self.in_data() && (name == "input" || name == "encoding");
        if self.code
            && self.innermost() == Some(BlockKind::Layout)
            && !is_layout_keyword(&name)
            && !read_by_input
        {
            self.push_text(line, LineKind::Code);
            return;
        }
        if name.starts_with('#') {
            let kind = if decoded.text.trim_start().starts_with("##XTHERION##") {
                LineKind::XTherion {
                    image: xtherion_arg(&decoded, &joined, raw),
                }
            } else {
                LineKind::Comment
            };
            self.push_text(line, kind);
            return;
        }
        let ranges = token_ranges(&joined.classes);
        let (name_span, mut arg_spans) = match ranges {
            Some((name, spans)) if spans.len() == args.len() => (
                joined.span(&name),
                spans.iter().map(|range| joined.span(range)).collect(),
            ),
            _ => (None, vec![None; args.len()]),
        };
        let args: Vec<Arg> = args
            .into_iter()
            .zip(arg_spans.drain(..))
            .map(|((text, index), span)| Arg {
                text,
                position: decoded.place(index, raw),
                span,
            })
            .collect();
        let command = Command {
            position: decoded.place(name_index, raw),
            name_span,
            line,
            // `comment` and `lookup` hold free text: no option there.
            options: if matches!(
                self.innermost(),
                Some(BlockKind::Comment | BlockKind::Lookup)
            ) {
                Vec::new()
            } else {
                type_options(&args)
            },
            typed: Typed::Generic,
            name,
            args,
        };
        self.command(command);
    }

    fn push_text(&mut self, line: Line, kind: LineKind) {
        self.target().push(Node::Line(TextLine { line, kind }));
    }

    /// `true` if the encoding commands of the current place are read (rule P-04).
    fn reads_encoding(&self) -> bool {
        self.in_data() || self.open.is_empty()
    }

    /// `true` in a data file, and in a `source` block of a configuration file: there, `thinput`
    /// reads `input` and `encoding` before any block.
    fn in_data(&self) -> bool {
        self.kind == FileKind::Data
            || self
                .open
                .first()
                .is_some_and(|block| block.kind == BlockKind::Source)
    }

    fn command(&mut self, mut command: Command) {
        if command.name == "encoding" && self.reads_encoding() {
            self.encoding(&command);
        }
        if self.innermost() == Some(BlockKind::Layout) {
            match command.name.as_str() {
                "code" => self.code = true,
                "endcode" => self.code = false,
                _ => {}
            }
        }
        if let Some(depth) = self.closed_block(&command.name) {
            self.close(depth, command);
            return;
        }
        if let Some(kind) = self.opens(&command)
            && self.fits(&command)
        {
            self.code = false;
            command.typed = type_command(&command, self.kind, &self.context());
            self.open.push(Block {
                kind,
                open: command,
                nodes: Vec::new(),
                close: None,
            });
            return;
        }
        if self.innermost() != Some(BlockKind::Comment) && is_end_word(&command.name) {
            let position = command.position;
            let message = format!("`{}` without an open block", command.name);
            self.diagnostic(Severity::Error, position, message);
        }
        command.typed = type_command(&command, self.kind, &self.context());
        self.target().push(Node::Command(command));
    }

    /// The depth of the block that `name` closes, if any (rule P-10): the innermost open block
    /// of that type. A `comment` block holds free text: only `endcomment` closes it.
    fn closed_block(&self, name: &str) -> Option<usize> {
        let innermost = self.open.last()?;
        if innermost.kind.end_words().contains(&name) {
            return Some(self.open.len() - 1);
        }
        // Free text: no command can end a `comment` block but `endcomment`.
        if innermost.kind == BlockKind::Comment {
            return None;
        }
        self.open
            .iter()
            .rposition(|block| block.kind.end_words().contains(&name))
    }

    /// `true` if a new block stays within [`MAX_DEPTH`]; else notes an error, and the command
    /// stays a command (rule P-11: the reading goes on).
    fn fits(&mut self, command: &Command) -> bool {
        if self.open.len() < MAX_DEPTH {
            return true;
        }
        let message = format!("more than {MAX_DEPTH} nested blocks");
        self.diagnostic(Severity::Error, command.position, message);
        false
    }

    fn context(&self) -> Vec<BlockKind> {
        self.open.iter().map(|block| block.kind).collect()
    }

    /// The block that `command` opens, if any, at the current place.
    fn opens(&self, command: &Command) -> Option<BlockKind> {
        let innermost = self.innermost();
        // A flat block reads its lines as they come.
        if innermost.is_some_and(|kind| !kind.nests()) {
            return None;
        }
        let in_data = self.kind == FileKind::Data
            || self
                .open
                .iter()
                .any(|block| block.kind == BlockKind::Source);
        let kind = match command.name.as_str() {
            "source" if !in_data && command.args.is_empty() => BlockKind::Source,
            "layout" => BlockKind::Layout,
            "lookup" => BlockKind::Lookup,
            "comment" => BlockKind::Comment,
            "survey" if in_data => BlockKind::Survey,
            "centreline" | "centerline" if in_data => BlockKind::Centreline,
            "scrap" if in_data => BlockKind::Scrap,
            "map" if in_data => BlockKind::Map,
            "surface" if in_data => BlockKind::Surface,
            "line" if innermost == Some(BlockKind::Scrap) => BlockKind::Line,
            "area" if innermost == Some(BlockKind::Scrap) => BlockKind::Area,
            _ => return None,
        };
        Some(kind)
    }

    /// Closes the blocks from the innermost one down to `depth`; the block at `depth` takes
    /// `command` as its closing command (rule P-10).
    fn close(&mut self, depth: usize, command: Command) {
        while self.open.len() > depth + 1 {
            self.close_unfinished(command.position);
        }
        if let Some(mut block) = self.open.pop() {
            block.close = Some(command);
            self.target().push(Node::Block(Box::new(block)));
        }
    }

    fn close_unfinished(&mut self, position: Position) {
        if let Some(block) = self.open.pop() {
            let message = format!(
                "`{}` is missing for the block opened on line {}",
                block.kind.end_words()[0],
                block.open.position.line
            );
            self.diagnostic(Severity::Error, position, message);
            self.target().push(Node::Block(Box::new(block)));
        }
    }

    fn finish(&mut self) {
        let end = Position {
            line: self
                .open
                .last()
                .map_or(0, |block| last_line_of(block).max(block.open.line.last)),
            column: 1,
        };
        while !self.open.is_empty() {
            self.close_unfinished(end);
        }
    }

    fn encoding(&mut self, command: &Command) {
        let [name] = command.args.as_slice() else {
            let message = "`encoding` expects one name".to_owned();
            self.diagnostic(Severity::Warning, command.position, message);
            return;
        };
        if let (Some(encoding), Some(therion)) = (
            encoding_from_therion_name(&name.text),
            therion_encoding_name(&name.text),
        ) {
            self.encoding = encoding;
            self.encoding_name = therion;
        } else {
            // Therion goes back to UTF-8 (`thinput.cxx`, rule S-05).
            self.encoding = encoding_rs::UTF_8;
            self.encoding_name = "utf-8";
            let message = format!("unknown encoding `{}`", name.text);
            self.diagnostic(Severity::Warning, name.position, message);
        }
    }
}

fn last_line_of(block: &Block) -> usize {
    block
        .nodes
        .last()
        .map_or(block.open.line.last, |node| match node {
            Node::Line(line) => line.line.last,
            Node::Command(command) => command.line.last,
            Node::Block(inner) => inner
                .close
                .as_ref()
                .map_or_else(|| last_line_of(inner), |close| close.line.last),
        })
}

fn is_end_word(name: &str) -> bool {
    [
        BlockKind::Survey,
        BlockKind::Centreline,
        BlockKind::Scrap,
        BlockKind::Line,
        BlockKind::Area,
        BlockKind::Map,
        BlockKind::Surface,
        BlockKind::Layout,
        BlockKind::Lookup,
        BlockKind::Comment,
        BlockKind::Source,
    ]
    .iter()
    .any(|kind| kind.end_words().contains(&name))
}

/// Most blocks that a file may nest: the walks of the tree are recursive, and a deeper file
/// would exhaust the stack.
pub const MAX_DEPTH: usize = 256;

/// Options of `layout` (`thtt_layout_opt` of `thlayout.h`) and of every data object
/// (`thdataobject.h`): in code mode, a line that starts with one of them is still a layout option.
const LAYOUT_KEYWORDS: [&str; 72] = [
    "attr",
    "author",
    "base-scale",
    "code",
    "color",
    "color-legend",
    "color-model",
    "color-profile",
    "colour",
    "colour-legend",
    "colour-model",
    "colour-profile",
    "copy",
    "copyright",
    "cs",
    "debug",
    "doc-author",
    "doc-keywords",
    "doc-subject",
    "doc-title",
    "endcode",
    "endlayout",
    "exclude-pages",
    "fonts-setup",
    "geospatial",
    "grid",
    "grid-coords",
    "grid-origin",
    "grid-size",
    "id",
    "language",
    "layers",
    "legend",
    "legend-columns",
    "legend-width",
    "map-comment",
    "map-header",
    "map-header-bg",
    "map-image",
    "min-symbol-scale",
    "nav-factor",
    "nav-size",
    "north",
    "opacity",
    "origin",
    "origin-label",
    "overlap",
    "own-pages",
    "page-grid",
    "page-numbers",
    "page-setup",
    "rotate",
    "scale",
    "scale-bar",
    "size",
    "sketches",
    "smooth-shading",
    "station-names",
    "statistics",
    "surface",
    "surface-opacity",
    "survey-level",
    "symbol-assign",
    "symbol-color",
    "symbol-colour",
    "symbol-hide",
    "symbol-set",
    "symbol-show",
    "title",
    "title-pages",
    "transparency",
    "units",
];

fn is_layout_keyword(name: &str) -> bool {
    LAYOUT_KEYWORDS.contains(&name)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use proptest::prelude::*;

    use super::{
        BlockKind, Command, FileKind, LineKind, MAX_DEPTH, Node, Position, Severity, SourceFile,
        Typed, parse,
    };
    use crate::typed::TypedOption;

    fn data(text: &str) -> SourceFile {
        parse(
            Path::new("test.th"),
            text.as_bytes().to_vec(),
            FileKind::Data,
        )
    }

    fn config(text: &str) -> SourceFile {
        parse(
            Path::new("thconfig"),
            text.as_bytes().to_vec(),
            FileKind::Config,
        )
    }

    fn command<'a>(file: &'a SourceFile, name: &str) -> &'a Command {
        file.commands()
            .into_iter()
            .map(|(_, command)| command)
            .find(|command| command.name == name)
            .unwrap_or_else(|| panic!("no `{name}`"))
    }

    /// The shape of the tree: one string per node, blocks with their nodes.
    fn shape(nodes: &[Node]) -> Vec<String> {
        nodes
            .iter()
            .map(|node| match node {
                Node::Line(line) => format!("{:?}", line.kind),
                Node::Command(command) => command.name.clone(),
                Node::Block(block) => format!(
                    "{:?}[{}]{}",
                    block.kind,
                    shape(&block.nodes).join(" "),
                    if block.close.is_some() { "" } else { "!" }
                ),
            })
            .collect()
    }

    #[test]
    fn nests_surveys_and_scraps_and_keeps_flat_blocks_flat() {
        let file = data(
            "survey a -title \"A\"\n\n  # note\n  centreline\n    data normal from to length\n    \
             1 2 3\n  endcentreline\n  survey b\n    scrap s1\n      line wall\n        0 0\n      \
             endline\n      area water\n        l1\n      endarea\n    endscrap\n  endsurvey\n  \
             map m1\n    s1\n  endmap\nendsurvey\n",
        );
        assert_eq!(file.diagnostics, []);
        assert_eq!(
            shape(&file.nodes),
            ["Survey[Empty Comment Centreline[data 1] \
              Survey[Scrap[Line[0] Area[l1]]] Map[s1]]"]
        );
        assert_eq!(file.write(), file.bytes);
    }

    #[test]
    fn closes_unfinished_blocks_with_a_diagnostic() {
        let file = data("survey a\n  centreline\n    1 2 3\nendsurvey\nendmap\nsurvey b\n");
        assert_eq!(
            shape(&file.nodes),
            ["Survey[Centreline[1]!]", "endmap", "Survey[]!"]
        );
        let messages: Vec<(Severity, usize, &str)> = file
            .diagnostics
            .iter()
            .map(|diagnostic| {
                (
                    diagnostic.severity,
                    diagnostic.position.line,
                    diagnostic.message.as_str(),
                )
            })
            .collect();
        assert_eq!(
            messages,
            [
                (
                    Severity::Error,
                    4,
                    "`endcentreline` is missing for the block opened on line 2"
                ),
                (Severity::Error, 5, "`endmap` without an open block"),
                (
                    Severity::Error,
                    6,
                    "`endsurvey` is missing for the block opened on line 6"
                ),
            ]
        );
        assert_eq!(file.write(), file.bytes);
    }

    #[test]
    fn a_comment_block_holds_free_text() {
        let file = data("comment\nendsurvey is a word\nendcomment\n");
        assert_eq!(shape(&file.nodes), ["Comment[endsurvey]"]);
        assert_eq!(file.diagnostics, []);
    }

    #[test]
    fn reads_code_in_a_layout_until_a_layout_option() {
        let file = config(
            "layout l\n  scale 1 200\n  code metapost\n  def a = 1;\n  enddef;\n  \
             symbol-hide point x\n  code tex-map\n  \\def\\x{}\nendlayout\nsource\n  survey s\n  \
             endsurvey\nendsource\n",
        );
        assert_eq!(
            shape(&file.nodes),
            [
                "Layout[scale code Code Code symbol-hide code Code]",
                "Source[Survey[]]"
            ]
        );
        assert_eq!(file.diagnostics, []);
    }

    #[test]
    fn types_the_commands_that_name_objects_and_files() {
        let file = config(
            "source cave.th\ninput layouts.thc\nselect main@cave\ncs UTM32\n\
             export map -proj plan -o \"out/plan map.pdf\"\nlayout l\n  \
             map-image 0 0 nw logo.png\nendlayout\n",
        );
        assert_eq!(command(&file, "source").typed, Typed::Source { path: 0 });
        assert_eq!(command(&file, "input").typed, Typed::Input { path: 0 });
        assert_eq!(command(&file, "select").typed, Typed::Select { object: 0 });
        assert_eq!(command(&file, "cs").typed, Typed::Cs { system: 0 });
        let export = command(&file, "export");
        assert_eq!(export.typed, Typed::Export { output: Some(4) });
        assert_eq!(export.args[4].text, "out/plan map.pdf");
        assert_eq!(
            command(&file, "map-image").typed,
            Typed::MapImage { path: 3 }
        );

        let file = data(
            "survey cave -entrance 1\n  input part.th\n  import \"old.3d\" -surveys use\n  \
             equate 1@a 2@b\n  centreline\n    fix 1 0 0 0\n  endcentreline\n  \
             scrap s -sketch scan.jpg 0 0\n  endscrap\n  join s:0 t:end -count 2\n  \
             map m -survey cave\n  endmap\n  surface\n    bitmap dem.png [0 0 1 1]\n  \
             endsurface\nendsurvey\n",
        );
        let survey = command(&file, "survey");
        assert_eq!(survey.typed, Typed::Survey { id: 0 });
        assert_eq!(survey.options, [TypedOption::Entrance { station: 2 }]);
        assert_eq!(command(&file, "input").typed, Typed::Input { path: 0 });
        assert_eq!(command(&file, "import").typed, Typed::Import { path: 0 });
        assert_eq!(
            command(&file, "equate").typed,
            Typed::Equate {
                stations: vec![0, 1]
            }
        );
        assert_eq!(command(&file, "fix").typed, Typed::Fix { station: 0 });
        let scrap = command(&file, "scrap");
        assert_eq!(scrap.typed, Typed::Scrap { id: 0 });
        assert_eq!(scrap.options, [TypedOption::Sketch { path: 2 }]);
        assert_eq!(
            command(&file, "join").typed,
            Typed::Join {
                objects: vec![0, 1]
            }
        );
        let map = command(&file, "map");
        assert_eq!(map.typed, Typed::Map { id: 0 });
        assert_eq!(map.options, [TypedOption::Survey { id: 2 }]);
        assert_eq!(command(&file, "bitmap").typed, Typed::Bitmap { path: 0 });
    }

    #[test]
    fn gives_positions_of_commands_and_arguments() {
        let file = data("  survey \"ä b\" \\\n   -title x\n");
        let survey = command(&file, "survey");
        assert_eq!(survey.position, Position { line: 1, column: 3 });
        let places: Vec<(&str, Position)> = survey
            .args
            .iter()
            .map(|arg| (arg.text.as_str(), arg.position))
            .collect();
        assert_eq!(
            places,
            [
                (
                    "ä b",
                    Position {
                        line: 1,
                        column: 10
                    }
                ),
                ("-title", Position { line: 2, column: 4 }),
                (
                    "x",
                    Position {
                        line: 2,
                        column: 11
                    }
                ),
            ]
        );
        assert_eq!((survey.line.first, survey.line.last), (1, 2));
    }

    #[test]
    fn decodes_with_the_encoding_of_the_file_and_writes_the_bytes_back() {
        let mut bytes = b"encoding iso8859-1\nsurvey caf".to_vec();
        bytes.extend_from_slice(&[0xe9, b's', b'\r', b'\n']);
        bytes.extend_from_slice(b"endsurvey\nencoding unknown\n");
        let file = parse(Path::new("t.th"), bytes.clone(), FileKind::Data);
        assert_eq!(command(&file, "survey").args[0].text, "cafés");
        assert_eq!(file.write(), bytes);
        assert_eq!(file.diagnostics.len(), 1);
        assert_eq!(file.diagnostics[0].severity, Severity::Warning);
    }

    #[test]
    fn marks_xtherion_lines_and_their_images() {
        let file = data(
            "encoding utf-8\n##XTHERION## xth_me_area_adjust 0 0 10 10\n\
             ##XTHERION## xth_me_image_insert {1 1 1.0} {2 0} scan.xvi 0 {}\n",
        );
        let images: Vec<Option<String>> = file
            .nodes
            .iter()
            .filter_map(|node| match node {
                Node::Line(line) => match &line.kind {
                    LineKind::XTherion { image } => Some(image.clone().map(|arg| arg.text)),
                    _ => None,
                },
                _ => None,
            })
            .collect();
        assert_eq!(images, [None, Some("scan.xvi".to_owned())]);
    }

    #[test]
    fn keeps_a_line_that_the_end_of_the_file_cuts() {
        let file = data("survey a\nendsurvey\ncomment \\");
        assert_eq!(shape(&file.nodes), ["Survey[]", "Dropped"]);
        assert_eq!(file.write(), file.bytes);
    }

    #[test]
    fn source_blocks_hold_data_in_a_configuration() {
        let file = config(
            "source\n  survey a\n    centreline\n    endcentreline\n  endsurvey\nendsource\n",
        );
        assert_eq!(shape(&file.nodes), ["Source[Survey[Centreline[]]]"]);
        let kinds: Vec<Vec<BlockKind>> = file
            .commands()
            .into_iter()
            .filter(|(_, command)| command.name == "centreline")
            .map(|(blocks, _)| blocks)
            .collect();
        assert_eq!(kinds, [vec![BlockKind::Source, BlockKind::Survey]]);
    }

    #[test]
    fn reads_encoding_in_a_source_block_of_a_configuration() {
        let mut bytes = b"source\n  survey a\n    encoding iso8859-1\n    survey caf".to_vec();
        bytes.extend_from_slice(&[0xe9, b's', b'\n']);
        bytes.extend_from_slice(b"    endsurvey\n  endsurvey\nendsource\n");
        let file = parse(Path::new("thconfig"), bytes, FileKind::Config);
        let names: Vec<&str> = file
            .commands()
            .into_iter()
            .filter(|(_, command)| command.name == "survey")
            .map(|(_, command)| command.args[0].text.as_str())
            .collect();
        assert_eq!(names, ["a", "cafés"]);
        assert_eq!(file.diagnostics, []);
    }

    #[test]
    fn gives_the_bytes_of_each_argument() {
        let mut bytes = b"encoding iso8859-1\nsurvey \"a b\" -title [x [y]] caf".to_vec();
        bytes.extend_from_slice(&[0xe9, b's', b' ', b'o', b'\\', b'\n', b'k', b'\n']);
        bytes.extend_from_slice(b"endsurvey\n");
        bytes.extend_from_slice(b"##XTHERION## xth_me_image_insert {1 1} {2 0} {s c.xvi} 0 {}\n");
        let file = parse(Path::new("t.th"), bytes.clone(), FileKind::Data);
        let survey = command(&file, "survey");
        let slices: Vec<Option<&[u8]>> = survey
            .args
            .iter()
            .map(|arg| arg.span.clone().map(|span| &bytes[span]))
            .collect();
        assert_eq!(
            slices,
            [
                Some(&b"\"a b\""[..]),
                Some(&b"-title"[..]),
                Some(&b"[x [y]]"[..]),
                Some(&[b'c', b'a', b'f', 0xe9, b's'][..]),
                None,
            ]
        );
        assert_eq!(survey.args[4].text, "ok");
        assert_eq!(
            survey.name_span.clone().map(|span| &bytes[span]),
            Some(&b"survey"[..])
        );
        assert_eq!(survey.line.encoding, encoding_rs::WINDOWS_1252);
        assert_eq!(file.span_mismatches(), []);
        let image = file.nodes.iter().find_map(|node| match node {
            Node::Line(line) => match &line.kind {
                LineKind::XTherion { image } => image.clone(),
                _ => None,
            },
            _ => None,
        });
        let image = image.unwrap_or_else(|| panic!("no image"));
        assert_eq!(image.text, "s c.xvi");
        assert_eq!(image.span.map(|span| &bytes[span]), Some(&b"{s c.xvi}"[..]));
    }

    #[test]
    fn free_text_has_no_typed_option() {
        let file = data("comment\n  see -survey x -sketch y.jpg 0 0\nendcomment\n");
        assert_eq!(command(&file, "see").options, []);
    }

    #[test]
    fn bounds_the_depth_of_blocks() {
        let depth = 10_000;
        let text = "survey s\n".repeat(depth) + &"endsurvey\n".repeat(depth);
        let file = data(&text);
        assert_eq!(file.write(), file.bytes);
        let errors: Vec<&str> = file
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.message.as_str())
            .collect();
        assert_eq!(errors.len(), 2 * (depth - MAX_DEPTH));
        assert_eq!(errors[0], "more than 256 nested blocks");
        assert_eq!(
            errors[depth - MAX_DEPTH],
            "`endsurvey` without an open block"
        );
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(1000))]

        /// Rule P-19: any file, written back, is unchanged.
        #[test]
        fn any_file_is_given_back(bytes in proptest::collection::vec(any::<u8>(), 0..400)) {
            for kind in [FileKind::Data, FileKind::Config] {
                let file = parse(Path::new("f"), bytes.clone(), kind);
                prop_assert_eq!(file.write(), bytes.clone());
                prop_assert_eq!(file.span_mismatches(), []);
            }
        }

        /// The same on text made of Therion commands and blocks.
        #[test]
        fn therion_text_is_given_back(
            lines in proptest::collection::vec(
                "(survey a|endsurvey|centreline|endcentreline|scrap s|endscrap|line wall|endline|\
                 layout l|code tex|endcode|endlayout|source|endsource|comment|endcomment|map m|\
                 endmap|encoding iso8859-2|input x|# c|1 2 3|\"q|\\[b|\\\\| |\u{e9})",
                0..40,
            ),
            ends in "[\n\r]{1,2}",
        ) {
            let text = lines.join(&ends);
            for kind in [FileKind::Data, FileKind::Config] {
                let file = parse(Path::new("f"), text.as_bytes().to_vec(), kind);
                prop_assert_eq!(file.write(), text.as_bytes().to_vec());
                prop_assert_eq!(file.span_mismatches(), []);
            }
        }
    }
}
