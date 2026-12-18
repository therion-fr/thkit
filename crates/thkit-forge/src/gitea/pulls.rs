//! [`PullRequests`] on Gitea.

use serde::Deserialize;

use super::{Gitea, GiteaUser, login};
use crate::{
    Error, MergeMethod, MergeOptions, PullRequest, PullRequestFilter, PullRequestState,
    PullRequests, Review, ReviewComment, ReviewState,
};

#[derive(Deserialize)]
struct GiteaPull {
    number: u64,
    title: String,
    #[serde(default)]
    body: String,
    html_url: String,
    state: String,
    #[serde(default)]
    merged: bool,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    mergeable: bool,
    #[serde(default)]
    merge_commit_sha: Option<String>,
    head: GiteaPullBranch,
    base: GiteaPullBranch,
    #[serde(default)]
    user: Option<GiteaUser>,
    updated_at: String,
}

#[derive(Deserialize)]
struct GiteaPullBranch {
    #[serde(rename = "ref")]
    reference: String,
    #[serde(default)]
    sha: String,
}

impl From<GiteaPull> for PullRequest {
    fn from(pull: GiteaPull) -> Self {
        let state = if pull.merged {
            PullRequestState::Merged
        } else if pull.state == "open" {
            PullRequestState::Open
        } else {
            PullRequestState::Closed
        };
        Self {
            number: pull.number,
            title: pull.title,
            body: pull.body,
            url: pull.html_url,
            state,
            draft: pull.draft,
            head: pull.head.reference,
            head_commit: pull.head.sha,
            base: pull.base.reference,
            author: login(pull.user),
            mergeable: pull.mergeable,
            // The forge gives the commit of a trial merge on an open pull request: only a
            // merged pull request has a merge commit.
            merge_commit: pull
                .merge_commit_sha
                .filter(|commit| pull.merged && !commit.is_empty()),
            updated_at: pull.updated_at,
        }
    }
}

#[derive(Deserialize)]
struct GiteaReview {
    id: u64,
    #[serde(default)]
    user: Option<GiteaUser>,
    state: String,
    #[serde(default)]
    body: String,
    #[serde(default)]
    commit_id: String,
    #[serde(default)]
    stale: bool,
    #[serde(default)]
    dismissed: bool,
    #[serde(default)]
    comments_count: u64,
    #[serde(default)]
    submitted_at: Option<String>,
}

impl From<GiteaReview> for Review {
    fn from(review: GiteaReview) -> Self {
        let state = match review.state.as_str() {
            "APPROVED" => ReviewState::Approved,
            "REQUEST_CHANGES" => ReviewState::ChangesRequested,
            "COMMENT" => ReviewState::Commented,
            "PENDING" => ReviewState::Pending,
            "REQUEST_REVIEW" => ReviewState::ReviewRequested,
            _ => ReviewState::Unknown,
        };
        Self {
            id: review.id,
            author: login(review.user),
            state,
            body: review.body,
            commit: review.commit_id,
            stale: review.stale,
            dismissed: review.dismissed,
            comments: review.comments_count,
            submitted_at: review.submitted_at,
        }
    }
}

#[derive(Deserialize)]
struct GiteaReviewComment {
    id: u64,
    #[serde(default)]
    body: String,
    #[serde(default)]
    user: Option<GiteaUser>,
    path: String,
    #[serde(default)]
    position: u64,
    #[serde(default)]
    resolver: Option<GiteaUser>,
}

impl From<GiteaReviewComment> for ReviewComment {
    fn from(comment: GiteaReviewComment) -> Self {
        Self {
            id: comment.id,
            body: comment.body,
            author: login(comment.user),
            path: comment.path,
            line: comment.position,
            resolved: comment.resolver.is_some(),
        }
    }
}

impl PullRequests for Gitea {
    fn create_pull_request(
        &self,
        head: &str,
        base: &str,
        title: &str,
        body: &str,
    ) -> Result<PullRequest, Error> {
        let payload =
            serde_json::json!({ "head": head, "base": base, "title": title, "body": body });
        self.call::<GiteaPull>("POST", &self.repo_path("/pulls"), Some(&payload))
            .map(PullRequest::from)
    }

    fn pull_request(&self, number: u64) -> Result<PullRequest, Error> {
        self.call::<GiteaPull>("GET", &self.repo_path(&format!("/pulls/{number}")), None)
            .map(PullRequest::from)
    }

    fn pull_requests(&self, filter: PullRequestFilter) -> Result<Vec<PullRequest>, Error> {
        let state = match filter {
            PullRequestFilter::Open => "state=open&",
            PullRequestFilter::Closed => "state=closed&",
            PullRequestFilter::All => "state=all&",
        };
        let pulls: Vec<GiteaPull> =
            self.pages(&self.repo_path("/pulls"), state, |pull: &GiteaPull| {
                pull.number
            })?;
        Ok(pulls.into_iter().map(PullRequest::from).collect())
    }

    fn merge_pull_request(&self, number: u64, options: &MergeOptions) -> Result<(), Error> {
        let method = match options.method {
            MergeMethod::Merge => "merge",
            MergeMethod::Rebase => "rebase",
            MergeMethod::RebaseMerge => "rebase-merge",
            MergeMethod::Squash => "squash",
        };
        let mut payload = serde_json::json!({
            "Do": method,
            "delete_branch_after_merge": options.delete_branch,
        });
        if let Some(commit) = &options.head_commit {
            payload["head_commit_id"] = serde_json::Value::from(commit.as_str());
        }
        let path = self.repo_path(&format!("/pulls/{number}/merge"));
        match self.send("POST", &path, Some(&payload)) {
            Ok(_) => Ok(()),
            // The forge answers 405 without a text.
            Err(Error::Api {
                method,
                path,
                status: status @ 405,
                message,
            }) if message.trim().is_empty() => Err(Error::Api {
                method,
                path,
                status,
                message: "the forge refuses the merge now: a conflict, a missing approval or a \
                          status check that did not pass"
                    .to_owned(),
            }),
            Err(error) => Err(error),
        }
    }

    fn pr_reviews(&self, number: u64) -> Result<Vec<Review>, Error> {
        let reviews: Vec<GiteaReview> = self.pages(
            &self.repo_path(&format!("/pulls/{number}/reviews")),
            "",
            |review: &GiteaReview| review.id,
        )?;
        Ok(reviews.into_iter().map(Review::from).collect())
    }

    fn pr_review_comments(&self, number: u64, review: u64) -> Result<Vec<ReviewComment>, Error> {
        // The forge gives all the comments of a review in one answer.
        let path = self.repo_path(&format!("/pulls/{number}/reviews/{review}/comments"));
        let comments: Vec<GiteaReviewComment> = self.call("GET", &path, None)?;
        Ok(comments.into_iter().map(ReviewComment::from).collect())
    }
}

#[cfg(test)]
mod tests {
    use thkit_testkit::http::{MockServer, Reply};

    use super::super::tests::gitea;
    use crate::{
        Error, MergeMethod, MergeOptions, PullRequestFilter, PullRequestState, PullRequests,
        ReviewState,
    };

    fn pull_json(number: u64, state: &str, merged: bool) -> String {
        serde_json::json!({
            "number": number, "title": format!("pr {number}"), "body": "text",
            "html_url": format!("https://forge/o/r/pulls/{number}"),
            "state": state, "merged": merged, "draft": false, "mergeable": true,
            "merge_commit_sha": "c0ffee",
            "head": {"ref": "draft/a", "sha": "abc"}, "base": {"ref": "main", "sha": "def"},
            "user": {"login": "anne"}, "updated_at": "2026-12-18T10:00:00+01:00"
        })
        .to_string()
    }

    #[test]
    fn opens_a_pull_request() {
        let server = MockServer::start(vec![Reply::json(201, &pull_json(7, "open", false))]);
        let pull = gitea(&server)
            .create_pull_request("draft/a", "main", "t", "b")
            .unwrap();
        assert_eq!(pull.number, 7);
        assert_eq!(pull.state, PullRequestState::Open);
        assert_eq!(
            (
                pull.head.as_str(),
                pull.head_commit.as_str(),
                pull.base.as_str()
            ),
            ("draft/a", "abc", "main")
        );
        assert_eq!(pull.author.as_deref(), Some("anne"));
        // The commit of the trial merge is not a merge commit.
        assert_eq!(pull.merge_commit, None);
        let request = &server.finish()[0];
        assert_eq!(
            (request.method.as_str(), request.target.as_str()),
            ("POST", "/api/v1/repos/o/r/pulls")
        );
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&request.body).unwrap(),
            serde_json::json!({"head": "draft/a", "base": "main", "title": "t", "body": "b"})
        );
    }

    #[test]
    fn reads_the_state_of_a_pull_request() {
        let ghost = r#"{"number":9,"title":"t","html_url":"u","state":"closed",
            "head":{"ref":"refs/pull/9/head","sha":"abc"},"base":{"ref":"main"},
            "user":null,"merge_commit_sha":null,"updated_at":"t"}"#;
        let server = MockServer::start(vec![
            Reply::json(200, &pull_json(7, "closed", true)),
            Reply::json(200, ghost),
        ]);
        let gitea = gitea(&server);
        let merged = gitea.pull_request(7).unwrap();
        assert_eq!(merged.state, PullRequestState::Merged);
        assert_eq!(merged.merge_commit.as_deref(), Some("c0ffee"));
        let closed = gitea.pull_request(9).unwrap();
        assert_eq!(closed.state, PullRequestState::Closed);
        assert_eq!((closed.author, closed.merge_commit), (None, None));
        assert!(!closed.mergeable);
        assert_eq!(server.finish()[0].target, "/api/v1/repos/o/r/pulls/7");
    }

    #[test]
    fn lists_the_pull_requests_of_a_state() {
        let server = MockServer::start(vec![
            Reply::json(
                200,
                &format!(
                    "[{},{}]",
                    pull_json(8, "open", false),
                    pull_json(7, "open", false)
                ),
            ),
            // An instance that ignores `page` gives the same list again.
            Reply::json(200, &format!("[{}]", pull_json(8, "open", false))),
        ]);
        let pulls = gitea(&server)
            .pull_requests(PullRequestFilter::Open)
            .unwrap();
        let numbers: Vec<u64> = pulls.iter().map(|pull| pull.number).collect();
        assert_eq!(numbers, [8, 7]);
        let targets: Vec<_> = server
            .finish()
            .into_iter()
            .map(|request| request.target)
            .collect();
        assert_eq!(
            targets,
            [
                "/api/v1/repos/o/r/pulls?state=open&limit=50&page=1",
                "/api/v1/repos/o/r/pulls?state=open&limit=50&page=2"
            ]
        );
    }

    #[test]
    fn asks_for_the_closed_and_for_all_the_pull_requests() {
        let server = MockServer::start(vec![Reply::json(200, "[]"), Reply::json(200, "[]")]);
        let gitea = gitea(&server);
        assert_eq!(gitea.pull_requests(PullRequestFilter::Closed).unwrap(), []);
        assert_eq!(gitea.pull_requests(PullRequestFilter::All).unwrap(), []);
        let targets: Vec<_> = server
            .finish()
            .into_iter()
            .map(|request| request.target)
            .collect();
        assert_eq!(
            targets,
            [
                "/api/v1/repos/o/r/pulls?state=closed&limit=50&page=1",
                "/api/v1/repos/o/r/pulls?state=all&limit=50&page=1"
            ]
        );
    }

    #[test]
    fn merges_a_pull_request_at_a_known_head() {
        let server = MockServer::start(vec![Reply::text(200, ""), Reply::text(200, "")]);
        let gitea = gitea(&server);
        gitea
            .merge_pull_request(
                7,
                &MergeOptions {
                    method: MergeMethod::Squash,
                    head_commit: Some("abc".to_owned()),
                    delete_branch: true,
                },
            )
            .unwrap();
        gitea
            .merge_pull_request(
                8,
                &MergeOptions {
                    method: MergeMethod::RebaseMerge,
                    head_commit: None,
                    delete_branch: false,
                },
            )
            .unwrap();
        let requests = server.finish();
        assert_eq!(
            (requests[0].method.as_str(), requests[0].target.as_str()),
            ("POST", "/api/v1/repos/o/r/pulls/7/merge")
        );
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&requests[0].body).unwrap(),
            serde_json::json!({
                "Do": "squash", "head_commit_id": "abc", "delete_branch_after_merge": true
            })
        );
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&requests[1].body).unwrap(),
            serde_json::json!({"Do": "rebase-merge", "delete_branch_after_merge": false})
        );
    }

    #[test]
    fn says_why_the_forge_refuses_a_merge() {
        let server = MockServer::start(vec![
            Reply::text(405, ""),
            Reply::json(409, r#"{"message":"head out of date"}"#),
        ]);
        let gitea = gitea(&server);
        let options = MergeOptions {
            method: MergeMethod::Merge,
            head_commit: Some("abc".to_owned()),
            delete_branch: false,
        };
        let refused = gitea.merge_pull_request(7, &options).unwrap_err();
        assert!(matches!(refused, Error::Api { status: 405, .. }));
        assert!(
            refused.to_string().contains("missing approval"),
            "{refused}"
        );
        let moved = gitea.merge_pull_request(7, &options).unwrap_err();
        assert_eq!(
            moved.to_string(),
            "the forge answered 409 to POST /repos/o/r/pulls/7/merge: head out of date"
        );
    }

    #[test]
    fn lists_the_reviews_with_their_state() {
        let reviews = r#"[
            {"id":1,"user":{"login":"lea"},"state":"REQUEST_CHANGES","body":"no",
             "commit_id":"abc","stale":true,"dismissed":false,"comments_count":2,
             "submitted_at":"2026-12-18T10:00:00+01:00"},
            {"id":2,"user":{"login":"lea"},"state":"APPROVED","body":"","commit_id":"def"},
            {"id":3,"user":null,"state":"REQUEST_REVIEW"},
            {"id":4,"user":{"login":"bob"},"state":"COMMENT"},
            {"id":5,"user":{"login":"bob"},"state":"PENDING"},
            {"id":6,"user":{"login":"bob"},"state":"LATER"}]"#;
        let server = MockServer::start(vec![Reply::json(200, reviews), Reply::json(200, "[]")]);
        let reviews = gitea(&server).pr_reviews(7).unwrap();
        let states: Vec<ReviewState> = reviews.iter().map(|review| review.state).collect();
        assert_eq!(
            states,
            [
                ReviewState::ChangesRequested,
                ReviewState::Approved,
                ReviewState::ReviewRequested,
                ReviewState::Commented,
                ReviewState::Pending,
                ReviewState::Unknown,
            ]
        );
        assert_eq!(reviews[0].author.as_deref(), Some("lea"));
        assert_eq!(
            (
                reviews[0].commit.as_str(),
                reviews[0].stale,
                reviews[0].comments
            ),
            ("abc", true, 2)
        );
        assert_eq!(
            (reviews[2].author.clone(), reviews[2].submitted_at.clone()),
            (None, None)
        );
        assert_eq!(
            server.finish()[0].target,
            "/api/v1/repos/o/r/pulls/7/reviews?limit=50&page=1"
        );
    }

    #[test]
    fn lists_the_comments_of_a_review() {
        let comments = r#"[
            {"id":11,"body":"here","user":{"login":"lea"},"path":"a/b.th","position":12,
             "resolver":null},
            {"id":12,"body":"done","user":{"login":"lea"},"path":"a/b.th","position":0,
             "resolver":{"login":"anne"}}]"#;
        let server = MockServer::start(vec![Reply::json(200, comments)]);
        let comments = gitea(&server).pr_review_comments(7, 1).unwrap();
        let read: Vec<_> = comments
            .iter()
            .map(|comment| {
                (
                    comment.id,
                    comment.path.as_str(),
                    comment.line,
                    comment.resolved,
                )
            })
            .collect();
        assert_eq!(read, [(11, "a/b.th", 12, false), (12, "a/b.th", 0, true)]);
        assert_eq!(
            server.finish()[0].target,
            "/api/v1/repos/o/r/pulls/7/reviews/1/comments"
        );
    }
}
