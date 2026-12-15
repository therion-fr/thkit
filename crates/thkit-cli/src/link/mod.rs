//! `link-init` and `link-update`: the links between the `thconfig` of a repository and the
//! cavities of ngkarst (`docs/specs/spec-liens.md`).

pub(crate) mod clues;
pub(crate) mod engine;
pub(crate) mod names;
pub(crate) mod run;

use thkit_ngkarst::{Cavity, Client, Entrance, Error, Folder, Position};

/// One project of the repository, as the links see it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ProjectInfo {
    /// Path of the `thconfig` relative to the root of the repository, with `/`.
    pub(crate) thconfig: String,
    /// Names of the outputs of its active exports, without extension, once each.
    pub(crate) exports: Vec<String>,
}

/// What the links ask of ngkarst. [`Client`] does it; the tests use a memory.
pub(crate) trait Ngkarst {
    fn cavities(&self) -> Result<Vec<Cavity>, Error>;
    fn entrances(&self) -> Result<Vec<Entrance>, Error>;
    fn find_folders(&self, reference: &str) -> Result<Vec<Folder>, Error>;
    fn create_folder(&self, cavity: &str, title: &str, reference: &str) -> Result<Folder, Error>;
    fn move_folder(&self, folder: &str, cavity: &str) -> Result<Folder, Error>;
    fn set_folder_reference(&self, folder: &str, reference: &str) -> Result<Folder, Error>;
    fn delete_folder(&self, folder: &str) -> Result<(), Error>;
}

impl Ngkarst for Client {
    fn cavities(&self) -> Result<Vec<Cavity>, Error> {
        Client::cavities(self)
    }
    fn entrances(&self) -> Result<Vec<Entrance>, Error> {
        Client::entrances(self)
    }
    fn find_folders(&self, reference: &str) -> Result<Vec<Folder>, Error> {
        Client::find_folders(self, reference)
    }
    fn create_folder(&self, cavity: &str, title: &str, reference: &str) -> Result<Folder, Error> {
        Client::create_folder(self, cavity, title, reference)
    }
    fn move_folder(&self, folder: &str, cavity: &str) -> Result<Folder, Error> {
        Client::move_folder(self, folder, cavity)
    }
    fn set_folder_reference(&self, folder: &str, reference: &str) -> Result<Folder, Error> {
        Client::set_folder_reference(self, folder, reference)
    }
    fn delete_folder(&self, folder: &str) -> Result<(), Error> {
        Client::delete_folder(self, folder)
    }
}

/// Where the entrances of a project come from (rule L-08).
pub(crate) trait EntranceSource {
    /// The entrances of the project, in WGS 84, or the reason why Therion could not give them.
    fn entrances(&mut self, project: &ProjectInfo) -> Result<Vec<Position>, String>;
}

/// Longest external reference that ngkarst takes (rule L-20).
pub(crate) const MAX_REFERENCE: usize = 200;

/// The external reference of the folder of a `thconfig` (rule L-20).
pub(crate) fn reference(repository: &str, thconfig: &str) -> String {
    format!("{repository}#{thconfig}")
}

/// The title of the folder of a `thconfig` (rule L-19): its folder and its file name.
pub(crate) fn title(thconfig: &str) -> String {
    let parts: Vec<&str> = thconfig.split('/').collect();
    let shown = if parts.len() >= 2 {
        parts[parts.len() - 2..].join("/")
    } else {
        thconfig.to_owned()
    };
    shown.chars().take(255).collect()
}
