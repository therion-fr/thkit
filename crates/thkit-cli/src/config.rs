//! Configuration of a survey repository: the file `.thkit.toml` at its root (rules S-19 and S-20).

use std::path::{Path, PathBuf};

use serde::Deserialize;
use thkit_forge::Language;

/// Name of the configuration file, at the root of the repository.
pub(crate) const FILE_NAME: &str = ".thkit.toml";

/// Content of `.thkit.toml`. The file is optional: without it, every value takes its default.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Config {
    /// Section `[ngkarst]`.
    #[serde(default)]
    pub(crate) ngkarst: NgkarstConfig,
    /// Section `[scan]`.
    #[serde(default)]
    pub(crate) scan: ScanConfig,
    /// Section `[tracking]`.
    #[serde(default)]
    pub(crate) tracking: TrackingConfig,
}

/// Section `[tracking]`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct TrackingConfig {
    /// Language of the tracking issue that thkit opens: `fr` or `en`. `link-init --language`
    /// wins. An issue that exists keeps its own language.
    pub(crate) language: Option<Language>,
}

/// Section `[ngkarst]`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct NgkarstConfig {
    /// Address of the instance, with the subdomain of the organisation. `NGKARST_URL` wins.
    pub(crate) url: Option<String>,
}

/// Section `[scan]`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ScanConfig {
    /// Folders that the scan does not enter, relative to the root of the repository.
    #[serde(default)]
    pub(crate) exclude: Vec<PathBuf>,
}

/// Error of [`Config::load`].
#[derive(Debug, thiserror::Error)]
pub(crate) enum ConfigError {
    /// The file exists but cannot be read.
    #[error("cannot read {}: {source}", path.display())]
    Io {
        /// Path of the file.
        path: PathBuf,
        /// Error of the file system.
        source: std::io::Error,
    },
    /// The file is not valid: bad TOML, unknown key, wrong type.
    #[error("invalid {}: {source}", path.display())]
    Invalid {
        /// Path of the file.
        path: PathBuf,
        /// Error of the TOML reader; it names the line and the key.
        source: toml::de::Error,
    },
}

impl Config {
    /// Reads `.thkit.toml` in `root`, or gives the default configuration if the file does not
    /// exist.
    ///
    /// # Errors
    ///
    /// [`ConfigError`] if the file cannot be read or is not valid.
    pub(crate) fn load(root: &Path) -> Result<Self, ConfigError> {
        let path = root.join(FILE_NAME);
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Self::default());
            }
            Err(source) => return Err(ConfigError::Io { path, source }),
        };
        toml::from_str(&text).map_err(|source| ConfigError::Invalid { path, source })
    }
}

#[cfg(test)]
mod tests {
    use super::Config;
    use std::path::PathBuf;

    #[test]
    fn reads_every_key() {
        let config: Config = toml::from_str(
            "[ngkarst]\nurl = \"https://scasse.ngkarst.example\"\n[scan]\nexclude = [\"a/b\"]\n",
        )
        .unwrap();
        assert_eq!(
            config.ngkarst.url.as_deref(),
            Some("https://scasse.ngkarst.example")
        );
        assert_eq!(config.scan.exclude, [PathBuf::from("a/b")]);
        assert_eq!(config.tracking.language, None);
        assert_eq!(toml::from_str::<Config>("").unwrap(), Config::default());
    }

    #[test]
    fn reads_the_language_of_the_tracking_issue() {
        let config: Config = toml::from_str("[tracking]\nlanguage = \"en\"\n").unwrap();
        assert_eq!(config.tracking.language, Some(thkit_forge::Language::En));
        let error = toml::from_str::<Config>("[tracking]\nlanguage = \"de\"\n").unwrap_err();
        assert!(
            error.to_string().contains("unknown variant `de`"),
            "{error}"
        );
    }

    #[test]
    fn names_an_unknown_key() {
        let error = toml::from_str::<Config>("[scan]\nexcludes = []\n").unwrap_err();
        assert!(
            error.to_string().contains("unknown field `excludes`"),
            "{error}"
        );
    }

    #[test]
    fn a_missing_file_gives_the_defaults() {
        assert_eq!(
            Config::load(&std::env::temp_dir().join("thkit-no-such-folder")).unwrap(),
            Config::default()
        );
    }
}
