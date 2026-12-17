//! The header of a Survex 3D model (`.3d`), as Therion writes it (`docs/specs/spec-publication.md`,
//! rule P-10c).
//!
//! The file starts with the line `Survex 3D Image File`, then a line of version (`v8`), then a
//! line of title. The title may carry a `\0` and the coordinate system of the model after it.
//! ngkarst makes the relief of a model only if the coordinate system is an EPSG or an ESRI code,
//! in any case (`packages/shared/src/relief.ts` of CDS74/ngkarst). Therion writes `epsg:32631`.

const SIGNATURE: &[u8] = b"Survex 3D Image File";

/// Why a file is not a model that this reader knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum HeaderError {
    /// The first line is not `Survex 3D Image File`.
    #[error("not a Survex 3D file: the signature is wrong")]
    Signature,
    /// The file ends before the line of title.
    #[error("the header of the 3D file is cut")]
    Truncated,
}

/// What the header of a model says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelHeader {
    /// The line of version, such as `v8`.
    pub version: String,
    /// The title of the model.
    pub title: String,
    /// The coordinate system, such as `EPSG:32632`. `None` if the title carries none.
    pub cs: Option<String>,
}

impl ModelHeader {
    /// `true` if the coordinate system is `EPSG:<n>` or `ESRI:<n>`, in any case: ngkarst can lay
    /// the model on a relief. Without it, the relief is not applicable.
    #[must_use]
    pub fn has_relief_cs(&self) -> bool {
        let Some(cs) = self.cs.as_deref() else {
            return false;
        };
        cs.split_once(':').is_some_and(|(system, code)| {
            (system.eq_ignore_ascii_case("epsg") || system.eq_ignore_ascii_case("esri"))
                && !code.is_empty()
                && code.bytes().all(|byte| byte.is_ascii_digit())
        })
    }
}

/// The line at the start of `bytes`, without its end of line, and what follows it.
fn line(bytes: &[u8]) -> Option<(&[u8], &[u8])> {
    let end = bytes.iter().position(|&byte| byte == b'\n')?;
    let (line, rest) = bytes.split_at(end);
    Some((line.strip_suffix(b"\r").unwrap_or(line), &rest[1..]))
}

/// Reads the header of a model. The file may be cut after the title: the rest is not read.
///
/// # Errors
///
/// [`HeaderError`] if the signature is wrong or the file ends before the line of title.
pub fn read_model_header(bytes: &[u8]) -> Result<ModelHeader, HeaderError> {
    let Some((first, rest)) = line(bytes) else {
        return Err(if SIGNATURE.starts_with(bytes) {
            HeaderError::Truncated
        } else {
            HeaderError::Signature
        });
    };
    if first != SIGNATURE {
        return Err(HeaderError::Signature);
    }
    let (version, rest) = line(rest).ok_or(HeaderError::Truncated)?;
    let (title, _) = line(rest).ok_or(HeaderError::Truncated)?;
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    let (title, cs) = match title.iter().position(|&byte| byte == 0) {
        Some(split) => (&title[..split], Some(text(&title[split + 1..]))),
        None => (title, None),
    };
    Ok(ModelHeader {
        version: text(version),
        title: text(title),
        cs: cs
            .map(|cs| cs.trim().to_owned())
            .filter(|cs| !cs.is_empty()),
    })
}

#[cfg(test)]
mod tests {
    use super::{HeaderError, read_model_header};

    fn model(title: &[u8]) -> Vec<u8> {
        let mut bytes = b"Survex 3D Image File\nv8\n".to_vec();
        bytes.extend_from_slice(title);
        bytes.extend_from_slice(b"\n@0\nrest of the file");
        bytes
    }

    #[test]
    fn reads_the_version_the_title_and_the_coordinate_system() {
        let header = read_model_header(&model(b"cave\0EPSG:32632")).unwrap();
        assert_eq!(header.version, "v8");
        assert_eq!(header.title, "cave");
        assert_eq!(header.cs.as_deref(), Some("EPSG:32632"));
        assert!(header.has_relief_cs());
    }

    #[test]
    fn a_title_without_a_coordinate_system_has_no_relief() {
        let header = read_model_header(&model(b"cave")).unwrap();
        assert_eq!(header.cs, None);
        assert!(!header.has_relief_cs());
        // A `\0` with nothing after it is no system either.
        assert_eq!(read_model_header(&model(b"cave\0")).unwrap().cs, None);
    }

    #[test]
    fn only_epsg_and_esri_codes_give_a_relief() {
        let relief = |cs: &str| {
            read_model_header(&model(format!("t\0{cs}").as_bytes()))
                .unwrap()
                .has_relief_cs()
        };
        assert!(relief("ESRI:102100"));
        assert!(relief("EPSG:2154"));
        assert!(!relief("EPSG:"));
        assert!(!relief("EPSG:abc"));
        assert!(!relief("+proj=utm +zone=32"));
        // Therion writes the system in lower case, and ngkarst accepts any case.
        assert!(relief("epsg:2154"));
        assert!(!relief("EPSG 2154"));
    }

    #[test]
    fn a_file_with_another_signature_is_refused() {
        assert_eq!(
            read_model_header(b"Something else\nv8\ntitle\n"),
            Err(HeaderError::Signature)
        );
        assert_eq!(read_model_header(b""), Err(HeaderError::Truncated));
    }

    #[test]
    fn a_file_cut_in_the_header_is_refused() {
        assert_eq!(
            read_model_header(b"Survex 3D Image File\nv8\ntitle"),
            Err(HeaderError::Truncated)
        );
        assert_eq!(
            read_model_header(b"Survex 3D Image File\n"),
            Err(HeaderError::Truncated)
        );
    }

    #[test]
    fn a_line_end_of_two_bytes_is_accepted() {
        let header =
            read_model_header(b"Survex 3D Image File\r\nv8\r\ncave\0EPSG:2154\r\n").unwrap();
        assert_eq!(header.cs.as_deref(), Some("EPSG:2154"));
    }
}
