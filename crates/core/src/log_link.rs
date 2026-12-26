//! Putting a log on mclo.gs, so that someone else can read it through a link.

use serde::Deserialize;

use crate::{Api, Error, Result};

const UPLOAD: &str = "https://api.mclo.gs/1/log";
/// The site keeps no more than this.
const MAX_LINES: usize = 25_000;

#[derive(Deserialize)]
struct Answer {
    success: bool,
    url: Option<String>,
    error: Option<String>,
}

impl Api {
    /// The text has to be cleaned of private things already.
    pub async fn log_link(&self, text: &str) -> Result<String> {
        let request = self.http.post(UPLOAD).form(&[("content", end_of(text))]);
        let answer: Answer = serde_json::from_slice(&self.send(request).await?.bytes().await?)
            .map_err(Error::BadReply)?;
        match answer.url {
            Some(url) if answer.success && url.starts_with("https://mclo.gs/") => Ok(url),
            _ => Err(Error::msg(format!(
                "mclo.gs didn't take the log: {}",
                answer.error.as_deref().unwrap_or("no reason given")
            ))),
        }
    }
}

/// The last lines, as that is where a log says what went wrong.
fn end_of(text: &str) -> &str {
    let mut breaks = text.trim_end_matches('\n').rmatch_indices('\n');
    breaks
        .nth(MAX_LINES - 1)
        .map_or(text, |(at, _)| &text[at + 1..])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_end() {
        assert_eq!(end_of("a\nb\n"), "a\nb\n");
        let long = "x\n".repeat(MAX_LINES) + "last\n";
        let kept = end_of(&long);
        assert_eq!(kept.lines().count(), MAX_LINES);
        assert!(kept.ends_with("last\n"));
    }
}
