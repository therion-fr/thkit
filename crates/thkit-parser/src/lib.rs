//! Lossless parser of Therion projects.
//!
//! The parser reads a Therion project (a `thconfig` and the files it sources) into a syntax
//! tree that keeps every byte of the input, so that a visitor can rewrite one command and leave
//! the rest of the file untouched. It lands with issue #5; this crate only names the version of
//! Therion whose syntax it follows.

/// Version of Therion whose syntax the parser follows.
///
/// The Docker image of the repository builds this exact version (`THERION_VERSION` in the
/// `Dockerfile`); `cargo xtask therion-version` checks that both agree.
pub const THERION_VERSION: &str = "6.4.1";

#[cfg(test)]
mod tests {
    use super::THERION_VERSION;

    #[test]
    fn therion_version_is_major_minor_patch() {
        let parts: Vec<&str> = THERION_VERSION.split('.').collect();
        assert_eq!(parts.len(), 3, "{THERION_VERSION}");
        for part in parts {
            assert!(part.parse::<u32>().is_ok(), "{THERION_VERSION}");
        }
    }
}
