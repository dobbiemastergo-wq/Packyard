//! Public servers that are listed on Modrinth, and what to play each one with.

use serde::{Deserialize, Serialize};

use crate::{Address, Api, Result, api::PAGE_SIZE};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PublicServer {
    pub project_id: String,
    pub name: String,
    pub summary: String,
    pub icon_url: Option<String>,
    pub address: String,
    /// How many were on it when Modrinth last looked.
    pub players: Option<u64>,
    pub content: ServerContent,
}

/// What the server is played with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ServerContent {
    Modpack {
        project: String,
        version: String,
        name: String,
    },
    Vanilla {
        minecraft: String,
    },
}

#[derive(Debug, Serialize)]
pub struct ServerPage {
    pub hits: Vec<PublicServer>,
    /// Where the next page starts.
    pub next: u32,
    pub total_hits: u32,
}

#[derive(Deserialize)]
struct Found {
    hits: Vec<Hit>,
    total_hits: u32,
}

#[derive(Deserialize)]
struct Hit {
    project_id: String,
    name: String,
    #[serde(default)]
    summary: String,
    icon_url: Option<String>,
    minecraft_java_server: Option<JavaServer>,
}

#[derive(Deserialize)]
struct JavaServer {
    #[serde(default)]
    address: String,
    content: Option<Content>,
    ping: Option<Ping>,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Content {
    Modpack {
        project_id: Option<String>,
        version_id: Option<String>,
        project_name: Option<String>,
    },
    Vanilla {
        recommended_game_version: Option<String>,
        #[serde(default)]
        supported_game_versions: Vec<String>,
    },
    #[serde(other)]
    Unknown,
}

#[derive(Deserialize)]
struct Ping {
    data: Option<PingData>,
}

#[derive(Deserialize)]
struct PingData {
    players_online: Option<u64>,
}

/// Nothing for a server that can't be set up: one without a usable address, or
/// that doesn't say what it is played with.
fn usable(hit: Hit) -> Option<PublicServer> {
    let server = hit.minecraft_java_server?;
    server.address.parse::<Address>().ok()?;
    let content = match server.content? {
        Content::Modpack {
            project_id,
            version_id,
            project_name,
        } => ServerContent::Modpack {
            project: project_id?,
            version: version_id?,
            name: project_name.unwrap_or_else(|| "its own".into()),
        },
        Content::Vanilla {
            recommended_game_version,
            supported_game_versions,
        } => ServerContent::Vanilla {
            // The list starts with the newest.
            minecraft: recommended_game_version
                .or_else(|| supported_game_versions.into_iter().next())?,
        },
        Content::Unknown => return None,
    };
    Some(PublicServer {
        project_id: hit.project_id,
        name: hit.name,
        summary: hit.summary,
        icon_url: hit.icon_url,
        address: server.address,
        players: server.ping.and_then(|p| p.data?.players_online),
        content,
    })
}

impl Api {
    pub async fn public_servers(&self, text: &str, offset: u32) -> Result<ServerPage> {
        let url = format!("{}/search", self.endpoints.modrinth_v3);
        let found: Found = self
            .get(
                url,
                &[
                    ("query", text.to_owned()),
                    (
                        "new_filters",
                        "project_types = minecraft_java_server".to_owned(),
                    ),
                    ("offset", offset.to_string()),
                    ("limit", PAGE_SIZE.to_string()),
                ],
            )
            .await?;
        Ok(ServerPage {
            next: offset + found.hits.len() as u32,
            total_hits: found.total_hits,
            hits: found.hits.into_iter().filter_map(usable).collect(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(address: &str, content: &str) -> Option<PublicServer> {
        let json = format!(
            r#"{{"project_id":"a","name":"A","icon_url":null,"minecraft_java_server":
            {{"address":"{address}","content":{content},"ping":{{"data":{{"players_online":7}}}}}}}}"#
        );
        usable(serde_json::from_str(&json).unwrap())
    }

    #[test]
    fn reads_what_a_server_is_played_with() {
        let pack = read(
            "play.example.net",
            r#"{"kind":"modpack","project_id":"p","version_id":"v","project_name":"Pack"}"#,
        )
        .unwrap();
        assert_eq!(pack.players, Some(7));
        assert!(matches!(pack.content, ServerContent::Modpack { version, .. } if version == "v"));

        let vanilla = read(
            "example.net:25566",
            r#"{"kind":"vanilla","recommended_game_version":null,"supported_game_versions":["26.2","1.21"]}"#,
        )
        .unwrap();
        let minecraft = "26.2".to_owned();
        assert_eq!(vanilla.content, ServerContent::Vanilla { minecraft });
    }

    #[test]
    fn leaves_out_what_cant_be_set_up() {
        let vanilla = r#"{"kind":"vanilla","recommended_game_version":"1.21"}"#;
        assert!(read("", vanilla).is_none());
        assert!(read("example.net", "null").is_none());
        assert!(read("example.net", r#"{"kind":"something_new"}"#).is_none());
    }
}
