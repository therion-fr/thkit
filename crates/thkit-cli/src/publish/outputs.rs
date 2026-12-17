//! What to do with each output of a compilation (rules P-10 to P-12 of
//! `docs/specs/spec-publication.md`).

use thkit_ngkarst::UploadKind;
use thkit_visit::{MODEL, read_model_header};

use super::Produced;

/// Largest file that a service account deposits in a folder: 25 MiB (rule P-11).
pub(crate) const MAX_SIZE: u64 = 25 * 1_048_576;

/// A file to deposit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Deposit {
    /// Index of the file in the outputs of the compilation.
    pub(crate) index: usize,
    /// The name that the document gets.
    pub(crate) name: String,
    /// The type to ask for.
    pub(crate) kind: UploadKind,
    /// `true` for the log of the compilation: it does not count as a deposit of the project
    /// (rule P-13).
    pub(crate) journal: bool,
}

/// A file that the tool does not deposit, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Discard {
    pub(crate) name: String,
    pub(crate) reason: &'static str,
}

/// Why a file is discarded before any call (rules P-10, P-10b and P-11).
pub(crate) const HTML: &str = "HTML file, not sent: ngkarst refuses it";
pub(crate) const TOO_LARGE: &str = "over 25 MB, not sent";
pub(crate) const TOO_MANY: &str = "too many outputs, not sent";

/// A size for the report: in KB under 0.1 MB, else in MB.
pub(crate) fn size_text(bytes: u64) -> String {
    let tenths = bytes.saturating_mul(10) / 1_048_576;
    if tenths == 0 {
        format!("{} KB", bytes.div_ceil(1024))
    } else {
        format!("{}.{} MB", tenths / 10, tenths % 10)
    }
}

/// The decision on the outputs of one compilation.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Plan {
    pub(crate) deposit: Vec<Deposit>,
    pub(crate) discard: Vec<Discard>,
    /// The number of warnings in the log of the compilation (rule P-10a).
    pub(crate) warnings: usize,
    /// `true` if the model has no coordinate system that ngkarst can use: the relief will be
    /// not applicable (rule P-10c). Only [`inspect`] reads the model.
    pub(crate) relief_missing: bool,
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

/// The most outputs that a project deposits, the model included and the log not (rule P-10b).
pub(crate) const MAX_OUTPUTS: usize = 200;

/// The name of the log of a compilation (rule P-10a).
const JOURNAL: &str = "therion.log";

/// The path of the log of the project of `thconfig`, in the outputs of the compilation.
fn journal_path(thconfig: &str) -> String {
    thconfig.rsplit_once('/').map_or_else(
        || JOURNAL.to_owned(),
        |(folder, _)| format!("{folder}/{JOURNAL}"),
    )
}

/// The number of lines of the log that carry the word `warning`, in any case (rule P-10a). A
/// project without a log, or with a log that cannot be read, has none.
pub(crate) fn journal_warnings(thconfig: &str, outputs: &[Produced]) -> usize {
    let wanted = journal_path(thconfig);
    outputs
        .iter()
        .find(|output| output.relative == wanted)
        .and_then(|output| std::fs::read(&output.path).ok())
        .map_or(0, |bytes| {
            String::from_utf8_lossy(&bytes)
                .lines()
                .filter(|line| line.to_ascii_lowercase().contains("warning"))
                .count()
        })
}

/// The most bytes that the reader of the header takes from the model: the title is short.
const HEADER_BYTES: u64 = 64 * 1024;

/// `true` if the model of the compilation has no coordinate system that ngkarst can lay on a
/// relief (rule P-10c). A model that cannot be read has none.
pub(crate) fn relief_missing(outputs: &[Produced]) -> bool {
    use std::io::Read;

    let Some(model) = outputs
        .iter()
        .find(|output| file_name(&output.relative) == MODEL)
    else {
        return false;
    };
    let mut bytes = Vec::new();
    let read = std::fs::File::open(&model.path)
        .and_then(|file| file.take(HEADER_BYTES).read_to_end(&mut bytes));
    read.is_err() || !read_model_header(&bytes).is_ok_and(|header| header.has_relief_cs())
}

/// Reads the log and the model, then sorts the outputs (see [`plan`]).
pub(crate) fn inspect(thconfig: &str, outputs: &[Produced]) -> Plan {
    let mut plan = plan(thconfig, outputs, journal_warnings(thconfig, outputs));
    plan.relief_missing = relief_missing(outputs);
    plan
}

/// The type that ngkarst gets for a file (rule P-10).
fn kind_of(name: &str) -> UploadKind {
    match extension(name).as_str() {
        "pdf" | "svg" | "png" => UploadKind::Survey,
        "kml" | "kmz" => UploadKind::SurveyKml,
        "lox" | "3d" | "th" | "th2" | "thconfig" | "tro" | "trox" | "xtb" => {
            UploadKind::SurveySoftware
        }
        _ => UploadKind::Other,
    }
}

/// Sorts the outputs of the project of `thconfig` into files to deposit and files to discard.
/// `warnings` is the number of warnings of the log (see [`journal_warnings`]): the log is
/// deposited if it is not zero.
pub(crate) fn plan(thconfig: &str, outputs: &[Produced], warnings: usize) -> Plan {
    let mut plan = Plan {
        warnings,
        ..Plan::default()
    };
    let journal = journal_path(thconfig);
    let mut kept: Vec<(usize, String)> = Vec::new();
    let mut log: Option<usize> = None;
    for (index, output) in outputs.iter().enumerate() {
        let name = file_name(&output.relative);
        let extension = extension(name);
        // Never cited (rule P-10).
        if matches!(extension.as_str(), "xvi" | "crc")
            || (name.starts_with("thkit-") && name != MODEL)
        {
            continue;
        }
        if extension == "log" {
            if output.relative == journal && warnings > 0 {
                log = Some(index);
            }
            continue;
        }
        if matches!(extension.as_str(), "html" | "htm" | "xhtml") {
            plan.discard.push(Discard {
                name: name.to_owned(),
                reason: HTML,
            });
        } else if output.size > MAX_SIZE {
            plan.discard.push(Discard {
                name: name.to_owned(),
                reason: TOO_LARGE,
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
    // The model leads (rule P-13) and the limit never discards it (rule P-10b).
    kept.sort_by_key(|(_, name)| name != MODEL);
    for (rank, (index, name)) in kept.iter().enumerate() {
        let is_model = name == MODEL;
        if rank >= MAX_OUTPUTS {
            plan.discard.push(Discard {
                name: name.clone(),
                reason: TOO_MANY,
            });
            continue;
        }
        let name = if is_model {
            model_name(thconfig, &others)
        } else {
            name.clone()
        };
        plan.deposit.push(Deposit {
            index: *index,
            kind: kind_of(&name),
            name,
            journal: false,
        });
    }
    if let Some(index) = log {
        if outputs[index].size > MAX_SIZE {
            plan.discard.push(Discard {
                name: JOURNAL.to_owned(),
                reason: TOO_LARGE,
            });
        } else {
            plan.deposit.push(Deposit {
                index,
                name: JOURNAL.to_owned(),
                kind: UploadKind::Other,
                journal: true,
            });
        }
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

    use super::{MAX_OUTPUTS, MAX_SIZE, journal_warnings, plan};
    use crate::publish::Produced;

    fn produced(relative: &str, size: u64) -> Produced {
        Produced {
            relative: relative.to_owned(),
            size,
            path: PathBuf::from(relative),
        }
    }

    #[test]
    fn a_size_is_short_to_read() {
        assert_eq!(super::size_text(1), "1 KB");
        assert_eq!(super::size_text(50_000), "49 KB");
        assert_eq!(super::size_text(1_258_292), "1.2 MB");
        assert_eq!(super::size_text(MAX_SIZE), "25.0 MB");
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
        let plan = plan("zone/P9/thconfig", &outputs, 0);
        let deposits: Vec<(&str, UploadKind)> = plan
            .deposit
            .iter()
            .map(|d| (d.name.as_str(), d.kind))
            .collect();
        assert_eq!(
            deposits,
            [
                ("P9.3d", UploadKind::SurveySoftware),
                ("plan.pdf", UploadKind::Survey),
                ("cave.kml", UploadKind::SurveyKml),
                ("cave.lox", UploadKind::SurveySoftware),
                ("data.csv", UploadKind::Other),
            ]
        );
        let discards: Vec<(&str, &str)> = plan
            .discard
            .iter()
            .map(|d| (d.name.as_str(), d.reason))
            .collect();
        assert_eq!(
            discards,
            [("index.html", super::HTML), ("big.svg", super::TOO_LARGE)]
        );
    }

    #[test]
    fn a_file_of_exactly_twenty_megabytes_goes() {
        let plan = plan("t", &[produced("out.pdf", MAX_SIZE)], 0);
        assert_eq!(plan.deposit.len(), 1);
        assert_eq!(plan.discard.len(), 0);
    }

    #[test]
    fn the_model_keeps_its_fixed_name_when_another_output_has_the_name() {
        let outputs = [produced("a/P9.3d", 1), produced("a/thkit-model.3d", 1)];
        let plan = plan("zone/P9/thconfig", &outputs, 0);
        let names: Vec<&str> = plan.deposit.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(names, ["thkit-model.3d", "P9.3d"]);
        // A `thconfig` at the root has no folder name.
        let plan = super::plan("thconfig", &[produced("thkit-model.3d", 1)], 0);
        assert_eq!(plan.deposit[0].name, "model.3d");
    }

    #[test]
    fn two_files_with_one_name_keep_their_path() {
        let outputs = [produced("a/x/plan.pdf", 1), produced("a/y/Plan.pdf", 1)];
        let plan = plan("a/thconfig", &outputs, 0);
        let names: Vec<&str> = plan.deposit.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(names, ["a_x_plan.pdf", "a_y_Plan.pdf"]);
    }

    #[test]
    fn each_extension_gets_its_type() {
        let cases = [
            ("a.pdf", UploadKind::Survey),
            ("a.svg", UploadKind::Survey),
            ("a.png", UploadKind::Survey),
            ("a.kml", UploadKind::SurveyKml),
            ("a.kmz", UploadKind::SurveyKml),
            ("a.lox", UploadKind::SurveySoftware),
            ("a.3d", UploadKind::SurveySoftware),
            ("a.th", UploadKind::SurveySoftware),
            ("a.th2", UploadKind::SurveySoftware),
            ("a.thconfig", UploadKind::SurveySoftware),
            ("a.tro", UploadKind::SurveySoftware),
            ("a.trox", UploadKind::SurveySoftware),
            ("a.xtb", UploadKind::SurveySoftware),
            ("a.plt", UploadKind::Other),
            ("a.dxf", UploadKind::Other),
            ("a.csv", UploadKind::Other),
            ("a.txt", UploadKind::Other),
            ("a.sql", UploadKind::Other),
            ("a.zip", UploadKind::Other),
            ("a.PDF", UploadKind::Survey),
        ];
        let outputs: Vec<Produced> = cases.iter().map(|(name, _)| produced(name, 1)).collect();
        let plan = plan("t", &outputs, 0);
        let got: Vec<(&str, UploadKind)> = plan
            .deposit
            .iter()
            .map(|d| (d.name.as_str(), d.kind))
            .collect();
        assert_eq!(got, cases);
    }

    #[test]
    fn the_log_goes_with_a_warning_and_stays_without() {
        let outputs = [
            produced("zone/P9/out.pdf", 1),
            produced("zone/P9/therion.log", 1),
            produced("zone/other/therion.log", 1),
            produced("zone/P9/extra.log", 1),
        ];
        let with = plan("zone/P9/thconfig", &outputs, 3);
        let deposits: Vec<(&str, UploadKind, bool)> = with
            .deposit
            .iter()
            .map(|d| (d.name.as_str(), d.kind, d.journal))
            .collect();
        assert_eq!(
            deposits,
            [
                ("out.pdf", UploadKind::Survey, false),
                ("therion.log", UploadKind::Other, true)
            ]
        );
        assert_eq!(with.warnings, 3);
        let without = plan("zone/P9/thconfig", &outputs, 0);
        assert_eq!(without.deposit.len(), 1);
        assert_eq!(without.discard.len(), 0);
        // A `thconfig` at the root has its log at the root.
        let root = plan("thconfig", &[produced("therion.log", 1)], 1);
        assert_eq!(root.deposit.len(), 1);
    }

    #[test]
    fn the_log_is_read_for_its_warnings() {
        let folder = std::env::temp_dir().join(format!("thkit-outputs-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("therion.log");
        std::fs::write(&path, "therion: Warning -- one\nfine\nWARNING two\n").unwrap();
        let log = Produced {
            relative: "p/therion.log".to_owned(),
            size: 1,
            path,
        };
        assert_eq!(
            journal_warnings("p/thconfig", std::slice::from_ref(&log)),
            2
        );
        assert_eq!(journal_warnings("q/thconfig", &[log]), 0);
        assert_eq!(journal_warnings("p/thconfig", &[]), 0);
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn the_limit_keeps_the_model_and_counts_it() {
        let mut outputs: Vec<Produced> = (0..MAX_OUTPUTS)
            .map(|n| produced(&format!("a/f{n:03}.csv"), 1))
            .collect();
        outputs.push(produced("a/thkit-model.3d", 1));
        assert_eq!(outputs.len(), MAX_OUTPUTS + 1);
        let plan = plan("a/thconfig", &outputs, 0);
        assert_eq!(plan.deposit.len(), MAX_OUTPUTS);
        assert_eq!(plan.deposit[0].name, "a.3d");
        assert_eq!(plan.discard.len(), 1);
        assert_eq!(plan.discard[0].name, "f199.csv");
        assert_eq!(plan.discard[0].reason, super::TOO_MANY);
    }

    #[test]
    fn the_log_stays_outside_the_limit() {
        let mut outputs: Vec<Produced> = (0..MAX_OUTPUTS)
            .map(|n| produced(&format!("a/f{n:03}.csv"), 1))
            .collect();
        outputs.push(produced("a/therion.log", 1));
        let plan = plan("a/thconfig", &outputs, 1);
        assert_eq!(plan.deposit.len(), MAX_OUTPUTS + 1);
        assert_eq!(plan.discard.len(), 0);
    }

    #[test]
    fn the_model_is_the_first_deposit() {
        let outputs = [produced("a/x.pdf", 1), produced("a/thkit-model.3d", 1)];
        let plan = plan("a/thconfig", &outputs, 0);
        assert_eq!(plan.deposit[0].name, "a.3d");
    }
}
