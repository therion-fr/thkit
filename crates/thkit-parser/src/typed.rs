//! Typed commands and options (rules P-12 to P-15 of `docs/specs/spec-parseur.md`).
//!
//! A typed command gives the role of the arguments that name an object or a file. The role is an
//! index into [`Command::args`](crate::tree::Command::args): the tree keeps the text and the
//! position of each argument once.

use std::ops::Range;

use crate::tree::{Arg, BlockKind, Command, FileKind, Typed};

/// A typed option of a command (rule P-14), with the index of its value in the arguments.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TypedOption {
    /// `-sketch <file> <x> <y>`: the path of a sketch.
    Sketch {
        /// The path.
        path: usize,
    },
    /// `-entrance <station>`: a station reference.
    Entrance {
        /// The station.
        station: usize,
    },
    /// `-survey <id>`: a survey reference.
    Survey {
        /// The survey.
        id: usize,
    },
}

/// The typed options of a command, in the order of its arguments.
#[must_use]
pub fn type_options(args: &[Arg]) -> Vec<TypedOption> {
    let mut options = Vec::new();
    for (index, arg) in args.iter().enumerate() {
        let value = index + 1;
        if value >= args.len() {
            break;
        }
        match arg.text.as_str() {
            "-sketch" => options.push(TypedOption::Sketch { path: value }),
            "-entrance" => options.push(TypedOption::Entrance { station: value }),
            "-survey" => options.push(TypedOption::Survey { id: value }),
            _ => {}
        }
    }
    options
}

/// The role of a command at its place: the kind of its file and the blocks that hold it,
/// outermost first (rule P-13).
#[must_use]
pub fn type_command(command: &Command, file: FileKind, blocks: &[BlockKind]) -> Typed {
    let innermost = blocks.last().copied();
    if matches!(innermost, Some(BlockKind::Comment | BlockKind::Lookup)) {
        return Typed::Generic;
    }
    let in_layout = innermost == Some(BlockKind::Layout);
    let in_data = file == FileKind::Data || blocks.contains(&BlockKind::Source);
    let has_first = !command.args.is_empty();
    match command.name.as_str() {
        "cs" if has_first => Typed::Cs { system: 0 },
        "map-image" if in_layout && command.args.len() >= 4 => Typed::MapImage { path: 3 },
        _ if in_layout => Typed::Generic,
        "input" if command.args.len() == 1 => Typed::Input { path: 0 },
        "source" if file == FileKind::Config && blocks.is_empty() && command.args.len() == 1 => {
            Typed::Source { path: 0 }
        }
        "export" if !in_data => Typed::Export {
            output: command
                .args
                .iter()
                .position(|arg| arg.text == "-o" || arg.text == "-output")
                .map(|index| index + 1)
                .filter(|&index| index < command.args.len()),
        },
        "select" | "unselect" if !in_data && has_first => Typed::Select { object: 0 },
        "import" if in_data && has_first => Typed::Import { path: 0 },
        "survey" if in_data && has_first => Typed::Survey { id: 0 },
        "scrap" if in_data && has_first => Typed::Scrap { id: 0 },
        "map" if in_data && has_first => Typed::Map { id: 0 },
        "equate" if in_data => Typed::Equate {
            stations: (0..command.args.len()).collect(),
        },
        "join" if in_data => Typed::Join {
            objects: command
                .args
                .iter()
                .take_while(|arg| !arg.text.starts_with('-'))
                .enumerate()
                .map(|(index, _)| index)
                .collect(),
        },
        "fix" if in_data && has_first => Typed::Fix { station: 0 },
        "bitmap" if innermost == Some(BlockKind::Surface) && has_first => Typed::Bitmap { path: 0 },
        _ => Typed::Generic,
    }
}

/// The background image of a `##XTHERION## xth_me_image_insert {…} {…} <file> …` line: the third
/// element of the Tcl list after the command (rule P-15). The result is the range of the element
/// in units of `classes` (see [`crate::text::ascii_class`]), braces or quotes included, and its text range
/// without them.
#[must_use]
pub fn xtherion_image(classes: &[u8]) -> Option<(Range<usize>, Range<usize>)> {
    let elements = tcl_elements(classes);
    let [marker, command, _, _, image, ..] = elements.as_slice() else {
        return None;
    };
    let is = |range: &Range<usize>, word: &str| classes[range.clone()] == *word.as_bytes();
    if !is(&marker.0, "##XTHERION##") || !is(&command.0, "xth_me_image_insert") {
        return None;
    }
    Some(image.clone())
}

/// The elements of a Tcl list: for each, its range, and its range without braces or quotes.
fn tcl_elements(classes: &[u8]) -> Vec<(Range<usize>, Range<usize>)> {
    let space = |class: u8| class.is_ascii_whitespace();
    let mut elements = Vec::new();
    let mut index = 0;
    loop {
        while index < classes.len() && space(classes[index]) {
            index += 1;
        }
        if index >= classes.len() {
            return elements;
        }
        let start = index;
        let inner = match classes[index] {
            b'{' => {
                let mut depth = 0_usize;
                let mut closed = false;
                while index < classes.len() {
                    let class = classes[index];
                    index += 1;
                    match class {
                        b'{' => depth += 1,
                        b'}' => {
                            depth -= 1;
                            if depth == 0 {
                                closed = true;
                                break;
                            }
                        }
                        _ => {}
                    }
                }
                start + 1..if closed { index - 1 } else { index }
            }
            b'"' => {
                index += 1;
                while index < classes.len() && classes[index] != b'"' {
                    index += 1;
                }
                let inner = start + 1..index;
                index = (index + 1).min(classes.len());
                inner
            }
            _ => {
                while index < classes.len() && !space(classes[index]) {
                    index += 1;
                }
                start..index
            }
        };
        elements.push((start..index, inner));
    }
}

#[cfg(test)]
mod tests {
    use super::xtherion_image;

    fn image(text: &str) -> Option<(&str, &str)> {
        let (range, inner) = xtherion_image(text.as_bytes())?;
        Some((&text[range], &text[inner]))
    }

    #[test]
    fn finds_the_image_of_xtherion() {
        assert_eq!(
            image("##XTHERION## xth_me_image_insert {838.825 1 1.0} {393.697 0} cave3.xvi 0 {}"),
            Some(("cave3.xvi", "cave3.xvi"))
        );
        assert_eq!(
            image("##XTHERION## xth_me_image_insert {1 1 1.0} {2 0} {my scan.jpg} 0 {}"),
            Some(("{my scan.jpg}", "my scan.jpg"))
        );
        assert_eq!(image("##XTHERION## xth_me_area_adjust 0 0 1 1"), None);
    }
}
