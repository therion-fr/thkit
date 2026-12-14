//! Typed commands and options (rules P-12 to P-15 of `docs/specs/spec-parseur.md`).
//!
//! A typed command gives the role of the arguments that name an object or a file. The role is an
//! index into [`Command::args`](crate::tree::Command::args): the tree keeps the text and the
//! position of each argument once.

use crate::tree::{Arg, BlockKind, Command, FileKind, Position, Typed};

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
        "select" if !in_data && has_first => Typed::Select { object: 0 },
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
/// element of the Tcl list after the command (rule P-15). `place` gives the position of a
/// character index of `text`.
pub fn xtherion_image(text: &str, place: impl Fn(usize) -> Position) -> Option<Arg> {
    let chars: Vec<char> = text.chars().collect();
    let mut elements = tcl_elements(&chars);
    let (marker, _) = elements.next()?;
    let (command, _) = elements.next()?;
    if marker != "##XTHERION##" || command != "xth_me_image_insert" {
        return None;
    }
    let (path, index) = elements.nth(2)?;
    Some(Arg {
        text: path,
        position: place(index),
    })
}

/// The elements of a Tcl list, with the character index where each starts.
fn tcl_elements(chars: &[char]) -> impl Iterator<Item = (String, usize)> + '_ {
    let mut index = 0;
    std::iter::from_fn(move || {
        while index < chars.len() && chars[index].is_whitespace() {
            index += 1;
        }
        if index >= chars.len() {
            return None;
        }
        let start = index;
        let mut element = String::new();
        match chars[index] {
            '{' => {
                let mut depth = 0_usize;
                while index < chars.len() {
                    let character = chars[index];
                    index += 1;
                    match character {
                        '{' => {
                            depth += 1;
                            if depth == 1 {
                                continue;
                            }
                        }
                        '}' => {
                            depth -= 1;
                            if depth == 0 {
                                break;
                            }
                        }
                        _ => {}
                    }
                    element.push(character);
                }
            }
            '"' => {
                index += 1;
                while index < chars.len() && chars[index] != '"' {
                    element.push(chars[index]);
                    index += 1;
                }
                index += 1;
            }
            _ => {
                while index < chars.len() && !chars[index].is_whitespace() {
                    element.push(chars[index]);
                    index += 1;
                }
            }
        }
        Some((element, start))
    })
}

#[cfg(test)]
mod tests {
    use super::xtherion_image;
    use crate::tree::Position;

    #[test]
    fn finds_the_image_of_xtherion() {
        let place = |index| Position {
            line: 1,
            column: index + 1,
        };
        let image = xtherion_image(
            "##XTHERION## xth_me_image_insert {838.825 1 1.0} {393.697 0} cave3.xvi 0 {}",
            place,
        );
        assert_eq!(
            image.map(|arg| (arg.text, arg.position.column)),
            Some(("cave3.xvi".to_owned(), 62))
        );
        let braced = xtherion_image(
            "##XTHERION## xth_me_image_insert {1 1 1.0} {2 0} {my scan.jpg} 0 {}",
            place,
        );
        assert_eq!(braced.map(|arg| arg.text), Some("my scan.jpg".to_owned()));
        assert_eq!(
            xtherion_image("##XTHERION## xth_me_area_adjust 0 0 1 1", place),
            None
        );
    }
}
