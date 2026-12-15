//! `therion-update` and `check-pr`: compile the projects and publish or check their outputs
//! (`docs/specs/spec-publication.md`).

pub(crate) mod check;
pub(crate) mod comment;
pub(crate) mod engine;
pub(crate) mod outputs;
pub(crate) mod run;
#[cfg(test)]
pub(crate) mod testing;

use std::path::PathBuf;

use thkit_ngkarst::{Document, Error, Folder, UploadKind};

/// What the publication asks of ngkarst. [`thkit_ngkarst::Client`] does it; the tests use a
/// memory.
pub(crate) trait Store {
    fn find_folders(&self, reference: &str) -> Result<Vec<Folder>, Error>;
    fn folder_documents(&self, cavity: &str, folder: &str) -> Result<Vec<Document>, Error>;
    fn upload(
        &self,
        cavity: &str,
        folder: &str,
        name: &str,
        bytes: &[u8],
        kind: Option<UploadKind>,
    ) -> Result<Document, Error>;
    fn delete_document(&self, document: &str) -> Result<(), Error>;
}

impl Store for thkit_ngkarst::Client {
    fn find_folders(&self, reference: &str) -> Result<Vec<Folder>, Error> {
        Self::find_folders(self, reference)
    }
    fn folder_documents(&self, cavity: &str, folder: &str) -> Result<Vec<Document>, Error> {
        Self::folder_documents(self, cavity, folder)
    }
    fn upload(
        &self,
        cavity: &str,
        folder: &str,
        name: &str,
        bytes: &[u8],
        kind: Option<UploadKind>,
    ) -> Result<Document, Error> {
        Self::upload_document(self, cavity, folder, name, bytes, kind)
    }
    fn delete_document(&self, document: &str) -> Result<(), Error> {
        Self::delete_document(self, document)
    }
}

/// A file that a compilation wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Produced {
    /// Path relative to the root of the repository, with `/`.
    pub(crate) relative: String,
    /// Size in bytes.
    pub(crate) size: u64,
    /// Where the file is now.
    pub(crate) path: PathBuf,
}

/// The result of a compilation. The files stay while the value lives.
pub(crate) struct Built {
    pub(crate) outputs: Vec<Produced>,
    /// Keeps the copy of the repository alive (the real compilation removes it on drop).
    pub(crate) _guard: Option<Box<dyn std::any::Any>>,
}

/// Where the compilations come from.
pub(crate) trait Build {
    /// Compiles the project of `thconfig` (a path relative to the root of the repository). The
    /// error is the text of the failure, with the log of Therion.
    fn compile(&mut self, thconfig: &str) -> Result<Built, String>;
}
