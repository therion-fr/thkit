//! [`Branches`] on Gitea.

use serde::Deserialize;

use super::{Gitea, encode_ref};
use crate::{Branch, BranchProtection, Branches, Error};

#[derive(Deserialize)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "the fields are those of the answer of the forge"
)]
struct GiteaBranch {
    name: String,
    commit: GiteaBranchCommit,
    #[serde(default)]
    protected: bool,
    #[serde(default)]
    required_approvals: u64,
    #[serde(default)]
    enable_status_check: bool,
    // The forge writes `null` for an empty list.
    #[serde(default)]
    status_check_contexts: Option<Vec<String>>,
    #[serde(default)]
    user_can_push: bool,
    #[serde(default)]
    user_can_merge: bool,
    #[serde(default)]
    effective_branch_protection_name: String,
}

#[derive(Deserialize)]
struct GiteaBranchCommit {
    id: String,
}

impl From<GiteaBranch> for Branch {
    fn from(branch: GiteaBranch) -> Self {
        Self {
            name: branch.name,
            commit: branch.commit.id,
            protected: branch.protected,
        }
    }
}

#[derive(Deserialize)]
struct GiteaRepository {
    default_branch: String,
}

impl Branches for Gitea {
    fn create_branch(&self, name: &str, from: &str) -> Result<Branch, Error> {
        let payload = serde_json::json!({ "new_branch_name": name, "old_ref_name": from });
        self.call::<GiteaBranch>("POST", &self.repo_path("/branches"), Some(&payload))
            .map(Branch::from)
    }

    fn branches(&self) -> Result<Vec<Branch>, Error> {
        let branches: Vec<GiteaBranch> =
            self.pages(&self.repo_path("/branches"), "", |branch: &GiteaBranch| {
                branch.name.clone()
            })?;
        Ok(branches.into_iter().map(Branch::from).collect())
    }

    fn delete_branch(&self, name: &str) -> Result<(), Error> {
        let path = self.repo_path(&format!("/branches/{}", encode_ref(name)));
        self.send("DELETE", &path, None).map(|_| ())
    }

    fn default_branch(&self) -> Result<String, Error> {
        self.call::<GiteaRepository>("GET", &self.repo_path(""), None)
            .map(|repository| repository.default_branch)
    }

    fn default_branch_protection(&self) -> Result<Option<BranchProtection>, Error> {
        let name = self.default_branch()?;
        // The branch carries what its rule asks, and what the account of the token can do. The
        // rules themselves (`/branch_protections`) are not read: the branch is enough, and any
        // account that reads the repository can read it.
        let path = self.repo_path(&format!("/branches/{}", encode_ref(&name)));
        let branch: GiteaBranch = self.call("GET", &path, None)?;
        if !branch.protected {
            return Ok(None);
        }
        let status_checks = if branch.enable_status_check {
            branch.status_check_contexts.unwrap_or_default()
        } else {
            Vec::new()
        };
        Ok(Some(BranchProtection {
            rule: branch.effective_branch_protection_name,
            required_approvals: branch.required_approvals,
            status_checks,
            can_push: branch.user_can_push,
            can_merge: branch.user_can_merge,
        }))
    }
}

#[cfg(test)]
mod tests {
    use thkit_testkit::http::{MockServer, Reply};

    use super::super::tests::{TOKEN, gitea};
    use crate::{Branches, Error};

    fn branch_json(name: &str, protected: bool) -> String {
        serde_json::json!({
            "name": name, "commit": {"id": format!("sha-{name}")}, "protected": protected,
            "required_approvals": 1, "enable_status_check": true,
            "status_check_contexts": ["CI / test (pull_request)"],
            "user_can_push": false, "user_can_merge": true,
            "effective_branch_protection_name": if protected { "main" } else { "" }
        })
        .to_string()
    }

    #[test]
    fn creates_a_branch_from_a_reference() {
        let server = MockServer::start(vec![Reply::json(201, &branch_json("draft/a", false))]);
        let branch = gitea(&server).create_branch("draft/a", "main").unwrap();
        assert_eq!(
            (
                branch.name.as_str(),
                branch.commit.as_str(),
                branch.protected
            ),
            ("draft/a", "sha-draft/a", false)
        );
        let request = &server.finish()[0];
        assert_eq!(
            (request.method.as_str(), request.target.as_str()),
            ("POST", "/api/v1/repos/o/r/branches")
        );
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&request.body).unwrap(),
            serde_json::json!({"new_branch_name": "draft/a", "old_ref_name": "main"})
        );
    }

    #[test]
    fn lists_the_branches_of_every_page() {
        let server = MockServer::start(vec![
            Reply::json(200, &format!("[{}]", branch_json("main", true))),
            Reply::json(200, &format!("[{}]", branch_json("draft/a", false))),
            Reply::json(200, "[]"),
        ]);
        let branches = gitea(&server).branches().unwrap();
        let names: Vec<_> = branches
            .iter()
            .map(|branch| (branch.name.as_str(), branch.protected))
            .collect();
        assert_eq!(names, [("main", true), ("draft/a", false)]);
        let requests = server.finish();
        assert_eq!(requests.len(), 3);
        assert_eq!(
            requests[1].target,
            "/api/v1/repos/o/r/branches?limit=50&page=2"
        );
    }

    #[test]
    fn deletes_a_branch_with_the_token() {
        let server = MockServer::start(vec![Reply::text(204, "")]);
        gitea(&server).delete_branch("draft/é 1").unwrap();
        let request = &server.finish()[0];
        assert_eq!(
            (request.method.as_str(), request.target.as_str()),
            ("DELETE", "/api/v1/repos/o/r/branches/draft/%C3%A9%201")
        );
        assert_eq!(
            request.header("authorization"),
            Some(format!("token {TOKEN}").as_str())
        );
    }

    #[test]
    fn gives_the_refusal_of_a_deletion() {
        let server = MockServer::start(vec![Reply::json(
            403,
            r#"{"message":"can not delete default branch"}"#,
        )]);
        let error = gitea(&server).delete_branch("main").unwrap_err();
        assert_eq!(
            error.to_string(),
            "the forge answered 403 to DELETE /repos/o/r/branches/main: can not delete default \
             branch"
        );
        assert!(matches!(error, Error::Api { status: 403, .. }));
    }

    #[test]
    fn reads_the_protection_of_the_default_branch() {
        let server = MockServer::start(vec![
            Reply::json(200, r#"{"default_branch":"main","name":"r"}"#),
            Reply::json(200, &branch_json("main", true)),
        ]);
        let protection = gitea(&server).default_branch_protection().unwrap().unwrap();
        assert_eq!(protection.rule, "main");
        assert_eq!(protection.required_approvals, 1);
        assert_eq!(protection.status_checks, ["CI / test (pull_request)"]);
        assert!(!protection.can_push);
        assert!(protection.can_merge);
        let targets: Vec<_> = server
            .finish()
            .into_iter()
            .map(|request| request.target)
            .collect();
        assert_eq!(
            targets,
            ["/api/v1/repos/o/r", "/api/v1/repos/o/r/branches/main"]
        );
    }

    #[test]
    fn gives_no_protection_for_a_free_default_branch() {
        let free = r#"{"name":"trunk","commit":{"id":"a"},"protected":false,
            "status_check_contexts":null,"user_can_push":true,"user_can_merge":true}"#;
        let server = MockServer::start(vec![
            Reply::json(200, r#"{"default_branch":"trunk"}"#),
            Reply::json(200, free),
        ]);
        assert_eq!(gitea(&server).default_branch_protection().unwrap(), None);
        assert_eq!(server.finish().len(), 2);
    }

    #[test]
    fn leaves_out_the_status_checks_that_the_rule_does_not_ask() {
        let branch = r#"{"name":"main","commit":{"id":"a"},"protected":true,
            "enable_status_check":false,"status_check_contexts":["old"],
            "effective_branch_protection_name":"ma*"}"#;
        let server = MockServer::start(vec![
            Reply::json(200, r#"{"default_branch":"main"}"#),
            Reply::json(200, branch),
        ]);
        let protection = gitea(&server).default_branch_protection().unwrap().unwrap();
        assert_eq!(protection.rule, "ma*");
        assert_eq!(protection.status_checks, [] as [&str; 0]);
    }
}
