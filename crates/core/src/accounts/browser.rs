//! Signing in on Microsoft's page. The browser brings the answer back to an address
//! on this PC that only exists while Packyard waits for it.
//!
//! This is the way for desktop apps in RFC 8252, with PKCE: the answer is worthless
//! without a secret that never leaves Packyard.

use std::time::Duration;

use base64::{Engine, prelude::BASE64_URL_SAFE_NO_PAD};
use reqwest::Url;
use sha2::{Digest, Sha256};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    task::JoinSet,
    time::timeout,
};
use uuid::Uuid;

use super::service::{CLIENT, SCOPE};
use crate::{Error, Result};

/// How long the player gets to sign in.
const PATIENCE: Duration = Duration::from_secs(15 * 60);
/// A browser can open a connection and send nothing.
const READING: Duration = Duration::from_secs(10);
const LARGEST_REQUEST: usize = 16 * 1024;

/// One try to sign in, which ends when this is dropped.
pub struct Attempt {
    listener: TcpListener,
    url: String,
    state: String,
    answer: Answer,
}

/// What Microsoft's page sent back, and what is needed to use it.
pub struct Answer {
    pub(super) code: String,
    pub(super) redirect: String,
    pub(super) verifier: String,
}

/// 122 random bits.
fn random() -> String {
    Uuid::new_v4().simple().to_string()
}

impl Attempt {
    pub(super) async fn start(page: &str) -> Result<Self> {
        // Only this PC can reach it.
        let listener = TcpListener::bind(("127.0.0.1", 0)).await?;
        let redirect = format!("http://localhost:{}", listener.local_addr()?.port());
        let verifier = random() + &random();
        let challenge = BASE64_URL_SAFE_NO_PAD.encode(Sha256::digest(&verifier));
        let state = random();
        let url = Url::parse_with_params(
            page,
            [
                ("client_id", CLIENT),
                ("response_type", "code"),
                ("redirect_uri", &redirect),
                ("scope", SCOPE),
                ("state", &state),
                ("code_challenge", &challenge),
                ("code_challenge_method", "S256"),
                // Or it would take the account that the browser is signed in with.
                ("prompt", "select_account"),
            ],
        )
        .map_err(|_| Error::msg("Microsoft's page has a wrong address"))?;
        Ok(Self {
            listener,
            url: url.into(),
            state,
            answer: Answer {
                code: String::new(),
                redirect,
                verifier,
            },
        })
    }

    /// Microsoft's page, to open in the browser.
    pub fn url(&self) -> &str {
        &self.url
    }

    /// Waits until the player is done on Microsoft's page.
    pub async fn answer(mut self) -> Result<Answer> {
        let code = timeout(PATIENCE, self.code())
            .await
            .map_err(|_| Error::msg("Signing in took too long. Try again."))??;
        self.answer.code = code;
        Ok(self.answer)
    }

    async fn code(&self) -> Result<String> {
        // Side by side, so that a silent connection doesn't hold up the real one.
        let mut visits = JoinSet::new();
        loop {
            tokio::select! {
                visit = self.listener.accept() => {
                    if let Ok((stream, _)) = visit {
                        visits.spawn(serve(stream, self.state.clone()));
                    }
                }
                Some(done) = visits.join_next() => {
                    if let Ok(Some(result)) = done {
                        return result;
                    }
                }
            }
        }
    }
}

/// Answers the browser. Gives nothing for anything but Microsoft's answer.
async fn serve(mut stream: TcpStream, state: String) -> Option<Result<String>> {
    let request = timeout(READING, read(&mut stream)).await.ok()??;
    let result = understand(&request, &state);
    let (status, title, text) = match &result {
        None => ("404 Not Found", "Nothing here", ""),
        Some(Ok(_)) => (
            "200 OK",
            "Go back to Packyard",
            "You can close this page. Packyard does the rest.",
        ),
        Some(Err(_)) => (
            "200 OK",
            "You aren't signed in",
            "You can close this page and try again in Packyard.",
        ),
    };
    let page = format!(
        "<!doctype html><html lang=\"en\"><meta charset=\"utf-8\"><title>{title}</title>\
         <style>html{{color-scheme:light dark;font:18px system-ui;text-align:center}}\
         body{{margin:25vh auto;max-width:30em}}</style><h1>{title}</h1><p>{text}</p></html>"
    );
    let answer = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\n\
         Content-Length: {}\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\n\
         Content-Security-Policy: default-src 'none'; style-src 'unsafe-inline'\r\n\
         Connection: close\r\n\r\n{page}",
        page.len()
    );
    // Signing in goes on when the browser is gone already.
    let _ = timeout(READING, async {
        stream.write_all(answer.as_bytes()).await?;
        stream.shutdown().await
    })
    .await;
    result
}

/// The start of a request, up to its empty line.
async fn read(stream: &mut TcpStream) -> Option<String> {
    let mut request = Vec::new();
    let mut part = [0; 2048];
    while !request.windows(4).any(|end| end == b"\r\n\r\n") {
        let length = stream.read(&mut part).await.ok()?;
        if length == 0 || request.len() > LARGEST_REQUEST {
            return None;
        }
        request.extend_from_slice(&part[..length]);
    }
    String::from_utf8(request).ok()
}

fn understand(request: &str, state: &str) -> Option<Result<String>> {
    let path = request.strip_prefix("GET ")?.split(' ').next()?;
    let url = Url::parse("http://localhost").ok()?.join(path).ok()?;
    let value = |name| {
        let mut all = url.query_pairs();
        all.find_map(|(key, value)| (key == name).then(|| value.into_owned()))
    };
    // Another page in the browser can come here too, but doesn't know this.
    if value("state")? != state {
        return None;
    }
    if let Some(code) = value("code") {
        return Some(Ok(code));
    }
    let error = value("error")?;
    Some(Err(if error == "access_denied" {
        Error::Stopped
    } else {
        let more = value("error_description").unwrap_or(error);
        Error::msg(format!("Microsoft couldn't sign you in: {more}"))
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_listens_to_microsofts_answer() {
        let ask = |path: &str| understand(&format!("GET {path} HTTP/1.1\r\n\r\n"), "right");
        assert_eq!(ask("/?code=a%2Fb&state=right").unwrap().unwrap(), "a/b");
        assert!(ask("/?code=a&state=wrong").is_none());
        assert!(ask("/?code=a").is_none());
        assert!(ask("/favicon.ico").is_none());
        assert!(understand("POST /?code=a&state=right HTTP/1.1", "right").is_none());
        let denied = ask("/?error=access_denied&state=right").unwrap();
        assert!(matches!(denied, Err(Error::Stopped)));
        let failed = ask("/?error=server_error&error_description=Busy+now&state=right");
        assert!(
            failed
                .unwrap()
                .unwrap_err()
                .to_string()
                .ends_with("Busy now")
        );
    }

    #[tokio::test]
    async fn waits_for_the_browser() {
        let attempt = Attempt::start("https://example.com/authorize")
            .await
            .unwrap();
        let url = Url::parse(attempt.url()).unwrap();
        let value = |name: &str| url.query_pairs().find(|(key, _)| key == name).unwrap().1;
        let (redirect, state) = (value("redirect_uri"), value("state"));
        let port = redirect.rsplit(':').next().unwrap();
        let address = format!("127.0.0.1:{port}");
        let challenge = Sha256::digest(&attempt.answer.verifier);
        assert_eq!(
            value("code_challenge"),
            BASE64_URL_SAFE_NO_PAD.encode(challenge)
        );

        let waiting = tokio::spawn(attempt.answer());
        // Like browsers do, it opens one connection more than it uses.
        let _silent = TcpStream::connect(&address).await.unwrap();
        let get = |query: String| reqwest::get(format!("http://{address}/{query}"));
        assert_eq!(get("favicon.ico".into()).await.unwrap().status(), 404);
        let page = get(format!("?code=abc&state={state}")).await.unwrap();
        assert!(page.text().await.unwrap().contains("Go back to Packyard"));
        let answer = waiting.await.unwrap().unwrap();
        assert_eq!(
            (answer.code.as_str(), &*answer.redirect),
            ("abc", &*redirect)
        );
    }
}
