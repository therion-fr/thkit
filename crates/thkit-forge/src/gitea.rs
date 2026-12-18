//! [`Forge`] on Gitea, through its API `/api/v1`.

use std::collections::BTreeMap;
use std::time::Duration;

use serde::Deserialize;
use serde::de::DeserializeOwned;

use crate::{ChangedFile, Comment, Error, Forge, Issue};

mod branches;
mod pulls;

/// Delay of one call.
const TIMEOUT: Duration = Duration::from_secs(30);

/// Issues per page of a list: the largest page of a default Gitea.
const PAGE_SIZE: u32 = 50;

/// A Gitea token. `Debug` never shows it.
#[derive(Clone)]
struct Token(String);

impl std::fmt::Debug for Token {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Token(***)")
    }
}

/// Client of one repository on Gitea.
#[derive(Debug, Clone)]
pub struct Gitea {
    api: String,
    repository: String,
    token: Token,
    agent: ureq::Agent,
}

#[derive(Deserialize)]
struct GiteaIssue {
    number: u64,
    title: String,
    #[serde(default)]
    body: String,
    html_url: String,
    updated_at: String,
    #[serde(default)]
    pull_request: Option<serde_json::Value>,
    #[serde(default)]
    user: Option<GiteaUser>,
}

impl From<GiteaIssue> for Issue {
    fn from(issue: GiteaIssue) -> Self {
        Self {
            number: issue.number,
            title: issue.title,
            body: issue.body,
            url: issue.html_url,
            updated_at: issue.updated_at,
        }
    }
}

#[derive(Deserialize)]
struct GiteaUser {
    login: String,
}

/// The login of a user that the forge may leave out.
fn login(user: Option<GiteaUser>) -> Option<String> {
    user.map(|user| user.login)
}

#[derive(Deserialize)]
struct GiteaComment {
    id: u64,
    #[serde(default)]
    body: String,
    user: GiteaUser,
}

impl From<GiteaComment> for Comment {
    fn from(comment: GiteaComment) -> Self {
        Self {
            id: comment.id,
            body: comment.body,
            author: comment.user.login,
        }
    }
}

#[derive(Deserialize)]
struct GiteaCompare {
    #[serde(default)]
    commits: Vec<GiteaCommit>,
}

#[derive(Deserialize)]
struct GiteaCommit {
    #[serde(default)]
    files: Vec<GiteaFile>,
}

#[derive(Deserialize)]
struct GiteaFile {
    filename: String,
    status: String,
}

#[derive(Deserialize)]
struct GiteaError {
    message: String,
}

impl Gitea {
    /// A client of `repository` (`owner/name`) on the forge at `server`.
    #[must_use]
    pub fn new(server: &str, repository: &str, token: &str) -> Self {
        let agent = ureq::Agent::config_builder()
            .timeout_global(Some(TIMEOUT))
            .http_status_as_error(false)
            .build()
            .into();
        Self {
            api: format!("{}/api/v1", server.trim_end_matches('/')),
            repository: repository.to_owned(),
            token: Token(token.to_owned()),
            agent,
        }
    }

    /// A client from the variables of Gitea Actions (rule S-21): `GITHUB_SERVER_URL`,
    /// `GITHUB_REPOSITORY` and `GITEA_TOKEN`.
    ///
    /// # Errors
    ///
    /// [`Error::MissingVariable`] if one of them is missing.
    pub fn from_env() -> Result<Self, Error> {
        let variable = |name: &'static str| {
            std::env::var(name)
                .ok()
                .filter(|value| !value.is_empty())
                .ok_or(Error::MissingVariable(name))
        };
        let server = variable("GITHUB_SERVER_URL")?;
        let repository = variable("GITHUB_REPOSITORY")?;
        let token = variable("GITEA_TOKEN")?;
        Ok(Self::new(&server, &repository, &token))
    }

    /// The repository, `owner/name`.
    #[must_use]
    pub fn repository(&self) -> &str {
        &self.repository
    }

    fn call<T: DeserializeOwned>(
        &self,
        method: &'static str,
        path: &str,
        body: Option<&serde_json::Value>,
    ) -> Result<T, Error> {
        let text = self.send(method, path, body)?;
        serde_json::from_str(&text).map_err(|source| Error::Decode {
            path: path.to_owned(),
            source,
        })
    }

    /// Sends one call and gives the text of the answer. An answer without a body gives an empty
    /// text.
    fn send(
        &self,
        method: &'static str,
        path: &str,
        body: Option<&serde_json::Value>,
    ) -> Result<String, Error> {
        let url = format!("{}{path}", self.api);
        let authorization = format!("token {}", self.token.0);
        let result = match (method, body) {
            ("DELETE", _) => self
                .agent
                .delete(&url)
                .header("Authorization", &authorization)
                .header("Accept", "application/json")
                .call(),
            (_, None) => self
                .agent
                .get(&url)
                .header("Authorization", &authorization)
                .header("Accept", "application/json")
                .call(),
            (_, Some(body)) => {
                let request = match method {
                    "POST" => self.agent.post(&url),
                    _ => self.agent.patch(&url),
                };
                request
                    .header("Authorization", &authorization)
                    .header("Accept", "application/json")
                    .send_json(body)
            }
        };
        let mut response = result.map_err(|error| Error::Transport(error.to_string()))?;
        let status = response.status().as_u16();
        let text = response
            .body_mut()
            .read_to_string()
            .map_err(|error| Error::Transport(error.to_string()))?;
        if !(200..300).contains(&status) {
            let message = serde_json::from_str::<GiteaError>(&text)
                .map_or_else(|_| text.chars().take(200).collect(), |error| error.message);
            return Err(Error::Api {
                method,
                path: path.to_owned(),
                status,
                message,
            });
        }
        Ok(text)
    }

    /// Closes an issue. Not part of [`Forge`]: the commands never close an issue; the trial of
    /// the tracking issue (`cargo xtask tracking-trial`) cleans up with it.
    ///
    /// # Errors
    ///
    /// [`Error`] if the forge fails.
    pub fn close_issue(&self, number: u64) -> Result<Issue, Error> {
        let payload = serde_json::json!({ "state": "closed" });
        self.call::<GiteaIssue>(
            "PATCH",
            &self.repo_path(&format!("/issues/{number}")),
            Some(&payload),
        )
        .map(Issue::from)
    }

    /// The login of the account that owns the token.
    ///
    /// A token with the scope `write:issue` alone cannot read it: the error says which scope to
    /// add.
    fn current_login(&self) -> Result<String, Error> {
        match self.call::<GiteaUser>("GET", "/user", None) {
            Ok(user) => Ok(user.login),
            Err(Error::Api {
                method,
                path,
                status: status @ 403,
                message,
            }) => Err(Error::Api {
                method,
                path,
                status,
                message: format!(
                    "{message} (the token needs the scope read:user: the tracking issue counts \
                     only if the account of the token wrote it)"
                ),
            }),
            Err(error) => Err(error),
        }
    }

    /// All the items of a list, page after page. `query` is empty, or ends with `&`. `key`
    /// gives what identifies an item.
    ///
    /// A page without a new item ends the list: an empty page, or the same page again from an
    /// instance that ignores `page`. A short page does not end it: the instance may cap `limit`
    /// below `PAGE_SIZE` (`MAX_RESPONSE_ITEMS`).
    fn pages<T: DeserializeOwned, K: PartialEq>(
        &self,
        path: &str,
        query: &str,
        key: impl Fn(&T) -> K,
    ) -> Result<Vec<T>, Error> {
        let mut all: Vec<T> = Vec::new();
        for page in 1_u32.. {
            let items: Vec<T> = self.call(
                "GET",
                &format!("{path}?{query}limit={PAGE_SIZE}&page={page}"),
                None,
            )?;
            let before = all.len();
            for item in items {
                if !all.iter().any(|known| key(known) == key(&item)) {
                    all.push(item);
                }
            }
            if all.len() == before {
                break;
            }
        }
        Ok(all)
    }

    fn repo_path(&self, rest: &str) -> String {
        format!("/repos/{}{rest}", self.repository)
    }
}

impl Forge for Gitea {
    fn issue(&self, number: u64) -> Result<Issue, Error> {
        self.call::<GiteaIssue>("GET", &self.repo_path(&format!("/issues/{number}")), None)
            .map(Issue::from)
    }

    fn find_open_issue(&self, marker: &str) -> Result<Option<Issue>, Error> {
        // Anyone who can open an issue can copy the marker and a valid table into it, and
        // `link-update` would act on it with the rights of the ngkarst token. Only an issue
        // that the account of the token wrote counts.
        let login = self.current_login()?;
        let mut found: Option<GiteaIssue> = None;
        for page in 1_u32.. {
            let path = self.repo_path(&format!(
                "/issues?state=open&type=issues&limit={PAGE_SIZE}&page={page}"
            ));
            let issues: Vec<GiteaIssue> = self.call("GET", &path, None)?;
            // Only an empty page ends the list: the instance may cap `limit` below PAGE_SIZE
            // (`MAX_RESPONSE_ITEMS`), so a short page is not the last one.
            let last = issues.is_empty();
            for issue in issues {
                let mine = issue
                    .user
                    .as_ref()
                    .is_some_and(|user| user.login.eq_ignore_ascii_case(&login));
                if issue.pull_request.is_none()
                    && mine
                    && issue.body.contains(marker)
                    && found.as_ref().is_none_or(|best| issue.number < best.number)
                {
                    found = Some(issue);
                }
            }
            if last {
                break;
            }
        }
        Ok(found.map(Issue::from))
    }

    fn create_issue(&self, title: &str, body: &str) -> Result<Issue, Error> {
        let payload = serde_json::json!({ "title": title, "body": body });
        self.call::<GiteaIssue>("POST", &self.repo_path("/issues"), Some(&payload))
            .map(Issue::from)
    }

    fn update_issue_body(&self, number: u64, body: &str) -> Result<Issue, Error> {
        let payload = serde_json::json!({ "body": body });
        self.call::<GiteaIssue>(
            "PATCH",
            &self.repo_path(&format!("/issues/{number}")),
            Some(&payload),
        )
        .map(Issue::from)
    }

    fn pr_comments(&self, number: u64) -> Result<Vec<Comment>, Error> {
        let comments: Vec<GiteaComment> = self.pages(
            &self.repo_path(&format!("/issues/{number}/comments")),
            "",
            |comment: &GiteaComment| comment.id,
        )?;
        Ok(comments.into_iter().map(Comment::from).collect())
    }

    fn create_pr_comment(&self, number: u64, body: &str) -> Result<Comment, Error> {
        let payload = serde_json::json!({ "body": body });
        self.call::<GiteaComment>(
            "POST",
            &self.repo_path(&format!("/issues/{number}/comments")),
            Some(&payload),
        )
        .map(Comment::from)
    }

    fn update_pr_comment(&self, id: u64, body: &str) -> Result<Comment, Error> {
        let payload = serde_json::json!({ "body": body });
        self.call::<GiteaComment>(
            "PATCH",
            &self.repo_path(&format!("/issues/comments/{id}")),
            Some(&payload),
        )
        .map(Comment::from)
    }

    fn changed_files(&self, base: &str, head: &str) -> Result<Vec<ChangedFile>, Error> {
        let compare: GiteaCompare = self.call(
            "GET",
            &self.repo_path(&format!(
                "/compare/{}...{}",
                encode_ref(base),
                encode_ref(head)
            )),
            None,
        )?;
        // The last status of each file wins: the commits come oldest first.
        let mut files = BTreeMap::new();
        for file in compare.commits.into_iter().flat_map(|commit| commit.files) {
            files.insert(file.filename, file.status);
        }
        Ok(files
            .into_iter()
            .map(|(path, status)| ChangedFile { path, status })
            .collect())
    }
}

/// Percent-encodes a Git reference for a path of the API: every byte but letters, digits and
/// `-._~/`.
fn encode_ref(reference: &str) -> String {
    use std::fmt::Write as _;
    let mut encoded = String::with_capacity(reference.len());
    for byte in reference.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~/".contains(&byte) {
            encoded.push(char::from(byte));
        } else {
            let _ = write!(encoded, "%{byte:02X}");
        }
    }
    encoded
}

#[cfg(test)]
mod tests {
    use super::Gitea;
    use crate::{Error, Forge};
    use thkit_testkit::http::{MockServer, Reply};

    pub(super) const TOKEN: &str = "0123456789abcdef0123456789abcdef01234567";

    fn issue_json(number: u64, body: &str) -> String {
        serde_json::json!({
            "number": number, "title": format!("issue {number}"), "body": body,
            "html_url": format!("https://forge/o/r/issues/{number}"),
            "updated_at": "2026-12-14T10:00:00+01:00", "state": "open",
            "user": {"login": "Bot"}
        })
        .to_string()
    }

    pub(super) fn gitea(server: &MockServer) -> Gitea {
        Gitea::new(&format!("{}/", server.url()), "o/r", TOKEN)
    }

    #[test]
    fn reads_an_issue_with_the_token() {
        let server = MockServer::start(vec![Reply::json(200, &issue_json(3, "text"))]);
        let issue = gitea(&server).issue(3).unwrap();
        assert_eq!((issue.number, issue.body.as_str()), (3, "text"));
        let request = &server.finish()[0];
        assert_eq!(request.target, "/api/v1/repos/o/r/issues/3");
        assert_eq!(
            request.header("authorization"),
            Some(format!("token {TOKEN}").as_str())
        );
    }

    #[test]
    fn finds_the_open_issue_with_the_marker_on_every_page() {
        // The instance caps the pages at 30 items: a short page is not the last one.
        let first: Vec<String> = (1..=30)
            .map(|number| issue_json(100 - number, "other"))
            .collect();
        let pull = serde_json::json!({
            "number": 1, "title": "pr", "body": "<!-- m -->", "html_url": "u",
            "updated_at": "t", "pull_request": {"merged": false}
        });
        let server = MockServer::start(vec![
            Reply::json(200, r#"{"login": "bot"}"#),
            Reply::json(200, &format!("[{}]", first.join(","))),
            Reply::json(
                200,
                &format!(
                    "[{pull},{},{}]",
                    issue_json(9, "a <!-- m --> b"),
                    issue_json(4, "<!-- m -->")
                ),
            ),
            Reply::json(200, "[]"),
        ]);
        let issue = gitea(&server)
            .find_open_issue("<!-- m -->")
            .unwrap()
            .unwrap();
        assert_eq!(issue.number, 4);
        let requests = server.finish();
        assert_eq!(requests.len(), 4);
        assert_eq!(requests[0].target, "/api/v1/user");
        assert_eq!(
            requests[2].target,
            "/api/v1/repos/o/r/issues?state=open&type=issues&limit=50&page=2"
        );
    }

    #[test]
    fn ignores_an_issue_that_another_account_wrote() {
        let forged = serde_json::json!({
            "number": 2, "title": "forged", "body": "<!-- m -->", "html_url": "u",
            "updated_at": "t", "user": {"login": "intruder"}
        });
        let server = MockServer::start(vec![
            Reply::json(200, r#"{"login": "bot"}"#),
            Reply::json(200, &format!("[{forged},{}]", issue_json(7, "<!-- m -->"))),
            Reply::json(200, "[]"),
        ]);
        let issue = gitea(&server)
            .find_open_issue("<!-- m -->")
            .unwrap()
            .unwrap();
        assert_eq!(issue.number, 7);
        assert_eq!(server.finish().len(), 3);
    }

    #[test]
    fn says_which_scope_a_token_lacks() {
        let server = MockServer::start(vec![Reply::json(
            403,
            r#"{"message":"token does not have at least one of required scope(s)"}"#,
        )]);
        let error = gitea(&server).find_open_issue("<!-- m -->").unwrap_err();
        assert!(error.to_string().contains("read:user"), "{error}");
        assert_eq!(server.finish().len(), 1);
    }

    #[test]
    fn closes_an_issue() {
        let server = MockServer::start(vec![Reply::json(201, &issue_json(5, "b"))]);
        assert_eq!(gitea(&server).close_issue(5).unwrap().number, 5);
        let requests = server.finish();
        assert_eq!(
            (requests[0].method.as_str(), requests[0].target.as_str()),
            ("PATCH", "/api/v1/repos/o/r/issues/5")
        );
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&requests[0].body).unwrap(),
            serde_json::json!({"state": "closed"})
        );
    }

    #[test]
    fn creates_and_updates_an_issue() {
        let server = MockServer::start(vec![
            Reply::json(201, &issue_json(5, "b")),
            Reply::json(201, &issue_json(5, "c")),
        ]);
        let gitea = gitea(&server);
        assert_eq!(gitea.create_issue("t", "b").unwrap().number, 5);
        assert_eq!(gitea.update_issue_body(5, "c").unwrap().body, "c");
        let requests = server.finish();
        assert_eq!(
            (requests[0].method.as_str(), requests[0].target.as_str()),
            ("POST", "/api/v1/repos/o/r/issues")
        );
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&requests[0].body).unwrap(),
            serde_json::json!({"title": "t", "body": "b"})
        );
        assert_eq!(
            (requests[1].method.as_str(), requests[1].target.as_str()),
            ("PATCH", "/api/v1/repos/o/r/issues/5")
        );
    }

    #[test]
    fn lists_creates_and_updates_pr_comments() {
        let comment = r#"{"id":7,"body":"hi","user":{"login":"bot"}}"#;
        let server = MockServer::start(vec![
            Reply::json(200, &format!("[{comment}]")),
            Reply::json(200, &format!("[{comment}]")),
            Reply::json(201, comment),
            Reply::json(200, comment),
        ]);
        let gitea = gitea(&server);
        assert_eq!(gitea.pr_comments(2).unwrap()[0].author, "bot");
        assert_eq!(gitea.create_pr_comment(2, "hi").unwrap().id, 7);
        assert_eq!(gitea.update_pr_comment(7, "hi").unwrap().body, "hi");
        let targets: Vec<_> = server
            .finish()
            .into_iter()
            .map(|request| request.target)
            .collect();
        assert_eq!(
            targets,
            [
                "/api/v1/repos/o/r/issues/2/comments?limit=50&page=1",
                "/api/v1/repos/o/r/issues/2/comments?limit=50&page=2",
                "/api/v1/repos/o/r/issues/2/comments",
                "/api/v1/repos/o/r/issues/comments/7"
            ]
        );
    }

    #[test]
    fn lists_changed_files_with_their_last_status() {
        let server = MockServer::start(vec![Reply::json(
            200,
            r#"{"total_commits":2,"commits":[
                {"sha":"a","files":[{"filename":"b.th","status":"added"},{"filename":"a.th","status":"modified"}]},
                {"sha":"b","files":[{"filename":"b.th","status":"deleted"}]}]}"#,
        )]);
        let files = gitea(&server).changed_files("x", "fix/a#1").unwrap();
        let files: Vec<_> = files
            .iter()
            .map(|file| (file.path.as_str(), file.status.as_str()))
            .collect();
        assert_eq!(files, [("a.th", "modified"), ("b.th", "deleted")]);
        assert_eq!(
            server.finish()[0].target,
            "/api/v1/repos/o/r/compare/x...fix/a%231"
        );
    }

    #[test]
    fn gives_the_error_of_the_forge_without_the_token() {
        let server = MockServer::start(vec![Reply::json(
            404,
            r#"{"message":"The target couldn't be found.","url":"https://forge/api/swagger"}"#,
        )]);
        let error = gitea(&server).issue(99).unwrap_err();
        assert!(matches!(error, Error::Api { status: 404, .. }));
        assert_eq!(
            error.to_string(),
            "the forge answered 404 to GET /repos/o/r/issues/99: The target couldn't be found."
        );
        assert!(!format!("{error:?} {:?}", gitea(&server)).contains(TOKEN));
    }

    #[test]
    fn merges_the_pages_of_the_comments() {
        let first = r#"{"id":1,"body":"a","user":{"login":"bot"}}"#;
        let second = r#"{"id":2,"body":"b","user":{"login":"bot"}}"#;
        let server = MockServer::start(vec![
            Reply::json(200, &format!("[{first}]")),
            Reply::json(200, &format!("[{first},{second}]")),
            Reply::json(200, &format!("[{second}]")),
        ]);
        let comments = gitea(&server).pr_comments(2).unwrap();
        let ids: Vec<u64> = comments.iter().map(|comment| comment.id).collect();
        assert_eq!(ids, [1, 2]);
    }
}
