//! Mojang's news about Java Edition, as its own launcher shows it.

use serde::{Deserialize, Serialize};

use crate::{Api, Error, Result};

const SITE: &str = "https://launchercontent.mojang.com";
const MOST: usize = 12;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct NewsItem {
    pub title: String,
    pub text: String,
    /// Such as `2026-12-08`.
    pub date: String,
    pub link: String,
    pub picture: Option<String>,
}

#[derive(Deserialize)]
struct Feed {
    entries: Vec<Entry>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Entry {
    title: String,
    #[serde(default)]
    text: String,
    #[serde(default)]
    date: String,
    read_more_link: Option<String>,
    news_page_image: Option<Picture>,
    #[serde(default)]
    news_type: Vec<String>,
}

#[derive(Deserialize)]
struct Picture {
    url: String,
}

/// The newest first, without what is only about other Minecraft games.
fn java(feed: Feed) -> Vec<NewsItem> {
    let mut all: Vec<NewsItem> = feed
        .entries
        .into_iter()
        .filter(|e| e.news_type.iter().any(|t| t == "Java"))
        .filter_map(|e| {
            Some(NewsItem {
                link: e.read_more_link.filter(|l| l.starts_with("https://"))?,
                picture: e
                    .news_page_image
                    .filter(|p| p.url.starts_with('/'))
                    .map(|p| format!("{SITE}{}", p.url)),
                title: e.title,
                text: e.text,
                date: e.date,
            })
        })
        .collect();
    all.sort_by(|a, b| b.date.cmp(&a.date));
    all.truncate(MOST);
    all
}

impl Api {
    pub async fn news(&self) -> Result<Vec<NewsItem>> {
        let request = self.http.get(format!("{SITE}/v2/news.json"));
        let feed = serde_json::from_slice(&self.fetch(request).await?).map_err(Error::BadReply)?;
        Ok(java(feed))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_java_news_newest_first() {
        let feed = serde_json::from_str(
            r#"{"entries":[
            {"title":"Old","date":"2026-01-01","newsType":["Java"],"readMoreLink":"https://a"},
            {"title":"Phone","date":"2026-03-01","newsType":["Bedrock"],"readMoreLink":"https://a"},
            {"title":"New","date":"2026-02-01","newsType":["News page","Java"],
             "readMoreLink":"https://a","newsPageImage":{"url":"/v2/images/a.png"}}
        ]}"#,
        )
        .unwrap();
        let found = java(feed);
        let titles: Vec<&str> = found.iter().map(|n| n.title.as_str()).collect();
        assert_eq!(titles, ["New", "Old"]);
        assert_eq!(
            found[0].picture.as_deref(),
            Some("https://launchercontent.mojang.com/v2/images/a.png")
        );
    }
}
