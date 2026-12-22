//! The clues that point a `thconfig` to a cavity, and the decision (rules L-04 to L-12 of
//! `docs/specs/spec-liens.md`).

use std::collections::BTreeMap;

use thkit_ngkarst::{Cavity, Entrance, Position};
use thkit_parser::tree::{LineKind, Node, SourceFile};

use super::names::Words;

/// Distance under which an entrance of the project points to an entrance of ngkarst (rule L-06).
pub(crate) const MAX_DISTANCE_METRES: f64 = 100.0;

/// Most proposals written for one `thconfig` (rule L-12).
pub(crate) const MAX_PROPOSALS: usize = 5;

/// What the decision needs to know of a project.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Facts {
    /// Path of the `thconfig` relative to the root, with `/`.
    pub(crate) thconfig: String,
    /// Names of the outputs of its active exports, without extension.
    pub(crate) exports: Vec<String>,
    /// Entrances that Therion exports for the project (rule L-08).
    pub(crate) entrances: Vec<Position>,
}

/// One clue that points to a cavity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Clue {
    /// The name of a folder of the `thconfig` agrees with the cavity.
    Directory(String),
    /// The name of an output agrees with the cavity.
    Export(String),
    /// An entrance of the project lies near an entrance of the cavity.
    Entrance(u32),
    /// The `thconfig` declares the cavity (rule L-11b), among this number of declared cavities.
    Declaration(usize),
}

/// A name written in the tracking issue, without what Markdown would act on: a link, a mention,
/// a table cell, a line break.
pub(crate) fn plain(name: &str) -> String {
    name.chars()
        .map(|c| match c {
            '[' | ']' | '(' | ')' | '<' | '>' | '`' | '@' | '|' | '\n' | '\r' | '*' | '_' | '#'
            | '!' => ' ',
            other => other,
        })
        .collect()
}

impl Clue {
    /// The text written in the tracking issue (rule L-07).
    pub(crate) fn text(&self) -> String {
        match self {
            Self::Directory(name) => format!("directory « {} »", plain(name)),
            Self::Export(name) => format!("export « {} »", plain(name)),
            Self::Entrance(metres) => format!("entrance {metres} m"),
            Self::Declaration(1) => "declaration in the thconfig".to_owned(),
            Self::Declaration(count) => {
                format!("declaration in the thconfig, one of {count} cavities declared")
            }
        }
    }

    fn kind(&self) -> u8 {
        match self {
            Self::Directory(_) => 0,
            Self::Export(_) => 1,
            Self::Entrance(_) => 2,
            Self::Declaration(_) => 3,
        }
    }
}

/// A cavity that at least one clue points to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Candidate {
    /// Uuid of the cavity.
    pub(crate) uuid: String,
    /// Name of the cavity.
    pub(crate) name: String,
    /// The clues, in the order directory, exports, entrance.
    pub(crate) clues: Vec<Clue>,
    /// A clue rests on a word of name or on an entrance, not on a code alone (rule L-11).
    pub(crate) named: bool,
}

impl Candidate {
    /// Number of different kinds of clues (rule L-07).
    pub(crate) fn strength(&self) -> usize {
        let mut kinds: Vec<u8> = self.clues.iter().map(Clue::kind).collect();
        kinds.sort_unstable();
        kinds.dedup();
        kinds.len()
    }

    /// The text of the clues, for a proposal.
    pub(crate) fn clue_text(&self) -> String {
        self.clues
            .iter()
            .map(Clue::text)
            .collect::<Vec<_>>()
            .join(", ")
    }
}

/// What to do with a `thconfig` (rules L-11 and L-12).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Decision {
    /// A candidate with two kinds of clues at least, one of them not a code alone, and no rival
    /// that comes near: write the link.
    Link(Candidate),
    /// Wait for a human, with the best candidates.
    Propose(Vec<Candidate>),
    /// No cavity matches.
    NoCandidate,
}

/// Names of the folders that can name the project: the folder of the `thconfig`, else its
/// parent when the first gives no usable name (rule L-04).
fn directory_name(thconfig: &str) -> Option<&str> {
    let mut parts: Vec<&str> = thconfig.split('/').collect();
    parts.pop();
    parts
        .iter()
        .rev()
        .take(2)
        .copied()
        .find(|name| Words::of(name).is_usable())
}

/// The cavities that the clues point to, for one project (rules L-04 to L-06).
pub(crate) fn candidates(
    facts: &Facts,
    cavities: &[Cavity],
    entrances: &[Entrance],
) -> Vec<Candidate> {
    let mut found: BTreeMap<String, Candidate> = BTreeMap::new();
    let mut add = |cavity: &Cavity, clue: Clue, named: bool| {
        let candidate = found
            .entry(cavity.uuid.clone())
            .or_insert_with(|| Candidate {
                uuid: cavity.uuid.clone(),
                name: cavity.name.clone(),
                clues: Vec::new(),
                named: false,
            });
        candidate.named |= named;
        if !candidate.clues.contains(&clue) {
            candidate.clues.push(clue);
        }
    };
    if let Some(directory) = directory_name(&facts.thconfig) {
        let words = Words::of(directory);
        for cavity in cavities {
            let other = Words::of(&cavity.name);
            if words.agrees_with(&other) {
                add(
                    cavity,
                    Clue::Directory(directory.to_owned()),
                    words.names_both(&other),
                );
            }
        }
    }
    for export in &facts.exports {
        let words = Words::of(export);
        for cavity in cavities {
            let other = Words::of(&cavity.name);
            if words.agrees_with(&other) {
                add(
                    cavity,
                    Clue::Export(export.clone()),
                    words.names_both(&other),
                );
            }
        }
    }
    // The nearest pair of entrances, for each cavity.
    let mut nearest: BTreeMap<&str, f64> = BTreeMap::new();
    for entrance in entrances {
        let (Some(position), Some(cavity)) = (entrance.position, entrance.cavity.as_ref()) else {
            continue;
        };
        for own in &facts.entrances {
            let distance = distance_metres(*own, position);
            if distance <= MAX_DISTANCE_METRES {
                let best = nearest.entry(cavity.uuid.as_str()).or_insert(distance);
                *best = best.min(distance);
            }
        }
    }
    for cavity in cavities {
        if let Some(distance) = nearest.get(cavity.uuid.as_str()) {
            #[allow(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "a distance of 0 to 100 m, rounded"
            )]
            add(cavity, Clue::Entrance(distance.round() as u32), true);
        }
    }
    let mut candidates: Vec<Candidate> = found.into_values().collect();
    for candidate in &mut candidates {
        candidate.clues.sort_by_key(Clue::kind);
    }
    candidates
}

/// The decision of `link-init` for a project (rules L-11 and L-12).
pub(crate) fn decide(mut candidates: Vec<Candidate>) -> Decision {
    candidates.sort_by(|left, right| {
        right
            .strength()
            .cmp(&left.strength())
            .then_with(|| left.name.cmp(&right.name))
            .then_with(|| left.uuid.cmp(&right.uuid))
    });
    if candidates.is_empty() {
        return Decision::NoCandidate;
    }
    if leads(&candidates) {
        return Decision::Link(candidates.remove(0));
    }
    candidates.truncate(MAX_PROPOSALS);
    Decision::Propose(candidates)
}

/// The first candidate of the list, sorted by strength, is sure enough to be linked (rule L-11):
/// it has two kinds of clues at least, one of them not a code alone, and every rival has one kind
/// of clue only and two kinds less than it. A rival that rests on a lone entrance is a neighbour
/// of the right cavity, not a second reading of the name.
fn leads(candidates: &[Candidate]) -> bool {
    let Some((first, rivals)) = candidates.split_first() else {
        return false;
    };
    first.strength() >= 2
        && first.named
        && rivals
            .iter()
            .all(|rival| rival.strength() <= 1 && first.strength() >= rival.strength() + 2)
}

/// The keyword that opens a declaration (rule L-11b), in lower case.
const DECLARATION_KEYWORD: &str = "ngkarst:";

/// The word that follows the keyword of a declaration (rule L-11b), in lower case.
const DECLARATION_OBJECT: &str = "cavite";

/// `text` without `prefix` at its start, if it starts with it in any case of ASCII letters.
fn strip_prefix_ignoring_case<'t>(text: &'t str, prefix: &str) -> Option<&'t str> {
    let head = text.get(..prefix.len())?;
    if head.eq_ignore_ascii_case(prefix) {
        text.get(prefix.len()..)
    } else {
        None
    }
}

/// `true` for a uuid in its canonical form: 32 hexadecimal digits in groups of 8-4-4-4-12.
fn is_uuid(text: &str) -> bool {
    text.len() == 36
        && text.char_indices().all(|(index, c)| match index {
            8 | 13 | 18 | 23 => c == '-',
            _ => c.is_ascii_hexdigit(),
        })
}

/// The uuid that one comment line declares (rule L-11b), in lower case:
/// `# ngkarst: cavite <uuid>`. Any other text declares nothing.
pub(crate) fn declared_uuid(line: &str) -> Option<String> {
    let rest = line.trim_start().strip_prefix('#')?.trim_start();
    let rest = strip_prefix_ignoring_case(rest, DECLARATION_KEYWORD)?.trim_start();
    let rest = strip_prefix_ignoring_case(rest, DECLARATION_OBJECT)?;
    if !rest.starts_with([' ', '\t']) {
        return None;
    }
    let uuid = rest.trim();
    is_uuid(uuid).then(|| uuid.to_ascii_lowercase())
}

/// The uuids that the comment lines of a `thconfig` declare (rule L-11b), once each, in the order
/// of the file.
pub(crate) fn declarations(file: &SourceFile) -> Vec<String> {
    fn walk(nodes: &[Node], found: &mut Vec<String>) {
        for node in nodes {
            match node {
                Node::Line(line) if line.kind == LineKind::Comment => {
                    if let Some(uuid) = declared_uuid(&line.line.text)
                        && !found.contains(&uuid)
                    {
                        found.push(uuid);
                    }
                }
                Node::Block(block) => walk(&block.nodes, found),
                Node::Line(_) | Node::Command(_) => {}
            }
        }
    }
    let mut found = Vec::new();
    walk(&file.nodes, &mut found);
    found
}

/// What the declarations of a `thconfig` decide (rule L-11b).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Declared {
    /// The `thconfig` declares no cavity: the other clues decide.
    Nothing,
    /// The `thconfig` declares one cavity, and ngkarst has it: link it.
    Known(Candidate),
    /// The declaration cannot be linked, for this reason: no link, and a proposal for each
    /// declared cavity.
    Refused(String, Vec<Candidate>),
}

/// The decision of the declarations of a `thconfig` (rule L-11b).
pub(crate) fn declared(uuids: &[String], cavities: &[Cavity]) -> Declared {
    let count = uuids.len();
    let candidates: Vec<Candidate> = uuids
        .iter()
        .map(|uuid| {
            let known = cavities
                .iter()
                .find(|cavity| cavity.uuid.eq_ignore_ascii_case(uuid));
            Candidate {
                uuid: known.map_or_else(|| uuid.clone(), |cavity| cavity.uuid.clone()),
                name: known
                    .map_or_else(|| "not in ngkarst".to_owned(), |cavity| cavity.name.clone()),
                clues: vec![Clue::Declaration(count)],
                named: known.is_some(),
            }
        })
        .collect();
    match candidates.as_slice() {
        [] => Declared::Nothing,
        [single] if single.named => Declared::Known(single.clone()),
        [single] => Declared::Refused(
            format!("the declared cavity {} is not in ngkarst", single.uuid),
            candidates,
        ),
        _ => Declared::Refused(
            format!(
                "the thconfig declares {count} cavities: {}",
                uuids.join(", ")
            ),
            candidates,
        ),
    }
}

/// The proposals of a `thconfig` whose declaration cannot be linked (rule L-11b): the declared
/// cavities first, then the candidates of the other clues, at most [`MAX_PROPOSALS`]. A candidate
/// that is also declared gets the clue of the declaration.
pub(crate) fn with_declared(declared: Vec<Candidate>, others: Vec<Candidate>) -> Vec<Candidate> {
    let mut list = declared;
    for mut other in others {
        if let Some(same) = list.iter_mut().find(|known| known.uuid == other.uuid) {
            other.clues.append(&mut same.clues);
            *same = other;
        } else {
            list.push(other);
        }
    }
    list.truncate(MAX_PROPOSALS);
    list
}

/// Great-circle distance between two positions, in metres (haversine).
fn distance_metres(left: Position, right: Position) -> f64 {
    const EARTH_RADIUS_METRES: f64 = 6_371_000.0;
    let (lat1, lat2) = (left.latitude.to_radians(), right.latitude.to_radians());
    let delta_lat = lat2 - lat1;
    let delta_lon = (right.longitude - left.longitude).to_radians();
    let a =
        (delta_lat / 2.0).sin().powi(2) + lat1.cos() * lat2.cos() * (delta_lon / 2.0).sin().powi(2);
    2.0 * EARTH_RADIUS_METRES * a.sqrt().asin()
}

#[cfg(test)]
mod tests {
    use super::{
        Candidate, Clue, Decision, Declared, Facts, candidates, decide, declarations, declared,
        declared_uuid, directory_name, with_declared,
    };
    use thkit_ngkarst::{Cavity, CavityRef, Entrance, Position};
    use thkit_parser::tree::{FileKind, parse};

    const UUID: &str = "0b7c2a6e-2f3d-4c1b-9a8e-5d4f3c2b1a09";
    const OTHER: &str = "1c8d3b7f-3a4e-4d2c-8b9f-6e5a4d3c2b1a";

    #[test]
    fn a_comment_line_declares_a_cavity() {
        let expected = Some(UUID.to_owned());
        assert_eq!(
            declared_uuid(&format!("# ngkarst: cavite {UUID}")),
            expected
        );
        assert_eq!(
            declared_uuid(&format!("  #ngkarst:cavite\t{UUID}  ")),
            expected
        );
        assert_eq!(
            declared_uuid(&format!("# NGKARST: Cavite {}", UUID.to_uppercase())),
            expected
        );
    }

    #[test]
    fn any_other_comment_declares_nothing() {
        for line in [
            format!("ngkarst: cavite {UUID}"),
            format!("# ngkarst cavite {UUID}"),
            format!("# ngkarst: cavité {UUID}"),
            format!("# ngkarst: cavites {UUID}"),
            format!("# ngkarst: cavite{UUID}"),
            format!("# ngkarst: entree {UUID}"),
            format!("# ngkarst: cavite {UUID} Gouffre P9"),
            format!("# ngkarst: cavite {{{UUID}}}"),
            "# ngkarst: cavite 0b7c2a6e2f3d4c1b9a8e5d4f3c2b1a09".to_owned(),
            "# ngkarst: cavite 0b7c2a6e-2f3d-4c1b-9a8e-5d4f3c2b1a0g".to_owned(),
            "# ngkarst: cavite".to_owned(),
            "# ngkarst: cavite é".to_owned(),
        ] {
            assert_eq!(declared_uuid(&line), None, "{line}");
        }
    }

    #[test]
    fn the_declarations_come_from_the_comments_of_the_thconfig_once_each() {
        let text = format!(
            "# ngkarst: cavite {UUID}\nsource cavite\n# ngkarst: cavite {}\n\
             layout l\n  # ngkarst: cavite {OTHER}\nendlayout\n\
             export map -o x.pdf # ngkarst: cavite 2d9e4c80-4b5f-4e3d-9ca0-7f6b5e4d3c2b\n",
            UUID.to_uppercase()
        );
        let file = parse(
            std::path::Path::new("thconfig"),
            text.into_bytes(),
            FileKind::Config,
        );
        assert_eq!(declarations(&file), [UUID, OTHER]);
    }

    #[test]
    fn a_known_declared_cavity_is_linked() {
        let cavities = [cavity(UUID, "Gouffre P9")];
        let Declared::Known(candidate) = declared(&[UUID.to_owned()], &cavities) else {
            panic!("a link is expected");
        };
        assert_eq!(candidate.uuid, UUID);
        assert_eq!(candidate.clue_text(), "declaration in the thconfig");
        assert_eq!(declared(&[], &cavities), Declared::Nothing);
    }

    #[test]
    fn an_unknown_declared_cavity_is_refused() {
        let Declared::Refused(reason, list) =
            declared(&[UUID.to_owned()], &[cavity(OTHER, "Gouffre Z1")])
        else {
            panic!("a refusal is expected");
        };
        assert_eq!(
            reason,
            format!("the declared cavity {UUID} is not in ngkarst")
        );
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].name, "not in ngkarst");
    }

    #[test]
    fn two_declared_cavities_are_refused_even_if_both_are_known() {
        let cavities = [cavity(UUID, "Gouffre P9"), cavity(OTHER, "Gouffre Z1")];
        let Declared::Refused(reason, list) =
            declared(&[UUID.to_owned(), OTHER.to_owned()], &cavities)
        else {
            panic!("a refusal is expected");
        };
        assert_eq!(
            reason,
            format!("the thconfig declares 2 cavities: {UUID}, {OTHER}")
        );
        assert_eq!(
            list[1].clue_text(),
            "declaration in the thconfig, one of 2 cavities declared"
        );
    }

    #[test]
    fn a_declared_cavity_that_a_clue_points_to_is_one_proposal() {
        let declared_one = Candidate {
            uuid: UUID.to_owned(),
            name: "not in ngkarst".to_owned(),
            clues: vec![Clue::Declaration(2)],
            named: false,
        };
        let pointed = Candidate {
            uuid: UUID.to_owned(),
            name: "Gouffre P9".to_owned(),
            clues: vec![Clue::Directory("P9".to_owned())],
            named: true,
        };
        let list = with_declared(vec![declared_one], vec![pointed, candidate("b", 1, true)]);
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].name, "Gouffre P9");
        assert_eq!(
            list[0].clue_text(),
            "directory « P9 », declaration in the thconfig, one of 2 cavities declared"
        );
        assert_eq!(list[1].uuid, "b");
    }

    fn cavity(uuid: &str, name: &str) -> Cavity {
        Cavity {
            uuid: uuid.to_owned(),
            name: name.to_owned(),
            entrances: 1,
        }
    }

    fn entrance(cavity: &Cavity, latitude: f64, longitude: f64) -> Entrance {
        Entrance {
            uuid: format!("e-{}", cavity.uuid),
            name: None,
            cavity: Some(CavityRef {
                uuid: cavity.uuid.clone(),
                name: cavity.name.clone(),
            }),
            position: Some(Position {
                latitude,
                longitude,
            }),
        }
    }

    fn facts(thconfig: &str, exports: &[&str], entrances: &[(f64, f64)]) -> Facts {
        Facts {
            thconfig: thconfig.to_owned(),
            exports: exports.iter().map(|name| (*name).to_owned()).collect(),
            entrances: entrances
                .iter()
                .map(|&(latitude, longitude)| Position {
                    latitude,
                    longitude,
                })
                .collect(),
        }
    }

    #[test]
    fn a_name_cannot_write_markdown_in_the_issue() {
        let text = Clue::Export("x](https://evil.example) @admin\n| a".to_owned()).text();
        assert!(!text.contains(['[', ']', '(', '@', '|', '\n']), "{text}");
    }

    #[test]
    fn the_directory_name_skips_generic_folders() {
        assert_eq!(directory_name("zone-5/P9/cavite.thconfig"), Some("P9"));
        assert_eq!(directory_name("zone-5/P9/topo/thconfig"), Some("P9"));
        assert_eq!(directory_name("thconfig"), None);
        assert_eq!(directory_name("topo/thconfig"), None);
        assert_eq!(directory_name("zone/P9/3d/thconfig"), Some("P9"));
    }

    #[test]
    fn two_clues_made_of_the_same_code_do_not_link() {
        let cavities = [cavity("c1", "Gouffre Martel A2")];
        let found = candidates(&facts("zone-sud/A2/thconfig", &["a2"], &[]), &cavities, &[]);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].strength(), 2);
        assert!(matches!(decide(found), Decision::Propose(_)));
    }

    #[test]
    fn one_candidate_with_two_kinds_of_clues_links() {
        let cave = cavity("u1", "Gouffre Martel P9");
        let other = cavity("u2", "Gouffre Z1");
        let found = candidates(
            &facts("zone-5/P9/thconfig", &["martel-p9"], &[]),
            &[cave.clone(), other],
            &[],
        );
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].strength(), 2);
        let Decision::Link(link) = decide(found) else {
            panic!("a link is expected");
        };
        assert_eq!(link.uuid, "u1");
        assert_eq!(link.clue_text(), "directory « P9 », export « martel-p9 »");
    }

    #[test]
    fn one_kind_of_clue_waits_for_a_human() {
        let cave = cavity("u1", "Gouffre P9");
        let found = candidates(&facts("zone-5/P9/thconfig", &["plan"], &[]), &[cave], &[]);
        assert_eq!(found[0].strength(), 1);
        assert!(matches!(decide(found), Decision::Propose(list) if list.len() == 1));
    }

    #[test]
    fn two_exports_are_one_clue() {
        let cave = cavity("u1", "Gouffre P9");
        let found = candidates(
            &facts("t/thconfig", &["p9", "gouffre-p9"], &[]),
            &[cave],
            &[],
        );
        assert_eq!(found[0].clues.len(), 2);
        assert_eq!(found[0].strength(), 1);
    }

    #[test]
    fn two_candidates_wait_even_with_many_clues() {
        let first = cavity("u1", "Martel A2");
        let second = cavity("u2", "Martel A3");
        let found = candidates(
            &facts("zone/martel/thconfig", &["martel"], &[]),
            &[first, second],
            &[],
        );
        assert_eq!(found.len(), 2);
        assert!(matches!(decide(found), Decision::Propose(list) if list.len() == 2));
    }

    /// A candidate with the first `kinds` kinds of clues: directory, export, entrance.
    fn candidate(uuid: &str, kinds: usize, named: bool) -> Candidate {
        Candidate {
            uuid: uuid.to_owned(),
            name: uuid.to_uppercase(),
            clues: [
                Clue::Directory("d".into()),
                Clue::Export("e".into()),
                Clue::Entrance(1),
            ]
            .into_iter()
            .take(kinds)
            .collect(),
            named,
        }
    }

    #[test]
    fn a_candidate_with_three_clues_beats_a_neighbour_with_one() {
        // The case of FLT12: its directory, its export and an entrance at 1 m, against a cavity
        // whose entrance is 81 m away. 0.00073 degree of latitude is about 81 m.
        let flt12 = cavity("u1", "FLT12");
        let sd124 = cavity("u2", "SD124");
        let found = candidates(
            &facts(
                "zone-2/FLT12/cavite.thconfig",
                &["FLT12-plan", "FLT12"],
                &[(45.0, 6.0)],
            ),
            &[flt12.clone(), sd124.clone()],
            &[
                entrance(&flt12, 45.00001, 6.0),
                entrance(&sd124, 45.00073, 6.0),
            ],
        );
        assert_eq!(found.len(), 2);
        let Decision::Link(link) = decide(found) else {
            panic!("a link is expected");
        };
        assert_eq!(link.uuid, "u1");
        assert_eq!(
            link.clue_text(),
            "directory « FLT12 », export « FLT12-plan », export « FLT12 », entrance 1 m"
        );
    }

    #[test]
    fn two_kinds_of_clues_against_one_wait() {
        // Two kinds less one is a gap of one: the rule asks for two.
        let list = vec![candidate("a", 2, true), candidate("b", 1, true)];
        assert!(matches!(decide(list), Decision::Propose(list) if list.len() == 2));
    }

    #[test]
    fn candidates_with_as_many_clues_wait() {
        let list = vec![candidate("a", 3, true), candidate("b", 3, true)];
        assert!(matches!(decide(list), Decision::Propose(list) if list.len() == 2));
    }

    #[test]
    fn a_rival_with_two_kinds_of_clues_makes_the_decision_wait() {
        let list = vec![
            candidate("a", 3, true),
            candidate("b", 2, true),
            candidate("c", 1, true),
        ];
        assert!(matches!(decide(list), Decision::Propose(list) if list.len() == 3));
    }

    #[test]
    fn every_rival_must_be_far_behind() {
        let list = vec![
            candidate("a", 3, true),
            candidate("b", 1, true),
            candidate("c", 1, true),
        ];
        assert!(matches!(decide(list), Decision::Link(link) if link.uuid == "a"));
    }

    #[test]
    fn a_candidate_that_rests_on_a_code_alone_does_not_beat_its_rivals() {
        let list = vec![candidate("a", 3, false), candidate("b", 1, true)];
        assert!(matches!(decide(list), Decision::Propose(_)));
    }

    #[test]
    fn a_network_and_its_cavities_are_told_apart_by_their_codes() {
        let network = cavity("u0", "Réseau de la Diau");
        let cave = cavity("u1", "Diau A2");
        let found = candidates(&facts("diau/a2/thconfig", &[], &[]), &[network, cave], &[]);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].uuid, "u1");
    }

    #[test]
    fn an_entrance_within_100_metres_is_a_clue() {
        let cave = cavity("u1", "Gouffre Bournillon");
        let far = cavity("u2", "Gouffre Loin");
        // 0.0005 degree of latitude is about 55.6 m.
        let near_entrance = entrance(&cave, 45.0005, 6.0);
        let far_entrance = entrance(&far, 45.01, 6.0);
        let found = candidates(
            &facts("x/thconfig", &[], &[(45.0, 6.0)]),
            &[cave, far],
            &[near_entrance, far_entrance],
        );
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].clues, vec![Clue::Entrance(56)]);
    }

    #[test]
    fn an_entrance_without_position_is_ignored() {
        let cave = cavity("u1", "Gouffre Bournillon");
        let mut hidden = entrance(&cave, 45.0, 6.0);
        hidden.position = None;
        let found = candidates(
            &facts("x/thconfig", &[], &[(45.0, 6.0)]),
            &[cave],
            &[hidden],
        );
        assert_eq!(found, []);
        assert_eq!(decide(found), Decision::NoCandidate);
    }

    #[test]
    fn proposals_are_the_strongest_first_and_at_most_five() {
        let make = |index: usize, strength: usize| Candidate {
            uuid: format!("u{index}"),
            name: format!("C{index}"),
            clues: [
                Clue::Directory("d".into()),
                Clue::Export("e".into()),
                Clue::Entrance(1),
            ]
            .into_iter()
            .take(strength)
            .collect(),
            named: true,
        };
        let list: Vec<Candidate> = (0..7).map(|index| make(index, 1 + index % 3)).collect();
        let Decision::Propose(proposals) = decide(list) else {
            panic!("proposals are expected");
        };
        assert_eq!(proposals.len(), 5);
        assert!(
            proposals
                .windows(2)
                .all(|pair| pair[0].strength() >= pair[1].strength())
        );
        assert_eq!(proposals[0].strength(), 3);
    }
}
