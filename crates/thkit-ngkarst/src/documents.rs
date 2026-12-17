//! The documents of a folder (rules P-11 to P-15 of `docs/specs/spec-publication.md`): deposit
//! a file, list what a folder holds, delete a document.

use serde::Deserialize;

use crate::{Call, Client, Error};

/// A document of ngkarst, the fields that thkit reads.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Document {
    /// Identifier.
    pub uuid: String,
    /// Title.
    #[serde(rename = "titre", default)]
    pub title: String,
}

/// The type that a deposit asks for (rule P-10).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UploadKind {
    /// `topographie`: PDF, SVG, PNG.
    Survey,
    /// `topographie_kml`: KML, KMZ.
    SurveyKml,
    /// `topo_logiciel`: LOX, 3D, and the files of Therion (`.th`, `.th2`, `.thconfig`, `.tro`,
    /// `.trox`, `.xtb`).
    SurveySoftware,
    /// `autre`: any other output, and the log of the compilation.
    Other,
}

impl UploadKind {
    /// The word of the API, for example `topo_logiciel`.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::Survey => "topographie",
            Self::SurveyKml => "topographie_kml",
            Self::SurveySoftware => "topo_logiciel",
            Self::Other => "autre",
        }
    }
}

#[derive(Debug, Deserialize)]
struct Tree {
    #[serde(default)]
    dossiers: Vec<Node>,
}

#[derive(Debug, Deserialize)]
struct Node {
    uuid: String,
    #[serde(default)]
    dossiers: Vec<Node>,
    #[serde(default)]
    groupes: Vec<Group>,
}

#[derive(Debug, Deserialize)]
struct Group {
    #[serde(default)]
    documents: Vec<Document>,
}

impl Node {
    fn find(&self, uuid: &str) -> Option<&Node> {
        if self.uuid == uuid {
            return Some(self);
        }
        self.dossiers.iter().find_map(|node| node.find(uuid))
    }

    fn collect(&self, found: &mut Vec<Document>) {
        for group in &self.groupes {
            found.extend(group.documents.iter().cloned());
        }
        for node in &self.dossiers {
            node.collect(found);
        }
    }
}

impl Client {
    /// Deposits a file in a folder of a cavity. One try: a transport error leaves it unknown
    /// whether ngkarst kept the file, and the caller lists the folder before it goes on
    /// (rule P-15).
    ///
    /// # Errors
    ///
    /// [`Error`] if the call fails or the answer is not a document.
    pub fn upload_document(
        &self,
        cavity: &str,
        folder: &str,
        name: &str,
        bytes: &[u8],
        kind: UploadKind,
    ) -> Result<Document, Error> {
        let path = format!("/api/v1/cavites/{cavity}/documents");
        let fields = [("dossier", folder), ("titre", name), ("type", kind.code())];
        let (content_type, body) = multipart(&fields, name, bytes);
        let answer = self.write(&path, &Call::Multipart(&content_type, &body))?;
        crate::folders::decode(&path, &answer)
    }

    /// The documents that a folder holds, the documents of its sub-folders included (rule
    /// P-13). A folder that the tree does not show holds none.
    ///
    /// # Errors
    ///
    /// [`Error`] if the call fails or the answer is not a tree of documents.
    pub fn folder_documents(&self, cavity: &str, folder: &str) -> Result<Vec<Document>, Error> {
        let path = format!("/api/v1/cavites/{cavity}/documents");
        let body = self.get(&path, &[])?;
        let tree: Tree = crate::folders::decode(&path, &body)?;
        let mut found = Vec::new();
        if let Some(node) = tree.dossiers.iter().find_map(|node| node.find(folder)) {
            node.collect(&mut found);
        }
        Ok(found)
    }

    /// Puts a document in the bin of ngkarst (rule P-13).
    ///
    /// # Errors
    ///
    /// [`Error`] if the call fails.
    pub fn delete_document(&self, document: &str) -> Result<(), Error> {
        self.write(&format!("/api/v1/documents/{document}"), &Call::Delete)
            .map(drop)
    }
}

/// A `multipart/form-data` body: the text fields, then the file in the field `fichier`. The
/// boundary is a text that the file does not hold.
fn multipart(fields: &[(&str, &str)], name: &str, bytes: &[u8]) -> (String, Vec<u8>) {
    let mut count = 0_u32;
    let boundary = loop {
        let candidate = format!("thkit-boundary-{count}");
        if !contains(bytes, candidate.as_bytes()) {
            break candidate;
        }
        count += 1;
    };
    let mut body = Vec::with_capacity(bytes.len() + 512);
    for (field, value) in fields {
        body.extend_from_slice(
            format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"{field}\"\r\n\r\n{}\r\n",
                header_safe(value)
            )
            .as_bytes(),
        );
    }
    body.extend_from_slice(
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"fichier\"; \
             filename=\"{}\"\r\nContent-Type: application/octet-stream\r\n\r\n",
            header_safe(name).replace('"', "_")
        )
        .as_bytes(),
    );
    body.extend_from_slice(bytes);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    (format!("multipart/form-data; boundary={boundary}"), body)
}

/// A text with no line break: a value cannot start a new header or part.
fn header_safe(text: &str) -> String {
    text.replace(['\r', '\n'], " ")
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle)
}

#[cfg(test)]
mod tests {
    use thkit_testkit::http::{MockServer, Reply};

    use super::{UploadKind, multipart};
    use crate::{Client, Error, Token};

    const CAVITY: &str = "0b7c2a6e-2f3d-4c1b-9a8e-5d4f3c2b1a09";
    const FOLDER: &str = "2d9e4c80-4b5f-4e3d-9ca0-7f6b5e4d3c2b";
    const SUB: &str = "3e0f5d91-5c60-4f4e-8db1-806c6f5e4d3c";

    fn client(server: &MockServer) -> Client {
        Client::new(server.url(), Token::new("ngk_secret"))
            .with_retry_delays(vec![std::time::Duration::ZERO, std::time::Duration::ZERO])
    }

    /// The server records a request just after it answers: wait for that record, then leave time
    /// for a second request that must not come. The second answer stays unused.
    fn requests_after_a_pause(server: &MockServer) -> usize {
        for _ in 0..200 {
            if !server.requests().is_empty() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
        server.requests().len()
    }

    #[test]
    fn a_file_of_no_known_kind_is_deposited_as_autre() {
        let server =
            MockServer::start(vec![Reply::json(201, r#"{"uuid":"4f11","titre":"a.csv"}"#)]);
        client(&server)
            .upload_document(CAVITY, FOLDER, "a.csv", b"1,2", UploadKind::Other)
            .unwrap();
        let requests = server.finish();
        assert!(requests[0].body.contains("name=\"type\"\r\n\r\nautre\r\n"));
    }

    #[test]
    fn deposits_a_file_in_the_folder() {
        let server = MockServer::start(vec![Reply::json(
            201,
            r#"{"uuid":"4f10","titre":"plan.pdf","extra":1}"#,
        )]);
        let document = client(&server)
            .upload_document(CAVITY, FOLDER, "plan.pdf", b"%PDF-body", UploadKind::Survey)
            .unwrap();
        assert_eq!(document.uuid, "4f10");
        let requests = server.finish();
        assert_eq!(requests[0].method, "POST");
        assert_eq!(
            requests[0].target,
            format!("/api/v1/cavites/{CAVITY}/documents")
        );
        assert!(
            requests[0]
                .header("content-type")
                .unwrap()
                .starts_with("multipart/form-data; boundary=")
        );
        let body = &requests[0].body;
        assert!(body.contains(&format!("name=\"dossier\"\r\n\r\n{FOLDER}\r\n")));
        assert!(body.contains("name=\"type\"\r\n\r\ntopographie\r\n"));
        assert!(body.contains("name=\"fichier\"; filename=\"plan.pdf\""));
        assert!(body.contains("%PDF-body"));
    }

    #[test]
    fn a_deposit_is_never_tried_again() {
        let server = MockServer::start(vec![
            Reply::json(503, r#"{"code":"unavailable","message":"down"}"#),
            Reply::json(201, r#"{"uuid":"4f10","titre":"x"}"#),
        ]);
        let error = client(&server)
            .upload_document(CAVITY, FOLDER, "x.pdf", b"x", UploadKind::Other)
            .unwrap_err();
        assert!(matches!(error, Error::Api { status: 503, .. }), "{error}");
        assert_eq!(requests_after_a_pause(&server), 1);
    }

    #[test]
    fn a_deposit_that_ngkarst_refused_with_429_is_tried_again() {
        let server = MockServer::start(vec![
            Reply::json(429, r#"{"code":"trop_de_requetes","message":"later"}"#),
            Reply::json(201, r#"{"uuid":"4f10","titre":"x"}"#),
        ]);
        let document = client(&server)
            .upload_document(CAVITY, FOLDER, "x.pdf", b"x", UploadKind::Other)
            .unwrap();
        assert_eq!(document.uuid, "4f10");
        assert_eq!(server.finish().len(), 2);
    }

    #[test]
    fn the_boundary_and_the_values_stay_inside_their_part() {
        let (content_type, body) = multipart(
            &[("titre", "a\r\nX-Evil: 1")],
            "n\"ame\n.pdf",
            b"--thkit-boundary-0 inside",
        );
        let text = String::from_utf8(body).unwrap();
        assert!(content_type.ends_with("thkit-boundary-1"));
        assert!(!text.contains("\nX-Evil"));
        assert!(text.contains("filename=\"n_ame .pdf\""));
    }

    #[test]
    fn lists_the_documents_of_a_folder_and_its_sub_folders() {
        let tree = format!(
            r#"{{"dossiers":[
              {{"uuid":"other","titre":"o","groupes":[{{"type":"x","documents":[{{"uuid":"d0","titre":"no"}}]}}]}},
              {{"uuid":"{FOLDER}","titre":"f",
                "groupes":[{{"type":"topographie","documents":[{{"uuid":"d1","titre":"a.pdf"}}]}}],
                "dossiers":[{{"uuid":"{SUB}","titre":"s","dossiers":[],
                  "groupes":[{{"type":"topo_logiciel","documents":[{{"uuid":"d2","titre":"m.3d"}}]}}]}}]}}
            ],"groupes":[]}}"#
        );
        let server = MockServer::start(vec![Reply::json(200, &tree)]);
        let documents = client(&server).folder_documents(CAVITY, FOLDER).unwrap();
        let uuids: Vec<&str> = documents.iter().map(|d| d.uuid.as_str()).collect();
        assert_eq!(uuids, ["d1", "d2"]);
        assert_eq!(
            server.finish()[0].target,
            format!("/api/v1/cavites/{CAVITY}/documents")
        );
    }

    #[test]
    fn a_folder_that_the_tree_does_not_show_holds_nothing() {
        let server = MockServer::start(vec![Reply::json(200, r#"{"dossiers":[]}"#)]);
        let documents = client(&server).folder_documents(CAVITY, FOLDER).unwrap();
        assert_eq!(documents.len(), 0);
    }

    #[test]
    fn reads_are_tried_again_and_a_delete_is_not() {
        let server = MockServer::start(vec![
            Reply::json(503, r#"{"code":"unavailable","message":"down"}"#),
            Reply::json(200, r#"{"dossiers":[]}"#),
        ]);
        client(&server).folder_documents(CAVITY, FOLDER).unwrap();
        assert_eq!(server.finish().len(), 2);
        let server = MockServer::start(vec![
            Reply::json(503, r#"{"code":"unavailable","message":"down"}"#),
            Reply::json(204, ""),
        ]);
        assert!(client(&server).delete_document("d1").is_err());
        assert_eq!(requests_after_a_pause(&server), 1);
        let requests = server.requests();
        assert_eq!(requests[0].method, "DELETE");
        assert_eq!(requests[0].target, "/api/v1/documents/d1");
    }
}
