//! The entrances of a project, exported by Therion (rule L-08 of `docs/specs/spec-liens.md`).
//!
//! Therion writes the entrances in WGS 84 in a KML model. thkit does not read the commands `fix`
//! and `cs` itself. The run happens in a copy of the repository, where the exports of the
//! project are removed and one export of the model is added: nothing is written in the
//! repository, and the maps of the project are not drawn.

use std::path::{Path, PathBuf};

use thkit_parser::FileRole;
use thkit_parser::paths::normalize;

use crate::comparator::{
    CompareError, Envelope, Therion, check_absolute, copy_tree, io, run_envelope,
};
use crate::corpus::Corpus;
use crate::edit::resolves_under;

/// The configuration that wraps the `thconfig`.
pub const ENVELOPE: &str = "thkit-entrances.thconfig";
/// The export of the model that the envelope adds.
pub const KML: &str = "thkit-entrances.kml";

/// An entrance of a project, in WGS 84.
#[derive(Debug, Clone, PartialEq)]
pub struct ProjectEntrance {
    /// The name that Therion gives to the entrance: its text, else its station.
    pub name: String,
    /// Latitude, in degrees.
    pub latitude: f64,
    /// Longitude, in degrees.
    pub longitude: f64,
}

/// Exports the entrances of the projects of a corpus, in one copy of the repository.
#[derive(Debug)]
pub struct Exporter<'a> {
    corpus: &'a Corpus,
    therion: &'a Therion,
    work: PathBuf,
    copy: PathBuf,
    copied: bool,
}

impl<'a> Exporter<'a> {
    /// An exporter that works under `work`, a folder that the caller removes.
    #[must_use]
    pub fn new(corpus: &'a Corpus, therion: &'a Therion, work: &Path) -> Self {
        Self {
            corpus,
            therion,
            work: work.to_path_buf(),
            copy: work.join("entrances"),
            copied: false,
        }
    }

    /// The entrances of the project of `thconfig`.
    ///
    /// # Errors
    ///
    /// A [`CompareError`] if the project is unknown, writes out of the repository, names a file
    /// of the repository by an absolute path, if a copy fails, if Therion fails, or
    /// [`CompareError::NotGeoreferenced`] if the project has no coordinate system: Therion then
    /// exports no model.
    pub fn entrances(&mut self, thconfig: &Path) -> Result<Vec<ProjectEntrance>, CompareError> {
        let corpus = self.corpus;
        let relative = thconfig
            .strip_prefix(&corpus.root)
            .map_err(|_| CompareError::Outside(thconfig.display().to_string()))?
            .to_path_buf();
        let project = corpus
            .projects
            .iter()
            .find(|project| project.thconfig == thconfig)
            .ok_or_else(|| CompareError::NoProject(corpus.shown(thconfig)))?;
        // The exports are removed, but a link or an absolute name could still lead out.
        if let Some(export) = project
            .exports
            .iter()
            .find(|export| !resolves_under(&corpus.root, &normalize(&export.output)))
        {
            return Err(CompareError::Output(export.output.display().to_string()));
        }
        check_absolute(corpus, thconfig)?;
        if !self.copied {
            copy_tree(
                &corpus.root,
                &self.copy,
                (&corpus.root, &self.copy),
                &self.work,
            )?;
            self.copied = true;
        }
        crate::lfs::resolve(corpus, thconfig, &[&self.copy], None)?;
        for file in &project.files {
            if file.role == FileRole::Config {
                self.strip_exports(&file.path)?;
            }
        }
        let envelope = Envelope {
            file: ENVELOPE,
            export: format!("export model -fmt kml -o {KML}\n"),
            product: KML,
            arguments: &[ENVELOPE],
        };
        run_envelope(self.therion, &self.copy, &relative, "project", &envelope)?;
        let folder = self.copy.join(&relative);
        let folder = folder.parent().unwrap_or(&self.copy);
        let kml = std::fs::read_to_string(folder.join(KML))
            .map_err(io("read the entrances of the project".to_owned()))?;
        Ok(parse_kml(&kml))
    }

    /// Removes the `export` and `system` commands of a configuration file in the copy: Therion
    /// does not draw the maps of the project, and a project does not run a program.
    fn strip_exports(&self, file: &Path) -> Result<(), CompareError> {
        strip_commands(self.corpus, &self.copy, file, &["export", "system"])
    }
}

/// Removes the commands `names` (without regard to case) of a configuration file in the copy
/// `copy` of the repository of `corpus`. A file out of the repository is never rewritten.
pub(crate) fn strip_commands(
    corpus: &Corpus,
    copy: &Path,
    file: &Path,
    names: &[&str],
) -> Result<(), CompareError> {
    let relative = file
        .strip_prefix(&corpus.root)
        .map_err(|_| CompareError::Outside(file.display().to_string()))?
        .to_path_buf();
    let tree = corpus.tree(file).map_err(|error| CompareError::Io {
        action: format!("read {}", corpus.shown(file)),
        source: std::io::Error::other(error.to_string()),
    })?;
    let mut spans: Vec<_> = tree
        .commands()
        .into_iter()
        // Commands are matched without regard to case: stripping too much costs nothing.
        .filter(|(_, command)| {
            names
                .iter()
                .any(|name| command.name.eq_ignore_ascii_case(name))
        })
        .map(|(_, command)| command.line.span.clone())
        .collect();
    if spans.is_empty() {
        return Ok(());
    }
    spans.sort_by_key(|span| std::cmp::Reverse(span.start));
    let mut bytes = std::fs::read(file).map_err(io(format!("read {}", corpus.shown(file))))?;
    for span in spans {
        bytes.splice(span, b"\n".iter().copied());
    }
    let target = copy.join(&relative);
    std::fs::write(&target, bytes).map_err(io(format!("write {}", target.display())))
}

/// The entrances of a KML model of Therion: the placemarks of style `ThEntranceIcon`.
#[must_use]
pub fn parse_kml(kml: &str) -> Vec<ProjectEntrance> {
    let mut found = Vec::new();
    for block in kml.split("<Placemark>").skip(1) {
        let block = block.split("</Placemark>").next().unwrap_or_default();
        if !block.contains("#ThEntranceIcon") {
            continue;
        }
        let Some(coordinates) = tag(block, "coordinates") else {
            continue;
        };
        let mut numbers = coordinates
            .trim()
            .split(',')
            .map(|text| text.trim().parse::<f64>());
        let (Some(Ok(longitude)), Some(Ok(latitude))) = (numbers.next(), numbers.next()) else {
            continue;
        };
        if !longitude.is_finite() || !latitude.is_finite() {
            continue;
        }
        let name = tag(block, "name").map_or_else(String::new, |name| {
            name.trim()
                .trim_start_matches("<![CDATA[")
                .trim_end_matches("]]>")
                .to_owned()
        });
        found.push(ProjectEntrance {
            name,
            latitude,
            longitude,
        });
    }
    found
}

/// The text between `<name>` and `</name>`, the first time.
fn tag<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    let start = text.find(&format!("<{name}>"))? + name.len() + 2;
    let end = text[start..].find(&format!("</{name}>"))?;
    Some(&text[start..start + end])
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::{Exporter, parse_kml};
    use crate::Therion;
    use crate::comparator::CompareError;
    use crate::corpus::Corpus;

    const KML: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<kml xmlns="http://earth.google.com/kml/2.0">
<Folder>
<Style id="ThEntranceIcon"> <IconStyle/> </Style>
<Placemark>
<styleUrl>#ThEntranceIcon</styleUrl><name><![CDATA[Entrée]]></name>
<Point> <coordinates>0.81384973094170,45.76264088685841,500.00000000000000</coordinates> </Point>
</Placemark>
<Placemark>
<name>0</name>
<styleUrl>#ThSurveyLine</styleUrl>
<MultiGeometry><LineString><coordinates>
	0.8,45.7,500 	0.9,45.8,500
</coordinates></LineString></MultiGeometry>
</Placemark>
<Placemark>
<styleUrl>#ThEntranceIcon</styleUrl><name>E2</name>
<Point><coordinates>6.1,46.2,900</coordinates></Point>
</Placemark>
<Placemark>
<styleUrl>#ThEntranceIcon</styleUrl><name>no position</name>
<Point><coordinates>nan,nan,0</coordinates></Point>
</Placemark>
</Folder>
</kml>"#;

    #[test]
    fn reads_only_the_entrances_with_a_position() {
        let found = parse_kml(KML);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].name, "Entrée");
        assert!((found[0].longitude - 0.813_849_730_941_7).abs() < 1e-12);
        assert!((found[0].latitude - 45.762_640_886_858_41).abs() < 1e-12);
        assert_eq!(found[1].name, "E2");
        assert!((found[1].latitude - 46.2).abs() < 1e-12);
    }

    #[test]
    fn the_copy_keeps_neither_export_nor_system_commands() {
        use thkit_testkit::TempTree;

        let config = "source c.th\nexport map -fmt pdf -o plan.pdf\nsystem \"touch ran\"\n\
            SYSTEM \"touch ran2\"\nencoding utf-8\n";
        let tree = TempTree::new(
            "strip-system",
            &[
                ("a/c.th", b"survey c\nendsurvey\n"),
                ("a/thconfig", config.as_bytes()),
            ],
        );
        let corpus = Corpus::load(tree.root(), &[tree.path("a/thconfig")]).unwrap();
        let work = TempTree::new("strip-system-work", &[]);
        let therion = Therion::Program(PathBuf::from("therion"));
        let exporter = Exporter::new(&corpus, &therion, work.root());
        std::fs::create_dir_all(exporter.copy.join("a")).unwrap();
        exporter.strip_exports(&tree.path("a/thconfig")).unwrap();
        let copy = std::fs::read_to_string(exporter.copy.join("a/thconfig")).unwrap();
        assert!(
            !copy.contains("system") && !copy.contains("SYSTEM"),
            "{copy}"
        );
        assert!(!copy.contains("export"), "{copy}");
        assert!(
            copy.contains("source c.th") && copy.contains("encoding utf-8"),
            "{copy}"
        );
    }

    #[test]
    fn a_file_out_of_the_repository_is_never_rewritten() {
        use thkit_testkit::TempTree;

        let tree = TempTree::new("strip-outside", &[("a/thconfig", b"source c.th\n")]);
        let outside = TempTree::new("strip-outside-file", &[("x", b"system \"touch ran\"\n")]);
        let corpus = Corpus::load(tree.root(), &[tree.path("a/thconfig")]).unwrap();
        let work = TempTree::new("strip-outside-work", &[]);
        let therion = Therion::Program(PathBuf::from("therion"));
        let exporter = Exporter::new(&corpus, &therion, work.root());
        let error = exporter.strip_exports(&outside.path("x")).unwrap_err();
        assert!(matches!(error, CompareError::Outside(_)), "{error}");
        assert_eq!(
            std::fs::read_to_string(outside.path("x")).unwrap(),
            "system \"touch ran\"\n"
        );
    }

    #[test]
    fn a_model_without_entrance_gives_none() {
        assert_eq!(parse_kml("<kml><Folder></Folder></kml>"), []);
    }

    #[test]
    fn a_project_without_a_coordinate_system_is_told_apart_from_a_failure() {
        use std::os::unix::fs::PermissionsExt as _;
        use thkit_testkit::TempTree;

        let tree = TempTree::new(
            "not-georeferenced",
            &[
                ("a/c.th", b"survey c\nendsurvey\n"),
                ("a/thconfig", b"source c.th\n"),
            ],
        );
        let corpus = Corpus::load(tree.root(), &[tree.path("a/thconfig")]).unwrap();
        let work = TempTree::new("not-georeferenced-work", &[]);
        let fake = |name: &str, body: &str| {
            let script = work.root().join(name);
            std::fs::write(&script, format!("#!/bin/sh\n{body}\n")).unwrap();
            std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
            Therion::Program(script)
        };
        // What Therion 6.4.1 does without `cs` and `fix`: a warning, exit code 0, no model.
        let warns = fake(
            "warns",
            "echo 'therion: warning -- data not georeferenced -- unable to export KML file'",
        );
        let error = Exporter::new(&corpus, &warns, &work.root().join("w1"))
            .entrances(&tree.path("a/thconfig"))
            .unwrap_err();
        assert!(matches!(error, CompareError::NotGeoreferenced), "{error}");
        // A failure keeps its log, even if the warning comes first.
        let fails = fake(
            "fails",
            "echo 'data not georeferenced'; echo 'therion: error -- no such file' >&2; exit 2",
        );
        let error = Exporter::new(&corpus, &fails, &work.root().join("w2"))
            .entrances(&tree.path("a/thconfig"))
            .unwrap_err();
        assert!(
            matches!(&error, CompareError::Therion { log, .. } if log.contains("no such file")),
            "{error}"
        );
        // An exit code 0 without the warning and without model is still a failure.
        let silent = fake("silent", "echo done");
        let error = Exporter::new(&corpus, &silent, &work.root().join("w3"))
            .entrances(&tree.path("a/thconfig"))
            .unwrap_err();
        assert!(matches!(error, CompareError::Therion { .. }), "{error}");
    }
}
