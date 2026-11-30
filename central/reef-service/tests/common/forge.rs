//! A forge for the suite that serves a bare repo over smart HTTP to a caller with its token alone
//! (C159)
//!
//! It runs `git http-backend` as CGI for each request, on a loopback port of its own, so the
//! service's git reaches it as it would a private repo on GitHub or GitLab over https. A request
//! with no `Authorization`, or one whose basic auth carries another token, gets a 401 asking for
//! basic auth, as a forge answers. Like GitLab, it takes any username with the token. It keeps
//! each `Authorization` it was sent, so a case can see what git sent.

use axum::Router;
use axum::body::{Body, Bytes};
use axum::extract::{Request, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use tokio::io::AsyncWriteExt;
use tokio::task::JoinHandle;

/// What the forge's every request reads
#[derive(Clone)]
struct Served {
    /// The directory the repos it serves are in
    root: PathBuf,
    /// The token it takes, which a case can change
    token: Arc<Mutex<String>>,
    /// The username sent with each token it was sent, in order
    users: Arc<Mutex<Vec<String>>>,
}

/// A forge serving one bare repo, by its token alone
pub struct Forge {
    /// The repo's URL, `http://127.0.0.1:<port>/<repo>.git`
    pub url: String,
    /// The token it takes now
    token: Arc<Mutex<String>>,
    /// The username sent with each token it was sent, in order
    users: Arc<Mutex<Vec<String>>>,
    /// Its server's task, stopped when it is dropped
    server: JoinHandle<()>,
}

impl Forge {
    /// Serves a bare repo on a loopback port of its own to a caller with a token
    ///
    /// # Arguments
    ///
    /// * `bare` - The bare repo, as [`super::git::published`] made it
    /// * `token` - The token it takes
    pub async fn serve(bare: &Path, token: &str) -> anyhow::Result<Forge> {
        // the repo by its name, under the directory it is in
        let root = bare
            .parent()
            .ok_or_else(|| anyhow::anyhow!("{} has no parent", bare.display()))?
            .to_path_buf();
        let name = bare
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| anyhow::anyhow!("{} has no utf-8 name", bare.display()))?
            .to_string();
        let token = Arc::new(Mutex::new(token.to_string()));
        let users = Arc::new(Mutex::new(Vec::new()));
        let served = Served {
            root,
            token: token.clone(),
            users: users.clone(),
        };
        // every path answered by git, once the token is checked
        let router = Router::new().fallback(answer).with_state(served);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
        let address = listener.local_addr()?;
        let server = tokio::spawn(async move {
            let _ = axum::serve(listener, router).await;
        });
        Ok(Forge {
            url: format!("http://{address}/{name}"),
            token,
            users,
            server,
        })
    }

    /// Takes another token from now on, as a token rotated on the forge is
    ///
    /// # Arguments
    ///
    /// * `token` - The token it takes now
    pub fn rotate(&self, token: &str) {
        *self
            .token
            .lock()
            .unwrap_or_else(|poison| poison.into_inner()) = token.to_string();
    }

    /// The username sent with each token the forge was sent, in order
    pub fn users(&self) -> Vec<String> {
        self.users
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone()
    }
}

impl Drop for Forge {
    /// Stops the forge's server
    fn drop(&mut self) {
        self.server.abort();
    }
}

/// The username and token a request's basic auth carries, if it carries any
///
/// # Arguments
///
/// * `headers` - The request's headers
fn basic(headers: &HeaderMap) -> Option<(String, String)> {
    // `Basic <base64 of user:token>`
    let value = headers.get(header::AUTHORIZATION)?.to_str().ok()?;
    let encoded = value.strip_prefix("Basic ")?;
    let decoded = String::from_utf8(BASE64.decode(encoded.trim()).ok()?).ok()?;
    let (user, token) = decoded.split_once(':')?;
    Some((user.to_string(), token.to_string()))
}

/// Answers one request: a 401 without the token, else what `git http-backend` says
///
/// # Arguments
///
/// * `served` - What the forge serves
/// * `request` - The request
async fn answer(State(served): State<Served>, request: Request) -> Response {
    // the token, with any username, or a request for one
    let (parts, body) = request.into_parts();
    let wanted = served
        .token
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .clone();
    match basic(&parts.headers) {
        Some((user, token)) if token == wanted => {
            served
                .users
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .push(user);
        }
        _ => {
            let mut refused = (StatusCode::UNAUTHORIZED, "token wanted").into_response();
            refused.headers_mut().insert(
                header::WWW_AUTHENTICATE,
                HeaderValue::from_static("Basic realm=\"forge\""),
            );
            return refused;
        }
    }
    // the body whole, as CGI hands it on
    let body = match axum::body::to_bytes(body, usize::MAX).await {
        Ok(body) => body,
        Err(error) => return (StatusCode::BAD_REQUEST, error.to_string()).into_response(),
    };
    match backend(&served.root, &parts, body).await {
        Ok(response) => response,
        Err(error) => (StatusCode::INTERNAL_SERVER_ERROR, format!("{error:#}")).into_response(),
    }
}

/// Runs `git http-backend` for a request, and reads its CGI answer back as a response
///
/// # Arguments
///
/// * `root` - The directory the repos are in
/// * `parts` - The request's method, path and headers
/// * `body` - Its body
async fn backend(
    root: &Path,
    parts: &axum::http::request::Parts,
    body: Bytes,
) -> anyhow::Result<Response> {
    // the request as CGI's variables, every repo under the root exported
    let header = |name: header::HeaderName| {
        parts
            .headers
            .get(name)
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default()
            .to_string()
    };
    let protocol = parts
        .headers
        .get("git-protocol")
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default()
        .to_string();
    let mut git = tokio::process::Command::new("git");
    git.arg("http-backend")
        .env("GIT_PROJECT_ROOT", root)
        .env("GIT_HTTP_EXPORT_ALL", "1")
        .env("PATH_INFO", parts.uri.path())
        .env("QUERY_STRING", parts.uri.query().unwrap_or_default())
        .env("REQUEST_METHOD", parts.method.as_str())
        .env("CONTENT_TYPE", header(header::CONTENT_TYPE))
        .env("CONTENT_LENGTH", body.len().to_string())
        .env("HTTP_CONTENT_ENCODING", header(header::CONTENT_ENCODING))
        .env("GIT_PROTOCOL", protocol)
        .env("REMOTE_ADDR", "127.0.0.1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    let mut child = git.spawn()?;
    // the body in, then its answer out
    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| anyhow::anyhow!("git http-backend took no input"))?;
    stdin.write_all(&body).await?;
    drop(stdin);
    let output = child.wait_with_output().await?;
    anyhow::ensure!(
        output.status.success(),
        "git http-backend failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    // CGI's headers, a blank line, then the body
    let out = output.stdout;
    let (end, skip) = match out.windows(4).position(|window| window == b"\r\n\r\n") {
        Some(end) => (end, 4),
        None => (
            out.windows(2)
                .position(|window| window == b"\n\n")
                .ok_or_else(|| anyhow::anyhow!("git http-backend sent no headers"))?,
            2,
        ),
    };
    let head = String::from_utf8_lossy(&out[..end]).into_owned();
    let mut response = Response::new(Body::from(out[end + skip..].to_vec()));
    for line in head.lines() {
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        let value = value.trim();
        match name.trim().eq_ignore_ascii_case("status") {
            // CGI's status, `200 OK`
            true => {
                let code = value.split_whitespace().next().unwrap_or("200");
                *response.status_mut() = StatusCode::from_bytes(code.as_bytes())?;
            }
            false => {
                response.headers_mut().append(
                    header::HeaderName::from_bytes(name.trim().as_bytes())?,
                    HeaderValue::from_str(value)?,
                );
            }
        }
    }
    Ok(response)
}
