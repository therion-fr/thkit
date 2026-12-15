//! The folders of ngkarst (rules L-15 to L-18 of `docs/specs/spec-liens.md`).
//!
//! A folder is a document of type `dossier`. thkit creates one per linked `thconfig`, on the
//! cavity of the link, locked, and finds it again by its external reference.

use serde::Deserialize;
use serde_json::json;

use crate::{Call, Client, Error};

/// A folder, as ngkarst gives it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Folder {
    /// Identifier.
    pub uuid: String,
    /// Title.
    pub title: String,
    /// External reference, if the folder has one.
    pub reference: Option<String>,
    /// Uuid of the cavity that holds the folder; `None` if another kind of record holds it.
    pub cavity: Option<String>,
    /// `true` if the folder is locked.
    pub locked: bool,
}

/// A document of the API (`Document`), the fields that thkit reads.
#[derive(Debug, Deserialize)]
struct DocumentBody {
    uuid: String,
    #[serde(rename = "titre")]
    title: String,
    #[serde(rename = "referenceExterne", default)]
    reference: Option<String>,
    #[serde(rename = "porteur")]
    holder: Holder,
    #[serde(rename = "verrouille", default)]
    locked: bool,
}

#[derive(Debug, Deserialize)]
struct Holder {
    #[serde(rename = "type")]
    kind: String,
    uuid: Option<String>,
}

impl From<DocumentBody> for Folder {
    fn from(body: DocumentBody) -> Self {
        // The answers say `cavite`; the move takes `cavites`, as the addresses do.
        let cavity = matches!(body.holder.kind.as_str(), "cavite" | "cavites")
            .then_some(body.holder.uuid)
            .flatten();
        Self {
            uuid: body.uuid,
            title: body.title,
            reference: body.reference,
            cavity,
            locked: body.locked,
        }
    }
}

#[derive(Debug, Deserialize)]
struct FolderList {
    #[serde(rename = "dossiers")]
    folders: Vec<DocumentBody>,
}

impl Client {
    /// Creates a locked folder on a cavity (rule L-15). One try: a transport error leaves it
    /// unknown whether the folder exists (rule L-18).
    ///
    /// # Errors
    ///
    /// [`Error`] if the call fails or the answer is not a document.
    pub fn create_folder(
        &self,
        cavity: &str,
        title: &str,
        reference: &str,
    ) -> Result<Folder, Error> {
        let path = format!("/api/v1/cavites/{cavity}/dossiers");
        let body = json!({
            "titre": title,
            "acces": "herite",
            "verrouille": true,
            "referenceExterne": reference,
        });
        self.write_document(&path, &Call::Post(&body))
    }

    /// The folders of the token account with exactly this external reference (rule L-16).
    ///
    /// # Errors
    ///
    /// [`Error`] if the call fails or the answer is not a list of documents.
    pub fn find_folders(&self, reference: &str) -> Result<Vec<Folder>, Error> {
        let path = "/api/v1/dossiers";
        let body = self.get(
            path,
            &[
                ("createur", "moi".to_owned()),
                ("reference", reference.to_owned()),
            ],
        )?;
        let list: FolderList = decode(path, &body)?;
        // The server filters by the reference; the client checks it again, because a folder
        // that is moved or deleted must be the folder of this project and no other.
        Ok(list
            .folders
            .into_iter()
            .map(Folder::from)
            .filter(|folder| folder.reference.as_deref() == Some(reference))
            .collect())
    }

    /// Moves a folder, with its content and its lock, to another cavity in one call (rule L-17).
    ///
    /// # Errors
    ///
    /// [`Error`] if the call fails or the answer is not a document.
    pub fn move_folder(&self, folder: &str, cavity: &str) -> Result<Folder, Error> {
        let body = json!({ "porteur": { "type": "cavites", "uuid": cavity } });
        self.write_document(&document_path(folder), &Call::Patch(&body))
    }

    /// Replaces the external reference of a folder (rule L-24).
    ///
    /// # Errors
    ///
    /// [`Error`] if the call fails or the answer is not a document.
    pub fn set_folder_reference(&self, folder: &str, reference: &str) -> Result<Folder, Error> {
        let body = json!({ "referenceExterne": reference });
        self.write_document(&document_path(folder), &Call::Patch(&body))
    }

    /// Puts a folder, with its content, in the bin of ngkarst (rule L-17).
    ///
    /// # Errors
    ///
    /// [`Error`] if the call fails.
    pub fn delete_folder(&self, folder: &str) -> Result<(), Error> {
        self.write(&document_path(folder), &Call::Delete).map(drop)
    }

    fn write_document(&self, path: &str, call: &Call<'_>) -> Result<Folder, Error> {
        let body = self.write(path, call)?;
        Ok(decode::<DocumentBody>(path, &body)?.into())
    }
}

fn document_path(uuid: &str) -> String {
    format!("/api/v1/documents/{uuid}")
}

pub(crate) fn decode<T: serde::de::DeserializeOwned>(path: &str, body: &str) -> Result<T, Error> {
    serde_json::from_str(body).map_err(|source| Error::Decode {
        path: path.to_owned(),
        source,
    })
}

#[cfg(test)]
mod tests {
    use crate::{Client, Error, Token};
    use thkit_testkit::http::{MockServer, Reply};

    const CAVITY: &str = "0b7c2a6e-2f3d-4c1b-9a8e-5d4f3c2b1a09";
    const OTHER: &str = "1c8d3b7f-3a4e-4d2c-8b9f-6e5a4d3c2b1a";
    const FOLDER: &str = "2d9e4c80-4b5f-4e3d-9ca0-7f6b5e4d3c2b";

    fn client(server: &MockServer) -> Client {
        Client::new(server.url(), Token::new("ngk_secret"))
            .with_retry_delays(vec![std::time::Duration::ZERO, std::time::Duration::ZERO])
    }

    fn document(cavity: &str) -> String {
        format!(
            r#"{{"uuid":"{FOLDER}","titre":"P9/thconfig","referenceExterne":"o/r#P9/thconfig",
            "verrouille":true,"porteur":{{"type":"cavite","uuid":"{cavity}"}},"extra":1}}"#
        )
    }

    #[test]
    fn creates_a_locked_folder_with_its_reference() {
        let server = MockServer::start(vec![Reply::json(201, &document(CAVITY))]);
        let folder = client(&server)
            .create_folder(CAVITY, "P9/thconfig", "o/r#P9/thconfig")
            .unwrap();
        assert_eq!(folder.uuid, FOLDER);
        assert_eq!(folder.cavity.as_deref(), Some(CAVITY));
        assert_eq!(folder.reference.as_deref(), Some("o/r#P9/thconfig"));
        assert!(folder.locked);
        let requests = server.finish();
        assert_eq!(requests[0].method, "POST");
        assert_eq!(
            requests[0].target,
            format!("/api/v1/cavites/{CAVITY}/dossiers")
        );
        assert_eq!(
            requests[0].header("authorization"),
            Some("Bearer ngk_secret")
        );
        let sent: serde_json::Value = serde_json::from_str(&requests[0].body).unwrap();
        assert_eq!(
            sent,
            serde_json::json!({
                "titre": "P9/thconfig",
                "acces": "herite",
                "verrouille": true,
                "referenceExterne": "o/r#P9/thconfig",
            })
        );
    }

    #[test]
    fn finds_the_folders_of_the_account_by_reference() {
        // The server answers with a folder of the reference and with one of another reference.
        let own = document(CAVITY).replace("o/r#P9/thconfig", "o/r#a b&c");
        let list = format!(r#"{{"dossiers":[{own},{}]}}"#, document(CAVITY));
        let server = MockServer::start(vec![Reply::json(200, &list)]);
        let folders = client(&server).find_folders("o/r#a b&c").unwrap();
        // The client keeps only the folders of the exact reference.
        assert_eq!(folders.len(), 1);
        assert_eq!(folders[0].reference.as_deref(), Some("o/r#a b&c"));
        let requests = server.finish();
        assert_eq!(requests[0].method, "GET");
        assert!(requests[0].target.starts_with("/api/v1/dossiers?"));
        assert!(requests[0].target.contains("createur=moi"));
        // The reference is encoded: `&` and `#` do not cut it.
        assert!(
            requests[0].target.contains("reference=o%2Fr%23a%20b%26c")
                || requests[0].target.contains("reference=o%2Fr%23a+b%26c"),
            "{}",
            requests[0].target
        );
    }

    #[test]
    fn moves_in_one_call_and_changes_the_reference() {
        let server = MockServer::start(vec![
            Reply::json(200, &document(OTHER)),
            Reply::json(200, &document(OTHER)),
        ]);
        let client = client(&server);
        let moved = client.move_folder(FOLDER, OTHER).unwrap();
        assert_eq!(moved.cavity.as_deref(), Some(OTHER));
        client.set_folder_reference(FOLDER, "o/r#new").unwrap();
        let requests = server.finish();
        assert_eq!(requests[0].method, "PATCH");
        assert_eq!(requests[0].target, format!("/api/v1/documents/{FOLDER}"));
        let sent: serde_json::Value = serde_json::from_str(&requests[0].body).unwrap();
        assert_eq!(
            sent,
            serde_json::json!({"porteur": {"type": "cavites", "uuid": OTHER}})
        );
        let sent: serde_json::Value = serde_json::from_str(&requests[1].body).unwrap();
        assert_eq!(sent, serde_json::json!({"referenceExterne": "o/r#new"}));
    }

    #[test]
    fn deletes_a_folder() {
        let server = MockServer::start(vec![Reply::text(204, "")]);
        client(&server).delete_folder(FOLDER).unwrap();
        let requests = server.finish();
        assert_eq!(requests[0].method, "DELETE");
        assert_eq!(requests[0].target, format!("/api/v1/documents/{FOLDER}"));
    }

    #[test]
    fn a_write_is_never_tried_again() {
        let server = MockServer::start(vec![
            Reply::json(503, r#"{"code":"indisponible","message":"later"}"#),
            Reply::json(201, &document(CAVITY)),
        ]);
        let error = client(&server).create_folder(CAVITY, "t", "r").unwrap_err();
        assert!(matches!(error, Error::Api { status: 503, .. }), "{error}");
        // The server records a request just after it answers: wait for that record, then leave
        // time for a second request that must not come. The second answer stays unused.
        for _ in 0..200 {
            if !server.requests().is_empty() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
        assert_eq!(server.requests().len(), 1);
    }

    #[test]
    fn a_lock_refusal_keeps_its_code_and_hides_the_token() {
        let server = MockServer::start(vec![Reply::json(
            403,
            r#"{"code":"verrouille","message":"folder locked"}"#,
        )]);
        let error = client(&server).delete_folder(FOLDER).unwrap_err();
        let text = error.to_string();
        assert!(
            text.contains("403") && text.contains("verrouille"),
            "{text}"
        );
        assert!(!text.contains("ngk_secret"));
    }

    #[test]
    fn reads_the_cavity_under_both_spellings_of_the_holder() {
        for kind in ["cavite", "cavites"] {
            let body = document(CAVITY).replace("\"cavite\"", &format!("\"{kind}\""));
            let server = MockServer::start(vec![Reply::json(200, &body)]);
            let folder = client(&server).move_folder(FOLDER, CAVITY).unwrap();
            assert_eq!(folder.cavity.as_deref(), Some(CAVITY), "{kind}");
        }
    }
}
