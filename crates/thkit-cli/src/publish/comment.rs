//! One comment that a command rewrites at each run: the report of `therion-update` on the
//! tracking issue, the report of `check-pr` on the pull request (rule P-25).

use thkit_forge::{Error, Forge};

/// Rewrites the comment of `number` whose first line is `marker`. Without such a comment it
/// writes a new one, if `create` is true.
///
/// # Errors
///
/// [`Error`] if the forge fails.
pub(crate) fn upsert(
    forge: &dyn Forge,
    number: u64,
    marker: &str,
    body: &str,
    create: bool,
) -> Result<(), Error> {
    let found = forge
        .pr_comments(number)?
        .into_iter()
        .find(|comment| comment.body.lines().next().map(str::trim) == Some(marker));
    // A comment that the account cannot rewrite is an error: a new comment at each pass would
    // fill the issue.
    if let Some(comment) = found {
        return forge.update_pr_comment(comment.id, body).map(drop);
    }
    if create {
        forge.create_pr_comment(number, body).map(drop)
    } else {
        Ok(())
    }
}
