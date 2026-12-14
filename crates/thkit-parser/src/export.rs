//! The outputs that a `thconfig` declares with `export` (rules S-14 and S-15).

use std::path::{Path, PathBuf};

use crate::paths::normalize;

/// Nature of an export: the first argument of `export`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ExportKind {
    /// `map`
    Map,
    /// `atlas`
    Atlas,
    /// `model`
    Model,
    /// `database`
    Database,
    /// `survey-list`
    SurveyList,
    /// `cave-list`
    CaveList,
    /// `continuation-list`
    ContinuationList,
}

impl ExportKind {
    /// The kind that a Therion token names.
    #[must_use]
    pub fn from_token(token: &str) -> Option<Self> {
        Some(match token {
            "map" => Self::Map,
            "atlas" => Self::Atlas,
            "model" => Self::Model,
            "database" => Self::Database,
            "survey-list" => Self::SurveyList,
            "cave-list" => Self::CaveList,
            "continuation-list" => Self::ContinuationList,
            _ => return None,
        })
    }

    /// The Therion token of the kind.
    #[must_use]
    pub fn token(self) -> &'static str {
        match self {
            Self::Map => "map",
            Self::Atlas => "atlas",
            Self::Model => "model",
            Self::Database => "database",
            Self::SurveyList => "survey-list",
            Self::CaveList => "cave-list",
            Self::ContinuationList => "continuation-list",
        }
    }

    fn is_table(self) -> bool {
        matches!(
            self,
            Self::SurveyList | Self::CaveList | Self::ContinuationList
        )
    }

    /// Canonical format of a `-fmt` value: the aliases of Therion (`3d` for `survex`…) map to
    /// one name. `None` if Therion does not know the value for this kind.
    fn canonical_format(self, value: &str) -> Option<&'static str> {
        let known: &[(&str, &str)] = match self {
            Self::Map => &[
                ("bbox", "bbox"),
                ("dxf", "dxf"),
                ("esri", "shp"),
                ("kml", "kml"),
                ("pdf", "pdf"),
                ("shapefile", "shp"),
                ("shapefiles", "shp"),
                ("shp", "shp"),
                ("survex", "survex"),
                ("svg", "svg"),
                ("th2", "th2"),
                ("xhtml", "xhtml"),
                ("xvi", "xvi"),
            ],
            Self::Atlas => &[("pdf", "pdf")],
            Self::Model => &[
                ("3d", "survex"),
                ("3dmf", "3dmf"),
                ("compass", "compass"),
                ("dxf", "dxf"),
                ("esri", "shp"),
                ("kml", "kml"),
                ("loch", "loch"),
                ("shapefile", "shp"),
                ("shapefiles", "shp"),
                ("shp", "shp"),
                ("survex", "survex"),
                ("vrml", "vrml"),
            ],
            Self::Database => &[("csv", "csv"), ("sql", "sql")],
            Self::SurveyList | Self::CaveList | Self::ContinuationList => &[
                ("dbf", "dbf"),
                ("html", "html"),
                ("kml", "kml"),
                ("text", "txt"),
                ("txt", "txt"),
            ],
        };
        known
            .iter()
            .find(|(token, _)| *token == value)
            .map(|&(_, canonical)| canonical)
    }

    /// Format that Therion takes from the extension of the output, when no `-fmt` is given.
    fn format_from_extension(self, output: &str) -> Option<&'static str> {
        let extension = Path::new(output)
            .extension()?
            .to_string_lossy()
            .to_ascii_lowercase();
        let known: &[(&str, &str)] = match self {
            Self::Map => &[
                ("pdf", "pdf"),
                ("svg", "svg"),
                ("xhtml", "xhtml"),
                ("xvi", "xvi"),
            ],
            Self::Atlas => &[("pdf", "pdf")],
            Self::Model => &[
                ("plt", "compass"),
                ("3d", "survex"),
                ("wrl", "vrml"),
                ("vrml", "vrml"),
                ("3dmf", "3dmf"),
            ],
            Self::Database => &[("sql", "sql"), ("csv", "csv")],
            Self::SurveyList | Self::CaveList | Self::ContinuationList => {
                &[("txt", "txt"), ("html", "html"), ("htm", "html")]
            }
        };
        known
            .iter()
            .find(|(known, _)| *known == extension)
            .map(|&(_, format)| format)
    }

    fn default_format(self) -> Option<&'static str> {
        match self {
            Self::Map | Self::Atlas => Some("pdf"),
            Self::Model => Some("loch"),
            Self::Database => None,
            Self::SurveyList | Self::CaveList | Self::ContinuationList => Some("html"),
        }
    }

    /// Name of the output when the export has no `-o`.
    fn default_output(self, format: Option<&str>) -> String {
        let format = format.unwrap_or("sql");
        if self.is_table() {
            return format!("table.{format}");
        }
        let extension = match format {
            "loch" => "lox",
            "survex" => "3d",
            "compass" => "plt",
            "vrml" => "wrl",
            "therion" => "thm",
            other => other,
        };
        format!("cave.{extension}")
    }
}

/// One `export` command of a project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Export {
    /// Nature of the export.
    pub kind: ExportKind,
    /// Format: the `-fmt` option, else the extension of the output, else the default of the kind.
    /// `None` for a `database` export whose format Therion cannot tell (Therion fails on it).
    pub format: Option<String>,
    /// Projection of a `map` or `atlas` (`plan` by default); `None` for the other kinds.
    pub projection: Option<String>,
    /// Output file, normalized, relative to the folder where Therion runs: the folder of the
    /// `thconfig`.
    pub output: PathBuf,
    /// `true` if the export names its output with `-o`.
    pub explicit_output: bool,
    /// File that holds the `export` command.
    pub file: PathBuf,
    /// Line of the command in that file.
    pub line: usize,
}

/// Why an `export` command was not understood.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub(crate) enum ExportError {
    #[error("export without a type")]
    MissingKind,
    #[error("unknown export type `{0}`")]
    UnknownKind(String),
    #[error("option `{0}` without a value")]
    MissingValue(String),
    #[error("unknown export format `{0}`")]
    UnknownFormat(String),
}

/// Reads the arguments of an `export` command. `base` is the folder where Therion runs.
pub(crate) fn parse_export(
    args: &[String],
    base: &Path,
    file: &Path,
    line: usize,
) -> Result<Export, ExportError> {
    let (kind_token, options) = args.split_first().ok_or(ExportError::MissingKind)?;
    let kind = ExportKind::from_token(kind_token)
        .ok_or_else(|| ExportError::UnknownKind(kind_token.clone()))?;
    let mut format = None;
    let mut projection = None;
    let mut output = None;
    let mut options = options.iter();
    while let Some(option) = options.next() {
        let slot = match option.as_str() {
            "-fmt" | "-format" => &mut format,
            "-proj" | "-projection" if matches!(kind, ExportKind::Map | ExportKind::Atlas) => {
                &mut projection
            }
            "-o" | "-output" => &mut output,
            _ => continue,
        };
        let value = options
            .next()
            .ok_or_else(|| ExportError::MissingValue(option.clone()))?;
        *slot = Some(value.clone());
    }
    let format = match format {
        Some(value) => Some(
            kind.canonical_format(&value)
                .ok_or(ExportError::UnknownFormat(value))?,
        ),
        None => output
            .as_deref()
            .and_then(|output| kind.format_from_extension(output))
            .or_else(|| kind.default_format()),
    };
    let explicit_output = output.is_some();
    let output = output.unwrap_or_else(|| kind.default_output(format));
    Ok(Export {
        kind,
        format: format.map(str::to_owned),
        projection: matches!(kind, ExportKind::Map | ExportKind::Atlas)
            .then(|| projection.unwrap_or_else(|| "plan".to_owned())),
        output: normalize(&base.join(output)),
        explicit_output,
        file: file.to_path_buf(),
        line,
    })
}

#[cfg(test)]
mod tests {
    use super::{Export, ExportError, ExportKind, parse_export};
    use crate::text::split_args;
    use std::path::{Path, PathBuf};

    fn export(line: &str) -> Result<Export, ExportError> {
        parse_export(
            &split_args(line),
            Path::new("/r/a"),
            Path::new("/r/a/thconfig"),
            1,
        )
    }

    #[test]
    fn reads_format_projection_and_output() {
        let export = export("map -proj extended -fmt xvi -layout l -o ../coupe.xvi").unwrap();
        assert_eq!(export.kind, ExportKind::Map);
        assert_eq!(export.format.as_deref(), Some("xvi"));
        assert_eq!(export.projection.as_deref(), Some("extended"));
        assert_eq!(export.output, PathBuf::from("/r/coupe.xvi"));
        assert!(export.explicit_output);
    }

    #[test]
    fn takes_the_format_from_the_extension_then_the_default() {
        assert_eq!(
            export("model -o out/m.3d").unwrap().format.as_deref(),
            Some("survex")
        );
        assert_eq!(
            export("model -o m.kml").unwrap().format.as_deref(),
            Some("loch")
        );
        assert_eq!(export("map").unwrap().format.as_deref(), Some("pdf"));
        assert_eq!(
            export("survey-list -o l.htm").unwrap().format.as_deref(),
            Some("html")
        );
        assert_eq!(export("database -o db").unwrap().format, None);
    }

    #[test]
    fn names_the_default_output() {
        assert_eq!(
            export("model").unwrap().output,
            PathBuf::from("/r/a/cave.lox")
        );
        assert_eq!(
            export("model -fmt 3d").unwrap().output,
            PathBuf::from("/r/a/cave.3d")
        );
        assert_eq!(
            export("map -fmt svg").unwrap().output,
            PathBuf::from("/r/a/cave.svg")
        );
        assert_eq!(
            export("cave-list -fmt txt").unwrap().output,
            PathBuf::from("/r/a/table.txt")
        );
        assert!(!export("model").unwrap().explicit_output);
    }

    #[test]
    fn projection_belongs_to_maps() {
        assert_eq!(export("map").unwrap().projection.as_deref(), Some("plan"));
        assert_eq!(export("model -proj x").unwrap().projection, None);
    }

    #[test]
    fn rejects_what_therion_rejects() {
        assert_eq!(export("").map(|e| e.kind), Err(ExportError::MissingKind));
        assert_eq!(
            export("plan"),
            Err(ExportError::UnknownKind("plan".to_owned()))
        );
        assert_eq!(
            export("map -o"),
            Err(ExportError::MissingValue("-o".to_owned()))
        );
        assert_eq!(
            export("map -fmt 3d"),
            Err(ExportError::UnknownFormat("3d".to_owned()))
        );
    }
}
