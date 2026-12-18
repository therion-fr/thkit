//! Pull requests of the repository: the [`PullRequests`] trait and its types (rules S-40 to
//! S-44).

use crate::Error;

/// State of a pull request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PullRequestState {
    /// Open: it waits for a merge or a refusal.
    Open,
    /// Merged into its base branch.
    Merged,
    /// Closed without a merge.
    Closed,
}

/// A pull request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PullRequest {
    /// Number of the pull request in its repository.
    pub number: u64,
    /// Title.
    pub title: String,
    /// Description, in Markdown.
    pub body: String,
    /// Address of the pull request in the web interface.
    pub url: String,
    /// State.
    pub state: PullRequestState,
    /// `true` if the pull request is a draft.
    pub draft: bool,
    /// Head: the branch to merge. The forge can give another reference (`refs/pull/3/head`)
    /// after the deletion of the branch.
    pub head: String,
    /// Identifier of the commit at the head of the pull request.
    pub head_commit: String,
    /// Base: the branch that receives the merge.
    pub base: String,
    /// Login of the author. `None` if the account does not exist any more.
    pub author: Option<String>,
    /// `true` if the head merges into the base without a conflict. It says nothing about the
    /// approvals and the status checks.
    pub mergeable: bool,
    /// Identifier of the commit that the merge wrote on the base. `None` before the merge.
    pub merge_commit: Option<String>,
    /// Time of the last change, as the forge writes it.
    pub updated_at: String,
}

/// Which pull requests a list gives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PullRequestFilter {
    /// The open pull requests.
    Open,
    /// The merged and the closed pull requests.
    Closed,
    /// All the pull requests.
    All,
}

/// How the forge merges a pull request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MergeMethod {
    /// A merge commit.
    Merge,
    /// The commits of the head, replayed on the base.
    Rebase,
    /// The commits of the head, replayed on the base, then a merge commit.
    RebaseMerge,
    /// One commit with all the changes.
    Squash,
}

/// Parameters of a merge (rule S-42).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MergeOptions {
    /// Method of the merge. The repository must allow it.
    pub method: MergeMethod,
    /// Commit that the head must have. The forge refuses the merge if the head changed. `None`
    /// merges the head as it is.
    pub head_commit: Option<String>,
    /// `true` to delete the head branch after the merge.
    pub delete_branch: bool,
}

/// State of a review.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReviewState {
    /// The reviewer approved the pull request.
    Approved,
    /// The reviewer asked for changes.
    ChangesRequested,
    /// The reviewer commented, without a verdict.
    Commented,
    /// The reviewer did not submit the review yet.
    Pending,
    /// Someone asked this reviewer for a review. The review does not exist yet.
    ReviewRequested,
    /// A state that this client does not know.
    Unknown,
}

/// A review of a pull request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Review {
    /// Identifier of the review.
    pub id: u64,
    /// Login of the reviewer. `None` if the review is asked of a team.
    pub author: Option<String>,
    /// State.
    pub state: ReviewState,
    /// Text of the review, in Markdown.
    pub body: String,
    /// Identifier of the commit that the reviewer read.
    pub commit: String,
    /// `true` if the head changed after the review.
    pub stale: bool,
    /// `true` if someone dismissed the review.
    pub dismissed: bool,
    /// Number of comments on the code that the review carries.
    pub comments: u64,
    /// Time of the review, as the forge writes it. `None` if the review is not submitted.
    pub submitted_at: Option<String>,
}

/// A comment of a review on a line of the code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewComment {
    /// Identifier of the comment.
    pub id: u64,
    /// Text, in Markdown.
    pub body: String,
    /// Login of the author. `None` if the account does not exist any more.
    pub author: Option<String>,
    /// Path of the file, relative to the root of the repository.
    pub path: String,
    /// Line of the file after the change. 0 if the comment is on a deleted line.
    pub line: u64,
    /// `true` if someone resolved the thread of the comment.
    pub resolved: bool,
}

/// What an editor of the repository asks of a forge about pull requests (rule S-40).
pub trait PullRequests {
    /// Opens a pull request that merges the branch `head` into the branch `base`.
    ///
    /// # Errors
    ///
    /// [`Error`] if the forge fails: status 409 if an open pull request has the same head and
    /// base already.
    fn create_pull_request(
        &self,
        head: &str,
        base: &str,
        title: &str,
        body: &str,
    ) -> Result<PullRequest, Error>;

    /// The pull request `number`.
    ///
    /// # Errors
    ///
    /// [`Error`] if the forge fails.
    fn pull_request(&self, number: u64) -> Result<PullRequest, Error>;

    /// The pull requests of the repository that `filter` keeps, in the order of the forge.
    ///
    /// # Errors
    ///
    /// [`Error`] if the forge fails.
    fn pull_requests(&self, filter: PullRequestFilter) -> Result<Vec<PullRequest>, Error>;

    /// Merges the pull request `number` (rule S-42).
    ///
    /// # Errors
    ///
    /// [`Error`] if the forge fails: status 405 if the forge refuses the merge now (conflict,
    /// missing approval, status check), 409 if the head is not `options.head_commit`.
    fn merge_pull_request(&self, number: u64, options: &MergeOptions) -> Result<(), Error>;

    /// The reviews of the pull request `number`, oldest first.
    ///
    /// # Errors
    ///
    /// [`Error`] if the forge fails.
    fn pr_reviews(&self, number: u64) -> Result<Vec<Review>, Error>;

    /// The comments on the code of the review `review` of the pull request `number`.
    ///
    /// # Errors
    ///
    /// [`Error`] if the forge fails.
    fn pr_review_comments(&self, number: u64, review: u64) -> Result<Vec<ReviewComment>, Error>;
}
