//! Forge of a survey repository: a client behind the [`Forge`] trait, and the tracking issue
//! (rules S-25 to S-34 of `docs/specs/spec-outil-socle.md`).
//!
//! The commands of thkit ask for [`Forge`] only. An editor of survey repositories asks for more:
//! [`Branches`] and [`PullRequests`] (rules S-37 to S-44).
//!
//! Only Gitea implements the traits ([`Gitea`]). GitHub will come with its own issue, without a
//! change to the commands.

mod branch;
mod gitea;
mod pull;
pub mod tracking;

pub use branch::{Branch, BranchProtection, Branches};
pub use gitea::Gitea;
pub use pull::{
    MergeMethod, MergeOptions, PullRequest, PullRequestFilter, PullRequestState, PullRequests,
    Review, ReviewComment, ReviewState,
};
pub use tracking::Language;

/// An issue of the forge.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Issue {
    /// Number of the issue in its repository.
    pub number: u64,
    /// Title.
    pub title: String,
    /// Description, in Markdown.
    pub body: String,
    /// Address of the issue in the web interface.
    pub url: String,
    /// Time of the last change, as the forge writes it.
    pub updated_at: String,
}

/// A comment of a pull request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Comment {
    /// Identifier of the comment.
    pub id: u64,
    /// Text, in Markdown.
    pub body: String,
    /// Login of the author.
    pub author: String,
}

/// A file changed between two commits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangedFile {
    /// Path of the file, relative to the root of the repository.
    pub path: String,
    /// Status that the forge gives (`added`, `modified`, `deleted`, `renamed`…).
    pub status: String,
}

/// Error of a forge client.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// A variable of the environment is missing.
    #[error("no forge: set {0}")]
    MissingVariable(&'static str),
    /// The forge answered with an error.
    #[error("the forge answered {status} to {method} {path}: {message}")]
    Api {
        /// Method of the call.
        method: &'static str,
        /// Path of the call, without the address of the forge.
        path: String,
        /// HTTP status.
        status: u16,
        /// Message of the forge, or the start of the body.
        message: String,
    },
    /// The call did not reach the forge, or the answer did not come back.
    #[error("cannot reach the forge: {0}")]
    Transport(String),
    /// The answer is not the JSON that the client expects.
    #[error("unexpected answer of the forge for {path}: {source}")]
    Decode {
        /// Path of the call.
        path: String,
        /// Error of the decoder.
        source: serde_json::Error,
    },
}

/// What the commands of thkit ask of a forge (rule S-25).
pub trait Forge {
    /// The issue `number`.
    ///
    /// # Errors
    ///
    /// [`Error`] if the forge fails.
    fn issue(&self, number: u64) -> Result<Issue, Error>;

    /// The open issue with the lowest number whose description contains `marker`.
    ///
    /// # Errors
    ///
    /// [`Error`] if the forge fails.
    fn find_open_issue(&self, marker: &str) -> Result<Option<Issue>, Error>;

    /// Opens an issue.
    ///
    /// # Errors
    ///
    /// [`Error`] if the forge fails.
    fn create_issue(&self, title: &str, body: &str) -> Result<Issue, Error>;

    /// Replaces the description of an issue.
    ///
    /// # Errors
    ///
    /// [`Error`] if the forge fails.
    fn update_issue_body(&self, number: u64, body: &str) -> Result<Issue, Error>;

    /// The comments of the pull request `number`, oldest first.
    ///
    /// # Errors
    ///
    /// [`Error`] if the forge fails.
    fn pr_comments(&self, number: u64) -> Result<Vec<Comment>, Error>;

    /// Adds a comment to the pull request `number`.
    ///
    /// # Errors
    ///
    /// [`Error`] if the forge fails.
    fn create_pr_comment(&self, number: u64, body: &str) -> Result<Comment, Error>;

    /// Replaces the text of a comment.
    ///
    /// # Errors
    ///
    /// [`Error`] if the forge fails.
    fn update_pr_comment(&self, id: u64, body: &str) -> Result<Comment, Error>;

    /// The files changed between the commits `base` and `head` (rule S-26).
    ///
    /// # Errors
    ///
    /// [`Error`] if the forge fails.
    fn changed_files(&self, base: &str, head: &str) -> Result<Vec<ChangedFile>, Error>;
}
