//! What to do with each output of a compilation (rules P-10 to P-12 of
//! `docs/specs/spec-publication.md`).

use thkit_ngkarst::UploadKind;
use thkit_visit::MODEL;

use super::Produced;

/// Largest file that a service account deposits in a folder: 20 MiB (rule P-11).
pub(crate) const MAX_SIZE: u64 = 20 * 1_048_576;

/// A file to deposit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Deposit {
    /// Index of the file in the outputs of the compilation.
    pub(crate) index: usize,
    /// The name that the document gets.
    pub(crate) name: String,
    /// The type to ask for.
    pub(crate) kind: Option<UploadKind>,
}

/// A file that the tool does not deposit, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Discard {
    pub(crate) name: String,
    pub(crate) reason: &'static str,
}

/// The decision on the outputs of one compilation.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Plan {
    pub(crate) deposit: Vec<Deposit>,
    pub(crate) discard: Vec<Discard>,
}

fn file_name(relative: &str) -> &str {
    relative.rsplit('/').next().unwrap_or(relative)
}

fn extension(name: &str) -> String {
    name.rsplit_once('.')
        .map_or_else(String::new, |(_, extension)| extension.to_ascii_lowercase())
}

/// The name of the deposited model (rule P-06): the folder of the `thconfig`, with `.3d`.
fn model_name(thconfig: &str, others: &[String]) -> String {
    let stem = thconfig
        .rsplit('/')
        .nth(1)
        .filter(|folder| !folder.is_empty())
        .unwrap_or("model");
    let name = format!("{stem}.3d");
    if others.iter().any(|other| other.eq_ignore_ascii_case(&name)) {
        MODEL.to_owned()
    } else {
        name
    }
}

/// Sorts the outputs of the project of `thconfig` into files to deposit and files to discard.
pub(crate) fn plan(thconfig: &str, outputs: &[Produced]) -> Plan {
    let mut plan = Plan::default();
    let mut kept: Vec<(usize, String)> = Vec::new();
    for (index, output) in outputs.iter().enumerate() {
        let name = file_name(&output.relative);
        let extension = extension(name);
        // Never cited (rule P-10).
        if matches!(extension.as_str(), "xvi" | "log" | "crc")
            || (name.starts_with("thkit-") && name != MODEL)
        {
            continue;
        }
        if matches!(extension.as_str(), "html" | "htm" | "xhtml") {
            plan.discard.push(Discard {
                name: name.to_owned(),
                reason: "format refused by ngkarst",
            });
        } else if output.size > MAX_SIZE {
            plan.discard.push(Discard {
                name: name.to_owned(),
                reason: "over 20 MB",
            });
        } else {
            kept.push((index, name.to_owned()));
        }
    }
    let others: Vec<String> = kept
        .iter()
        .filter(|(_, name)| name != MODEL)
        .map(|(_, name)| name.clone())
        .collect();
    for (index, name) in &kept {
        let name = if name == MODEL {
            model_name(thconfig, &others)
        } else {
            name.clone()
        };
        let kind = match extension(&name).as_str() {
            "pdf" | "svg" | "png" => Some(UploadKind::Survey),
            "kml" | "kmz" => Some(UploadKind::SurveyKml),
            "lox" | "3d" => Some(UploadKind::SurveySoftware),
            _ => None,
        };
        plan.deposit.push(Deposit {
            index: *index,
            name,
            kind,
        });
    }
    // Two files with one name keep their path (rule P-12).
    let names: Vec<String> = plan.deposit.iter().map(|d| d.name.to_lowercase()).collect();
    for deposit in &mut plan.deposit {
        if names
            .iter()
            .filter(|name| **name == deposit.name.to_lowercase())
            .count()
            > 1
        {
            deposit.name = outputs[deposit.index].relative.replace('/', "_");
        }
    }
    plan
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use thkit_ngkarst::UploadKind;

    use super::{MAX_SIZE, plan};
    use crate::publish::Produced;

    fn produced(relative: &str, size: u64) -> Produced {
        Produced {
            relative: relative.to_owned(),
            size,
            path: PathBuf::from(relative),
        }
    }

    #[test]
    fn sorts_the_outputs_by_extension() {
        let outputs = [
            produced("a/out/plan.pdf", 10),
            produced("a/out/plan.XVI", 10),
            produced("a/therion.log", 10),
            produced("a/out/cave.kml", 10),
            produced("a/out/cave.lox", 10),
            produced("a/out/index.html", 10),
            produced("a/out/big.svg", MAX_SIZE + 1),
            produced("a/out/data.csv", 10),
            produced("a/thkit-model.3d", 10),
            produced("a/thkit-other.txt", 10),
        ];
        let plan = plan("zone/P9/thconfig", &outputs);
        let deposits: Vec<(&str, Option<UploadKind>)> = plan
            .deposit
            .iter()
            .map(|d| (d.name.as_str(), d.kind))
            .collect();
        assert_eq!(
            deposits,
            [
                ("plan.pdf", Some(UploadKind::Survey)),
                ("cave.kml", Some(UploadKind::SurveyKml)),
                ("cave.lox", Some(UploadKind::SurveySoftware)),
                ("data.csv", None),
                ("P9.3d", Some(UploadKind::SurveySoftware)),
            ]
        );
        let discards: Vec<(&str, &str)> = plan
            .discard
            .iter()
            .map(|d| (d.name.as_str(), d.reason))
            .collect();
        assert_eq!(
            discards,
            [
                ("index.html", "format refused by ngkarst"),
                ("big.svg", "over 20 MB")
            ]
        );
    }

    #[test]
    fn a_file_of_exactly_twenty_megabytes_goes() {
        let plan = plan("t", &[produced("out.pdf", MAX_SIZE)]);
        assert_eq!(plan.deposit.len(), 1);
        assert_eq!(plan.discard.len(), 0);
    }

    #[test]
    fn the_model_keeps_its_fixed_name_when_another_output_has_the_name() {
        let outputs = [produced("a/P9.3d", 1), produced("a/thkit-model.3d", 1)];
        let plan = plan("zone/P9/thconfig", &outputs);
        let names: Vec<&str> = plan.deposit.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(names, ["P9.3d", "thkit-model.3d"]);
        // A `thconfig` at the root has no folder name.
        let plan = super::plan("thconfig", &[produced("thkit-model.3d", 1)]);
        assert_eq!(plan.deposit[0].name, "model.3d");
    }

    #[test]
    fn two_files_with_one_name_keep_their_path() {
        let outputs = [produced("a/x/plan.pdf", 1), produced("a/y/Plan.pdf", 1)];
        let plan = plan("a/thconfig", &outputs);
        let names: Vec<&str> = plan.deposit.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(names, ["a_x_plan.pdf", "a_y_Plan.pdf"]);
    }
}
