//! Branches of the repository: the [`Branches`] trait and its types (rules S-37 to S-39).

use crate::Error;

/// A branch of the repository.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Branch {
    /// Name of the branch, without `refs/heads/`.
    pub name: String,
    /// Identifier of the commit at the head of the branch.
    pub commit: String,
    /// `true` if a protection rule applies to the branch.
    pub protected: bool,
}

/// The protection of a branch, as the account of the token sees it (rule S-39).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BranchProtection {
    /// Name of the rule that applies to the branch.
    pub rule: String,
    /// Number of approvals that a merge needs.
    pub required_approvals: u64,
    /// Status checks that a merge needs. Empty if the rule asks for none.
    pub status_checks: Vec<String>,
    /// `true` if the account of the token can push to the branch without a pull request.
    pub can_push: bool,
    /// `true` if the account of the token can merge a pull request into the branch.
    pub can_merge: bool,
}

/// What an editor of the repository asks of a forge about branches (rule S-37).
pub trait Branches {
    /// Creates the branch `name` at the head of `from`: a branch, a tag or a commit.
    ///
    /// # Errors
    ///
    /// [`Error`] if the forge fails: status 404 if `from` does not exist, 409 if `name` does.
    fn create_branch(&self, name: &str, from: &str) -> Result<Branch, Error>;

    /// The branches of the repository, in the order of the forge.
    ///
    /// # Errors
    ///
    /// [`Error`] if the forge fails.
    fn branches(&self) -> Result<Vec<Branch>, Error>;

    /// Deletes the branch `name`.
    ///
    /// # Errors
    ///
    /// [`Error`] if the forge fails: status 404 if the branch does not exist, 403 if the forge
    /// refuses (default branch, protected branch).
    fn delete_branch(&self, name: &str) -> Result<(), Error>;

    /// The name of the default branch of the repository.
    ///
    /// # Errors
    ///
    /// [`Error`] if the forge fails.
    fn default_branch(&self) -> Result<String, Error>;

    /// The protection of the default branch, `None` if no rule applies to it (rule S-39).
    ///
    /// # Errors
    ///
    /// [`Error`] if the forge fails.
    fn default_branch_protection(&self) -> Result<Option<BranchProtection>, Error>;
}
