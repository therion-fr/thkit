//! Doubles for the tests of the passes of `therion-update` and `check-pr`.

use std::cell::RefCell;

use thkit_forge::tracking::{CavityRef, Link, Tracking};
use thkit_forge::{ChangedFile, Comment, Error as ForgeError, Forge, Issue};
use thkit_testkit::TempTree;

use super::engine::Target;
use super::{Build, Built, Produced};

pub(crate) const CAVITY: &str = "0b7c2a6e-2f3d-4c1b-9a8e-5d4f3c2b1a09";
pub(crate) const A: &str = "zone/A/thconfig";
pub(crate) const B: &str = "zone/B/thconfig";
pub(crate) const FIRST: &str = "05089e17f58bd5de8fa204407989558f92404647";

#[derive(Default)]
pub(crate) struct Forges {
    pub(crate) issue: RefCell<Option<Issue>>,
    pub(crate) comments: RefCell<Vec<Comment>>,
    pub(crate) writes: RefCell<usize>,
}

impl Forges {
    pub(crate) fn with_rows(rows: &[(&str, Option<&str>, bool, &str)]) -> Self {
        let mut tracking = Tracking {
            last_commit: Some(FIRST.to_owned()),
            ..Tracking::default()
        };
        for (thconfig, cavity, do_not_publish, last_run) in rows {
            tracking.links.push(Link {
                thconfig: (*thconfig).to_owned(),
                cavity: cavity.map(|uuid| CavityRef {
                    text: uuid.to_owned(),
                    uuid: uuid.to_owned(),
                }),
                do_not_publish: *do_not_publish,
                last_run: (*last_run).to_owned(),
            });
        }
        let forge = Self::default();
        *forge.issue.borrow_mut() = Some(Issue {
            number: 7,
            title: "t".to_owned(),
            body: tracking.render(),
            url: "https://forge/o/r/issues/7".to_owned(),
            updated_at: "t".to_owned(),
        });
        forge
    }

    pub(crate) fn tracking(&self) -> Tracking {
        Tracking::parse(&self.issue.borrow().clone().unwrap().body).unwrap()
    }

    pub(crate) fn report(&self) -> Option<String> {
        self.comments
            .borrow()
            .first()
            .map(|comment| comment.body.clone())
    }
}

impl Forge for Forges {
    fn issue(&self, _: u64) -> Result<Issue, ForgeError> {
        Err(ForgeError::Transport("unused".to_owned()))
    }
    fn find_open_issue(&self, marker: &str) -> Result<Option<Issue>, ForgeError> {
        Ok(self
            .issue
            .borrow()
            .clone()
            .filter(|issue| issue.body.contains(marker)))
    }
    fn create_issue(&self, _: &str, _: &str) -> Result<Issue, ForgeError> {
        Err(ForgeError::Transport("unused".to_owned()))
    }
    fn update_issue_body(&self, _: u64, body: &str) -> Result<Issue, ForgeError> {
        *self.writes.borrow_mut() += 1;
        let mut issue = self.issue.borrow().clone().unwrap();
        body.clone_into(&mut issue.body);
        *self.issue.borrow_mut() = Some(issue.clone());
        Ok(issue)
    }
    fn pr_comments(&self, _: u64) -> Result<Vec<Comment>, ForgeError> {
        Ok(self.comments.borrow().clone())
    }
    fn create_pr_comment(&self, _: u64, body: &str) -> Result<Comment, ForgeError> {
        *self.writes.borrow_mut() += 1;
        let comment = Comment {
            id: 1 + self.comments.borrow().len() as u64,
            body: body.to_owned(),
            author: "thkit".to_owned(),
        };
        self.comments.borrow_mut().push(comment.clone());
        Ok(comment)
    }
    fn update_pr_comment(&self, id: u64, body: &str) -> Result<Comment, ForgeError> {
        *self.writes.borrow_mut() += 1;
        let mut comments = self.comments.borrow_mut();
        let comment = comments.iter_mut().find(|c| c.id == id).unwrap();
        body.clone_into(&mut comment.body);
        Ok(comment.clone())
    }
    fn changed_files(&self, _: &str, _: &str) -> Result<Vec<ChangedFile>, ForgeError> {
        Err(ForgeError::Transport("unused".to_owned()))
    }
}

/// A compiler that gives the files of `outputs` for each project, or fails.
pub(crate) struct Fake {
    pub(crate) tree: TempTree,
    pub(crate) failing: Vec<&'static str>,
    pub(crate) compiled: Vec<String>,
    /// The `therion.log` that a compilation leaves, if any.
    pub(crate) log: Option<&'static str>,
    /// More outputs of each compilation.
    pub(crate) extra: Vec<&'static str>,
    /// The bytes of the model: by default, a header with a coordinate system.
    pub(crate) model: Vec<u8>,
}

impl Fake {
    pub(crate) fn new() -> Self {
        Self {
            tree: TempTree::new("publish", &[]),
            failing: Vec::new(),
            compiled: Vec::new(),
            log: None,
            extra: Vec::new(),
            model: Self::model_with(Some("epsg:2154")),
        }
    }

    /// A header of a 3D model, with a coordinate system or without.
    pub(crate) fn model_with(cs: Option<&str>) -> Vec<u8> {
        let title = cs.map_or_else(|| "cave".to_owned(), |cs| format!("cave\0{cs}"));
        format!("Survex 3D Image File\nv8\n{title}\n@0\n").into_bytes()
    }
}

impl Build for Fake {
    fn compile(&mut self, thconfig: &str) -> Result<Built, String> {
        self.compiled.push(thconfig.to_owned());
        if self.failing.contains(&thconfig) {
            return Err("Therion failed\nerror: no such file `x.th`\nmore".to_owned());
        }
        let folder = thconfig.rsplit_once('/').map_or("", |(folder, _)| folder);
        let mut outputs = Vec::new();
        let mut names = vec!["plan.pdf", "cave.lox", "plan.xvi", "thkit-model.3d"];
        if self.log.is_some() {
            names.push("therion.log");
        }
        names.extend(&self.extra);
        for name in names {
            let relative = format!("{folder}/{name}");
            let bytes: &[u8] = match name {
                "thkit-model.3d" => &self.model,
                "therion.log" => self.log.unwrap_or_default().as_bytes(),
                _ => b"content",
            };
            self.tree.write(&relative, bytes);
            outputs.push(Produced {
                path: self.tree.path(&relative),
                relative,
                size: bytes.len() as u64,
            });
        }
        Ok(Built {
            outputs,
            _guard: None,
        })
    }
}

pub(crate) fn targets() -> Vec<Target> {
    [A, B]
        .iter()
        .map(|thconfig| Target {
            thconfig: (*thconfig).to_owned(),
            watched: vec![
                (*thconfig).to_owned(),
                format!("{}/data.th", &thconfig[..6]),
            ],
            exports: true,
            counts: None,
        })
        .collect()
}
