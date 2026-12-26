use std::time::Duration;

use base64::{Engine, prelude::BASE64_STANDARD};
use reqwest::{Client, Response, StatusCode};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use uuid::Uuid;

use crate::{Arms, Error, Friend, Result, skins::LARGEST_PNG};

/// Looks up the skins that players wear, through Mojang's public services.
/// They need no key and no sign-in.
pub struct Players {
    http: Client,
    names: String,
    profiles: String,
    textures: String,
}

/// A skin as someone wears it now.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct WornSkin {
    /// The player's name, with the capitals they chose.
    pub name: String,
    pub arms: Arms,
    /// The image as base64. Old skins are 64×32.
    pub png: String,
}

/// A cape as someone wears it now.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct WornCape {
    pub name: String,
    /// The image as base64.
    pub png: String,
}

#[derive(Deserialize)]
struct Player {
    id: Uuid,
    name: String,
}

#[derive(Deserialize)]
struct Profile {
    properties: Vec<Property>,
}

#[derive(Deserialize)]
struct Property {
    name: String,
    value: String,
}

#[derive(Deserialize)]
struct Wearing {
    textures: Textures,
}

#[derive(Deserialize)]
struct Textures {
    #[serde(rename = "SKIN")]
    skin: Option<Texture>,
    #[serde(rename = "CAPE")]
    cape: Option<Texture>,
}

#[derive(Deserialize)]
struct Texture {
    url: String,
    metadata: Option<Metadata>,
}

#[derive(Deserialize)]
struct Metadata {
    model: Option<String>,
}

async fn json<T: DeserializeOwned>(response: Response) -> Result<T> {
    serde_json::from_slice(&response.bytes().await?).map_err(Error::BadReply)
}

fn unknown(name: &str) -> Error {
    Error::msg(format!(
        "There is no Minecraft: Java Edition player called {name}"
    ))
}

impl Players {
    pub fn new() -> Result<Self> {
        Ok(Self {
            http: Client::builder()
                .user_agent(concat!("Packyard/", env!("CARGO_PKG_VERSION")))
                .timeout(Duration::from_secs(20))
                .build()?,
            names: "https://api.minecraftservices.com/minecraft/profile/lookup/name".into(),
            profiles: "https://sessionserver.mojang.com/session/minecraft/profile".into(),
            textures: "https://textures.minecraft.net/texture".into(),
        })
    }

    /// Finds a player by name, with the capitals they chose.
    pub async fn find(&self, name: &str) -> Result<Friend> {
        let name = name.trim();
        let usual = |c: char| c.is_ascii_alphanumeric() || c == '_';
        if name.is_empty() || name.len() > 25 || !name.chars().all(usual) {
            return Err(Error::msg(
                "Player names only have letters, numbers and underscores",
            ));
        }

        let found = self.get(&self.names, name).await?;
        let player: Player = json(found.ok_or_else(|| unknown(name))?).await?;
        Ok(Friend {
            uuid: player.id,
            name: player.name,
        })
    }

    pub async fn skin(&self, name: &str) -> Result<WornSkin> {
        let (player, textures) = self.wearing(name).await?;
        let Some(skin) = textures.skin else {
            return Err(Error::msg(format!(
                "{} wears one of Minecraft's standard skins, so there is no skin to copy",
                player.name
            )));
        };
        let slim = skin.metadata.and_then(|m| m.model).as_deref() == Some("slim");
        Ok(WornSkin {
            png: self.image(&skin.url).await?,
            name: player.name,
            arms: if slim { Arms::Slim } else { Arms::Classic },
        })
    }

    pub async fn cape(&self, name: &str) -> Result<WornCape> {
        let (player, textures) = self.wearing(name).await?;
        let Some(cape) = textures.cape else {
            return Err(Error::msg(format!("{} isn't wearing a cape", player.name)));
        };
        Ok(WornCape {
            png: self.image(&cape.url).await?,
            name: player.name,
        })
    }

    async fn wearing(&self, name: &str) -> Result<(Friend, Textures)> {
        let player = self.find(name).await?;
        let id = player.uuid.simple().to_string();
        let found = self.get(&self.profiles, &id).await?;
        let profile: Profile = json(found.ok_or_else(|| unknown(&player.name))?).await?;

        let unreadable = || Error::msg("Mojang's answer about this player couldn't be understood");
        let textures = profile.properties.iter().find(|p| p.name == "textures");
        let textures = BASE64_STANDARD
            .decode(&textures.ok_or_else(unreadable)?.value)
            .map_err(|_| unreadable())?;
        let wearing: Wearing = serde_json::from_slice(&textures)?;
        Ok((player, wearing.textures))
    }

    /// An image from Mojang's answer, as base64.
    async fn image(&self, url: &str) -> Result<String> {
        let unreadable = || Error::msg("Mojang's answer about this player couldn't be understood");
        // Only the file's name is taken from the answer, so that the image
        // always comes from Mojang's own server, over HTTPS.
        let file = url.rsplit('/').next().unwrap_or_default();
        if file.is_empty() || !file.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err(unreadable());
        }
        let image = self.get(&self.textures, file).await?;
        let image = image.ok_or_else(unreadable)?;
        if image
            .content_length()
            .is_some_and(|n| n > LARGEST_PNG as u64)
        {
            return Err(unreadable());
        }
        Ok(BASE64_STANDARD.encode(image.bytes().await?))
    }

    /// Gives nothing when the service says that it doesn't exist.
    async fn get(&self, service: &str, what: &str) -> Result<Option<Response>> {
        let response = self.http.get(format!("{service}/{what}")).send().await?;
        match response.status() {
            StatusCode::NOT_FOUND | StatusCode::NO_CONTENT => Ok(None),
            StatusCode::TOO_MANY_REQUESTS => Err(Error::RateLimited),
            _ => Ok(Some(response.error_for_status()?)),
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};
    use wiremock::{Mock, MockServer, ResponseTemplate, matchers::path};

    use super::*;

    async fn world(textures: Value) -> (MockServer, Players) {
        let server = MockServer::start().await;
        let value = BASE64_STANDARD.encode(json!({ "textures": textures }).to_string());
        for (at, answer) in [
            (
                "/names/knight",
                json!({ "id": "0000000000000000000000000000abcd", "name": "Knight" }),
            ),
            (
                "/profiles/0000000000000000000000000000abcd",
                json!({ "id": "0000000000000000000000000000abcd", "properties": [{ "name": "textures", "value": value }] }),
            ),
        ] {
            Mock::given(path(at))
                .respond_with(ResponseTemplate::new(200).set_body_json(answer))
                .mount(&server)
                .await;
        }
        Mock::given(path("/textures/12ef"))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(b"image"))
            .mount(&server)
            .await;
        let mut players = Players::new().unwrap();
        players.names = format!("{}/names", server.uri());
        players.profiles = format!("{}/profiles", server.uri());
        players.textures = format!("{}/textures", server.uri());
        (server, players)
    }

    #[tokio::test]
    async fn finds_what_a_player_wears() {
        let skin = json!({ "SKIN": {
            "url": "http://elsewhere.example/texture/12ef",
            "metadata": { "model": "slim" },
        } });
        let (_server, players) = world(skin).await;
        let worn = players.skin(" knight ").await.unwrap();
        assert_eq!(
            worn,
            WornSkin {
                name: "Knight".into(),
                arms: Arms::Slim,
                png: BASE64_STANDARD.encode("image"),
            }
        );
    }

    #[tokio::test]
    async fn explains_why_there_is_no_skin() {
        let (_server, players) = world(json!({})).await;
        for (name, reason) in [
            ("knight", "standard skins"),
            ("nobody", "no Minecraft: Java Edition player"),
            ("../knight", "only have letters"),
            ("", "only have letters"),
        ] {
            let error = players.skin(name).await.unwrap_err().to_string();
            assert!(error.contains(reason), "{name}: {error}");
        }
    }

    #[tokio::test]
    async fn finds_a_players_cape() {
        let cape = json!({ "CAPE": { "url": "http://elsewhere.example/texture/12ef" } });
        let (_server, players) = world(cape).await;
        let worn = players.cape("knight").await.unwrap();
        assert_eq!(worn.png, BASE64_STANDARD.encode("image"));

        let (_server, players) = world(json!({})).await;
        let error = players.cape("knight").await.unwrap_err().to_string();
        assert!(error.contains("isn't wearing a cape"), "{error}");
    }

    #[tokio::test]
    async fn refuses_a_strange_file_name() {
        let skin = json!({ "SKIN": { "url": "http://textures.minecraft.net/texture/a?b" } });
        let (_server, players) = world(skin).await;
        assert!(players.skin("knight").await.is_err());
    }

    /// Talks to the real services. Run with `cargo test -- --ignored live`.
    #[tokio::test]
    #[ignore = "needs the internet"]
    async fn live_finds_a_real_players_skin() {
        let worn = Players::new().unwrap().skin("JEB_").await.unwrap();
        assert_eq!(worn.name, "jeb_");
        let image = BASE64_STANDARD.decode(&worn.png).unwrap();
        assert!(image.starts_with(b"\x89PNG"));
        println!("{} wears a {:?} skin", worn.name, worn.arms);
    }
}
