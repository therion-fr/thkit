//! Client of the REST API of ngkarst (`/api/v1`), rules S-21 to S-24 of
//! `docs/specs/spec-outil-socle.md`.
//!
//! The client reads the cavities and the entrances, and manages the folders (rules L-15 to L-17 of
//! `docs/specs/spec-liens.md`). The uploads of outputs land with issue #4.
//!
//! The token never leaves the `Authorization` header: [`Token`] hides it from `Debug`, and the
//! errors carry the status, the code and the message of ngkarst, never the request.

mod documents;
mod folders;

pub use documents::{Document, UploadKind};
pub use folders::Folder;

use std::time::Duration;

use serde::Deserialize;
use serde::de::DeserializeOwned;

/// Largest page that ngkarst serves (`TAILLE_MAX_LISTE`).
pub const PAGE_SIZE: u32 = 500;

/// Delay of one call (rule S-24).
const TIMEOUT: Duration = Duration::from_secs(30);

/// Name of the variable that holds the address of the instance.
pub const URL_VARIABLE: &str = "NGKARST_URL";

/// Name of the variable that holds the API token.
pub const TOKEN_VARIABLE: &str = "NGKARST_TOKEN";

/// Hosts that may receive the token when the address comes from a versioned file: a list of
/// names split by commas. The environment sets it, never the repository.
pub const TRUSTED_HOSTS_VARIABLE: &str = "NGKARST_TRUSTED_HOSTS";

/// An API token (`ngk_…`). `Debug` and `Display` never show it.
#[derive(Clone)]
pub struct Token(String);

impl Token {
    /// Wraps a token.
    #[must_use]
    pub fn new(token: impl Into<String>) -> Self {
        Self(token.into())
    }
}

impl std::fmt::Debug for Token {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Token(***)")
    }
}

/// Error of the client.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// No address of the instance: neither `NGKARST_URL` nor the configuration gives one.
    #[error("no ngkarst address: set NGKARST_URL or `ngkarst.url` in .thkit.toml")]
    MissingUrl,
    /// The address of `.thkit.toml` is neither `http` on a loopback address nor `https` on a host
    /// of `NGKARST_TRUSTED_HOSTS`. A pull request can change this versioned file: the token must
    /// not follow it to another host or in clear text.
    #[error(
        "the address `{0}` of .thkit.toml must be http on the loopback address, or https with its \
         host in NGKARST_TRUSTED_HOSTS"
    )]
    InsecureUrl(String),
    /// No token in `NGKARST_TOKEN`.
    #[error("no ngkarst token: set NGKARST_TOKEN")]
    MissingToken,
    /// ngkarst answered with an error.
    #[error("ngkarst answered {status}{}: {message}", code_suffix(code.as_deref()))]
    Api {
        /// HTTP status.
        status: u16,
        /// `code` of the error body, if the body is an error of the API.
        code: Option<String>,
        /// `message` of the error body, or the start of the body.
        message: String,
    },
    /// The call did not reach ngkarst, or the answer did not come back.
    #[error("cannot reach ngkarst: {0}")]
    Transport(String),
    /// The answer is not the JSON that the client expects.
    #[error("unexpected answer of ngkarst for {path}: {source}")]
    Decode {
        /// Path of the call.
        path: String,
        /// Error of the decoder.
        source: serde_json::Error,
    },
}

/// One page of a list (`zPageListe` of ngkarst).
#[derive(Debug, Deserialize)]
struct Page<T> {
    total: u64,
    liste: Vec<T>,
}

/// Error body of the API (`ErreurApi` of ngkarst).
#[derive(Debug, Deserialize)]
struct ApiError {
    code: String,
    message: String,
}

/// A cavity of the list (`CaviteListe`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Cavity {
    /// Identifier.
    pub uuid: String,
    /// Name.
    #[serde(rename = "nom")]
    pub name: String,
    /// Number of entrances, those of the sub-cavities included.
    #[serde(rename = "entrees", default)]
    pub entrances: u32,
}

/// The cavity of an entrance.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct CavityRef {
    /// Identifier.
    pub uuid: String,
    /// Name.
    #[serde(rename = "nom")]
    pub name: String,
}

/// Position of an entrance, in WGS 84.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
pub struct Position {
    /// Latitude, in degrees.
    pub latitude: f64,
    /// Longitude, in degrees.
    pub longitude: f64,
}

/// An entrance of the list (`EntreeListe`).
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Entrance {
    /// Identifier.
    pub uuid: String,
    /// Name.
    #[serde(rename = "nom")]
    pub name: Option<String>,
    /// Cavity of the entrance.
    #[serde(rename = "cavite")]
    pub cavity: Option<CavityRef>,
    /// Position; absent when the reader may not see it.
    #[serde(default)]
    pub position: Option<Position>,
}

/// Client of one ngkarst instance. The subdomain of the address selects the organisation.
#[derive(Debug, Clone)]
pub struct Client {
    base: String,
    token: Token,
    agent: ureq::Agent,
    retry_delays: Vec<Duration>,
}

/// Time for one deposit: a file of 25 MB does not go through in the time of a read.
const UPLOAD_TIMEOUT: Duration = Duration::from_secs(600);

impl Client {
    /// A client of the instance at `base` (for example `https://scasse.ngkarst.example`).
    #[must_use]
    pub fn new(base: &str, token: Token) -> Self {
        let agent = ureq::Agent::config_builder()
            .timeout_global(Some(TIMEOUT))
            .http_status_as_error(false)
            .build()
            .into();
        Self {
            base: base.trim_end_matches('/').to_owned(),
            token,
            agent,
            retry_delays: vec![Duration::from_secs(1), Duration::from_secs(2)],
        }
    }

    /// A client from the environment: `NGKARST_URL`, else `configured_url`, and `NGKARST_TOKEN`.
    ///
    /// The environment is trusted. `configured_url` comes from a versioned file: it must be
    /// `http` on the loopback address, or `https` with its host in `NGKARST_TRUSTED_HOSTS`.
    ///
    /// # Errors
    ///
    /// [`Error::MissingUrl`], [`Error::InsecureUrl`] or [`Error::MissingToken`].
    pub fn from_env(configured_url: Option<&str>) -> Result<Self, Error> {
        let url = choose_url(
            non_empty_variable(URL_VARIABLE),
            configured_url,
            &non_empty_variable(TRUSTED_HOSTS_VARIABLE).unwrap_or_default(),
        )?;
        let token = non_empty_variable(TOKEN_VARIABLE).ok_or(Error::MissingToken)?;
        Ok(Self::new(&url, Token::new(token)))
    }

    /// Replaces the waits before each new try (two by default: 1 s, then 2 s).
    #[must_use]
    pub fn with_retry_delays(mut self, delays: Vec<Duration>) -> Self {
        self.retry_delays = delays;
        self
    }

    /// Address of the instance.
    #[must_use]
    pub fn base(&self) -> &str {
        &self.base
    }

    /// All the cavities that the token may read.
    ///
    /// # Errors
    ///
    /// [`Error`] if a page fails.
    pub fn cavities(&self) -> Result<Vec<Cavity>, Error> {
        self.all_pages("/api/v1/cavites")
    }

    /// All the entrances that the token may read.
    ///
    /// # Errors
    ///
    /// [`Error`] if a page fails.
    pub fn entrances(&self) -> Result<Vec<Entrance>, Error> {
        self.all_pages("/api/v1/entrees")
    }

    fn all_pages<T: DeserializeOwned>(&self, path: &str) -> Result<Vec<T>, Error> {
        let mut items = Vec::new();
        for page in 1_u32.. {
            let body = self.get(
                path,
                &[
                    ("page", page.to_string()),
                    ("taille", PAGE_SIZE.to_string()),
                ],
            )?;
            let page_items: Page<T> =
                serde_json::from_str(&body).map_err(|source| Error::Decode {
                    path: path.to_owned(),
                    source,
                })?;
            let empty = page_items.liste.is_empty();
            items.extend(page_items.liste);
            // Counts what came, not what was asked: the server may cap `taille` lower.
            if empty || items.len() as u64 >= page_items.total {
                break;
            }
        }
        Ok(items)
    }

    /// One GET, with the bounded retry of rule S-24. Gives the body of a 2xx answer.
    fn get(&self, path: &str, query: &[(&str, String)]) -> Result<String, Error> {
        let url = format!("{}{path}", self.base);
        let mut delays = self.retry_delays.iter();
        loop {
            let result = self.call_once(&url, &Call::Get(query));
            let retry = match &result {
                Err(Error::Transport(_)) => true,
                Err(Error::Api { status, .. }) => matches!(status, 429 | 502 | 503 | 504),
                _ => false,
            };
            match delays.next() {
                Some(delay) if retry => std::thread::sleep(*delay),
                _ => return result,
            }
        }
    }

    /// One write, never tried again after a transport error: the caller does not know whether
    /// ngkarst did the write, and reads the state before it decides (rule L-18). A 429 is the
    /// one exception: ngkarst refused the call before it did anything, so the write is tried
    /// again, as often as a read (rule P-15).
    fn write(&self, path: &str, call: &Call<'_>) -> Result<String, Error> {
        let url = format!("{}{path}", self.base);
        let mut delays = self.retry_delays.iter();
        loop {
            let result = self.call_once(&url, call);
            match (&result, delays.next()) {
                (Err(Error::Api { status: 429, .. }), Some(delay)) => std::thread::sleep(*delay),
                _ => return result,
            }
        }
    }

    fn call_once(&self, url: &str, call: &Call<'_>) -> Result<String, Error> {
        let authorization = format!("Bearer {}", self.token.0);
        let result = match call {
            Call::Get(query) => {
                let mut request = self
                    .agent
                    .get(url)
                    .header("Authorization", &authorization)
                    .header("Accept", "application/json");
                for (name, value) in *query {
                    request = request.query(*name, value);
                }
                request.call()
            }
            Call::Post(body) => self
                .agent
                .post(url)
                .header("Authorization", &authorization)
                .header("Accept", "application/json")
                .send_json(body),
            Call::Patch(body) => self
                .agent
                .patch(url)
                .header("Authorization", &authorization)
                .header("Accept", "application/json")
                .send_json(body),
            Call::Multipart(content_type, body) => self
                .agent
                .post(url)
                .header("Authorization", &authorization)
                .header("Accept", "application/json")
                .header("Content-Type", *content_type)
                .config()
                .timeout_global(Some(UPLOAD_TIMEOUT))
                .build()
                .send(*body),
            Call::Delete => self
                .agent
                .delete(url)
                .header("Authorization", &authorization)
                .header("Accept", "application/json")
                .call(),
        };
        let mut response = result.map_err(|error| Error::Transport(error.to_string()))?;
        let status = response.status().as_u16();
        let body = response
            .body_mut()
            .read_to_string()
            .map_err(|error| Error::Transport(error.to_string()))?;
        if (200..300).contains(&status) {
            return Ok(body);
        }
        Err(match serde_json::from_str::<ApiError>(&body) {
            Ok(ApiError { code, message }) => Error::Api {
                status,
                code: Some(code),
                message,
            },
            Err(_) => Error::Api {
                status,
                code: None,
                message: body.chars().take(200).collect(),
            },
        })
    }
}

/// One call to ngkarst.
enum Call<'a> {
    Get(&'a [(&'a str, String)]),
    Post(&'a serde_json::Value),
    Patch(&'a serde_json::Value),
    Delete,
    /// A multipart body, built by the caller, with its `Content-Type`.
    Multipart(&'a str, &'a [u8]),
}

/// ` (<code>)` after the status of an API error, if the body gave a code.
fn code_suffix(code: Option<&str>) -> String {
    code.map_or_else(String::new, |code| format!(" ({code})"))
}

/// The address to use: the environment first, then the file, which must be safe.
fn choose_url(
    from_env: Option<String>,
    configured: Option<&str>,
    trusted_hosts: &str,
) -> Result<String, Error> {
    if let Some(url) = from_env {
        return Ok(url);
    }
    let url = configured
        .filter(|url| !url.is_empty())
        .ok_or(Error::MissingUrl)?;
    if is_safe_configured_url(url, trusted_hosts) {
        Ok(url.to_owned())
    } else {
        Err(Error::InsecureUrl(url.to_owned()))
    }
}

/// `true` if the token may go to `url`: `https` on a trusted host, or `http` on the loopback
/// address.
fn is_safe_configured_url(url: &str, trusted_hosts: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    let (secure, rest) = if let Some(rest) = lower.strip_prefix("https://") {
        (true, rest)
    } else if let Some(rest) = lower.strip_prefix("http://") {
        (false, rest)
    } else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    // A name before `@` would hide the real host (`http://127.0.0.1@evil.example`).
    if authority.is_empty() || authority.contains('@') || authority.contains('\\') {
        return false;
    }
    let host = match authority.strip_prefix('[') {
        Some(inner) => inner.split(']').next().unwrap_or_default(),
        None => authority.split(':').next().unwrap_or_default(),
    };
    // A pull request can write the file: `https` alone does not make the host safe.
    if host.is_empty() {
        return false;
    }
    if secure {
        return trusted_hosts
            .split(',')
            .any(|trusted| trusted.trim().to_ascii_lowercase() == host);
    }
    host == "localhost"
        || host
            .parse::<std::net::IpAddr>()
            .is_ok_and(|address| address.is_loopback())
}

fn non_empty_variable(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|value| !value.is_empty())
}

#[cfg(test)]
mod tests {
    use super::{Client, Error, Token, is_safe_configured_url as safe_with};

    fn is_safe_configured_url(url: &str) -> bool {
        safe_with(url, "scasse.ngkarst.example, other.example")
    }
    use thkit_testkit::http::{MockServer, Reply};

    const TOKEN: &str = "ngk_0123456789abcdefghijklmnopqrstuvwxyzABCDEFG";

    fn client(server: &MockServer) -> Client {
        Client::new(&format!("{}/", server.url()), Token::new(TOKEN))
            .with_retry_delays(vec![std::time::Duration::ZERO, std::time::Duration::ZERO])
    }

    #[test]
    fn a_configured_address_must_be_https_on_a_trusted_host_or_loopback() {
        for safe in [
            "https://scasse.ngkarst.example",
            "HTTPS://scasse.ngkarst.example/",
            "http://localhost:3000",
            "http://127.0.0.1:3000/",
            "http://127.1.2.3",
            "http://[::1]:3000",
        ] {
            assert!(is_safe_configured_url(safe), "{safe}");
        }
        for unsafe_url in [
            "http://scasse.ngkarst.example",
            "https://sink.evil.example",
            "https://scasse.ngkarst.example.evil.example",
            "http://localhost.evil.example",
            "http://127.0.0.1@evil.example",
            "https://user@evil.example",
            "https://:443",
            "http://:3000",
            "http://10.0.0.1",
            "ftp://localhost",
            "scasse.ngkarst.example",
            "https://",
            "",
        ] {
            assert!(!is_safe_configured_url(unsafe_url), "{unsafe_url}");
        }
    }

    #[test]
    fn the_environment_wins_and_the_file_is_checked() {
        use super::choose_url;
        let env = Some("http://ci.internal:3000".to_owned());
        assert_eq!(
            choose_url(env, Some("https://file.example"), "").unwrap(),
            "http://ci.internal:3000"
        );
        assert!(matches!(
            choose_url(None, Some("http://evil.example"), ""),
            Err(Error::InsecureUrl(url)) if url == "http://evil.example"
        ));
        assert!(matches!(
            choose_url(None, Some(""), ""),
            Err(Error::MissingUrl)
        ));
        assert!(matches!(choose_url(None, None, ""), Err(Error::MissingUrl)));
        assert_eq!(
            choose_url(
                None,
                Some("https://file.example"),
                "a.example, file.example"
            )
            .unwrap(),
            "https://file.example"
        );
    }

    fn cavity(index: u32) -> String {
        format!(
            r#"{{"uuid":"u{index}","nom":"Cave {index}","entrees":1,"unites":[],"autresUnites":false}}"#
        )
    }

    #[test]
    fn reads_on_when_the_server_serves_shorter_pages() {
        let page = |number: u32, items: &[u32]| {
            let items: Vec<String> = items.iter().map(|&item| cavity(item)).collect();
            Reply::json(
                200,
                &format!(
                    r#"{{"total":3,"page":{number},"taille":2,"liste":[{}]}}"#,
                    items.join(",")
                ),
            )
        };
        let server = MockServer::start(vec![page(1, &[0, 1]), page(2, &[2])]);
        assert_eq!(client(&server).cavities().unwrap().len(), 3);
        assert_eq!(server.finish().len(), 2);
    }

    #[test]
    fn reads_every_page_with_the_token() {
        let first: Vec<String> = (0..500).map(cavity).collect();
        let server = MockServer::start(vec![
            Reply::json(
                200,
                &format!(
                    r#"{{"total":501,"page":1,"taille":500,"liste":[{}]}}"#,
                    first.join(",")
                ),
            ),
            Reply::json(
                200,
                &format!(
                    r#"{{"total":501,"page":2,"taille":500,"liste":[{}]}}"#,
                    cavity(500)
                ),
            ),
        ]);
        let cavities = client(&server).cavities().unwrap();
        assert_eq!(cavities.len(), 501);
        assert_eq!(cavities[500].name, "Cave 500");
        let requests = server.finish();
        assert_eq!(requests[0].target, "/api/v1/cavites?page=1&taille=500");
        assert_eq!(requests[1].target, "/api/v1/cavites?page=2&taille=500");
        assert_eq!(
            requests[0].header("authorization"),
            Some(format!("Bearer {TOKEN}").as_str())
        );
    }

    #[test]
    fn reads_entrances_with_or_without_position() {
        let server = MockServer::start(vec![Reply::json(
            200,
            r#"{"total":2,"page":1,"taille":500,"liste":[
                {"uuid":"e1","nom":null,"cavite":{"uuid":"c1","nom":"A"},"zone":null,"unite":null,
                 "position":{"latitude":46.1,"longitude":6.2}},
                {"uuid":"e2","nom":"B","cavite":null,"zone":null,"unite":null}]}"#,
        )]);
        let entrances = client(&server).entrances().unwrap();
        assert_eq!(
            entrances[0]
                .cavity
                .as_ref()
                .map(|cavity| cavity.name.as_str()),
            Some("A")
        );
        assert!(entrances[0].position.is_some());
        assert_eq!(entrances[1].position, None);
        assert_eq!(
            server.finish()[0].target,
            "/api/v1/entrees?page=1&taille=500"
        );
    }

    #[test]
    fn gives_the_api_error_without_the_token() {
        let server = MockServer::start(vec![Reply::json(
            400,
            r#"{"code":"validation","message":"Paramètres invalides","champs":{"taille":"trop grand"}}"#,
        )]);
        let error = client(&server).cavities().unwrap_err();
        assert!(
            matches!(&error, Error::Api { status: 400, code: Some(code), .. } if code == "validation")
        );
        let text = format!("{error} {error:?}");
        assert_eq!(
            error.to_string(),
            "ngkarst answered 400 (validation): Paramètres invalides"
        );
        assert!(!text.contains(TOKEN), "{text}");
        assert_eq!(format!("{:?}", Token::new(TOKEN)), "Token(***)");
    }

    #[test]
    fn retries_twice_on_a_busy_server() {
        let server = MockServer::start(vec![
            Reply::text(503, "busy"),
            Reply::text(502, "<html>bad gateway</html>"),
            Reply::json(200, r#"{"total":0,"page":1,"taille":500,"liste":[]}"#),
        ]);
        assert_eq!(client(&server).cavities().unwrap(), []);
        assert_eq!(server.finish().len(), 3);

        let server = MockServer::start(vec![
            Reply::text(503, "busy"),
            Reply::text(503, "busy"),
            Reply::text(503, "still busy"),
        ]);
        let error = client(&server).cavities().unwrap_err();
        assert_eq!(error.to_string(), "ngkarst answered 503: still busy");
        assert_eq!(server.finish().len(), 3);
    }

    #[test]
    fn retries_on_429_and_504() {
        let server = MockServer::start(vec![
            Reply::text(429, "slow down"),
            Reply::text(504, "timeout"),
            Reply::json(200, r#"{"total":0,"page":1,"taille":500,"liste":[]}"#),
        ]);
        assert_eq!(client(&server).cavities().unwrap(), []);
        assert_eq!(server.finish().len(), 3);
    }

    #[test]
    fn does_not_retry_a_client_error() {
        let server = MockServer::start(vec![Reply::json(
            404,
            r#"{"code":"introuvable","message":"Introuvable"}"#,
        )]);
        assert!(client(&server).cavities().is_err());
        assert_eq!(server.finish().len(), 1);
    }

    #[test]
    fn reports_a_transport_error() {
        // Nothing listens on port 9 of the loopback: the connection is refused.
        // Two retries without delay: the error stays a transport error.
        let client = Client::new("http://127.0.0.1:9", Token::new(TOKEN))
            .with_retry_delays(vec![std::time::Duration::ZERO, std::time::Duration::ZERO]);
        let error = client.cavities().unwrap_err();
        assert!(matches!(error, Error::Transport(_)), "{error}");
        assert!(!error.to_string().contains(TOKEN));
    }

    #[test]
    fn rejects_an_undecodable_page() {
        let server = MockServer::start(vec![Reply::json(200, r#"{"items":[]}"#)]);
        let error = client(&server).cavities().unwrap_err();
        assert!(
            error
                .to_string()
                .starts_with("unexpected answer of ngkarst for /api/v1/cavites")
        );
    }
}
