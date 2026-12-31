//! From a sign-in with Microsoft to Minecraft: Microsoft gives a token for Xbox
//! Live, Xbox Live one for Minecraft's services, and those one to play with.

use std::time::{Duration, SystemTime};

use reqwest::{
    Client, RequestBuilder, Response, StatusCode,
    multipart::{Form, Part},
};
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Value, json};
use uuid::Uuid;

use super::browser::Answer;
use crate::{Arms, Error, Result};

/// Packyard, as registered with Microsoft and approved by Mojang. It isn't a secret.
pub const CLIENT: &str = "4116cea5-2f20-4bce-beee-06aa88e6fc77";
/// Only what playing needs, and to stay signed in.
pub const SCOPE: &str = "XboxLive.signin offline_access";

pub struct Service {
    http: Client,
    pub sign_in_page: String,
    tokens: String,
    xbox: String,
    xsts: String,
    minecraft: String,
}

/// Something that the player has to solve, or anything else.
#[derive(Debug)]
pub enum Failure {
    SignInAgain,
    NotOwned,
    Other(Error),
}

impl From<Error> for Failure {
    fn from(error: Error) -> Self {
        Self::Other(error)
    }
}

impl From<reqwest::Error> for Failure {
    fn from(error: reqwest::Error) -> Self {
        Self::Other(error.into())
    }
}

impl From<Failure> for Error {
    fn from(failure: Failure) -> Self {
        match failure {
            Failure::SignInAgain => Self::msg("Sign in to this account again"),
            Failure::NotOwned => Self::msg(
                "This Microsoft account doesn't own Minecraft: Java Edition. Did you buy it with another account?",
            ),
            Failure::Other(error) => error,
        }
    }
}

type Outcome<T> = std::result::Result<T, Failure>;

/// Microsoft's own tokens.
#[derive(Deserialize)]
pub struct Tokens {
    access_token: String,
    pub refresh_token: String,
}

pub struct SignedIn {
    pub refresh_token: String,
    pub access_token: String,
    pub ends: SystemTime,
    pub profile: Profile,
}

#[derive(Debug, Deserialize)]
pub struct Profile {
    pub id: Uuid,
    pub name: String,
    #[serde(default)]
    skins: Vec<ProfileSkin>,
    #[serde(default)]
    pub capes: Vec<ProfileCape>,
}

#[derive(Debug, Deserialize)]
pub struct ProfileCape {
    pub id: Uuid,
    pub state: String,
    pub url: String,
    #[serde(default)]
    pub alias: String,
}

#[derive(Debug, Deserialize)]
pub struct ProfileSkin {
    state: String,
    pub url: String,
    #[serde(default)]
    variant: String,
}

impl Profile {
    /// The skin they wear.
    pub fn skin(&self) -> Option<&ProfileSkin> {
        self.skins.iter().find(|skin| skin.state == "ACTIVE")
    }
}

impl ProfileSkin {
    pub fn arms(&self) -> Arms {
        if self.variant.eq_ignore_ascii_case("slim") {
            Arms::Slim
        } else {
            Arms::Classic
        }
    }
}

#[derive(Deserialize)]
struct XboxToken {
    #[serde(rename = "Token")]
    token: String,
    #[serde(rename = "DisplayClaims")]
    claims: Claims,
}

#[derive(Deserialize)]
struct Claims {
    xui: Vec<Claim>,
}

#[derive(Deserialize)]
struct Claim {
    /// Goes along with the token.
    uhs: String,
}

#[derive(Deserialize)]
struct MinecraftToken {
    access_token: String,
    /// In seconds.
    expires_in: u64,
}

#[derive(Deserialize)]
struct Owned {
    #[serde(default)]
    items: Vec<OwnedItem>,
}

#[derive(Deserialize)]
struct OwnedItem {
    name: String,
}

async fn json<T: DeserializeOwned>(response: Response) -> Result<T> {
    serde_json::from_slice(&response.bytes().await?).map_err(Error::BadReply)
}

fn check(response: Response) -> Result<Response> {
    match response.status() {
        StatusCode::TOO_MANY_REQUESTS => Err(Error::RateLimited),
        _ => Ok(response.error_for_status()?),
    }
}

/// What Xbox Live's codes mean for the player.
fn refused(code: u64) -> Error {
    Error::msg(match code {
        2148916227 => "Xbox has banned this account.",
        2148916229 | 2148916238 => {
            "This is a child's account. A parent has to add it to their family on account.microsoft.com/family, and allow it to play online."
        }
        2148916233 => {
            "This Microsoft account has no Xbox profile, so it can't own Minecraft. Did you buy it with another account?"
        }
        2148916234 => "Accept Xbox's terms first: sign in on xbox.com with this account.",
        2148916235 => "Xbox Live isn't available in your country.",
        2148916236 | 2148916237 => {
            "This account has to prove its age first: sign in on xbox.com with this account."
        }
        _ => return Error::msg(format!("Xbox Live refused this account (code {code})")),
    })
}

impl Service {
    pub fn new() -> Result<Self> {
        // Only personal accounts can own Minecraft, which are the "consumers".
        let microsoft = "https://login.microsoftonline.com/consumers/oauth2/v2.0";
        Ok(Self {
            http: Client::builder()
                .user_agent(concat!("Packyard/", env!("CARGO_PKG_VERSION")))
                .timeout(Duration::from_secs(30))
                // A token must never follow to another address.
                .redirect(reqwest::redirect::Policy::none())
                .build()?,
            sign_in_page: format!("{microsoft}/authorize"),
            tokens: format!("{microsoft}/token"),
            xbox: "https://user.auth.xboxlive.com/user/authenticate".into(),
            xsts: "https://xsts.auth.xboxlive.com/xsts/authorize".into(),
            minecraft: "https://api.minecraftservices.com".into(),
        })
    }

    #[cfg(test)]
    pub fn on(server: &str) -> Self {
        Self {
            sign_in_page: format!("{server}/authorize"),
            tokens: format!("{server}/token"),
            xbox: format!("{server}/xbox"),
            xsts: format!("{server}/xsts"),
            minecraft: server.into(),
            ..Self::new().unwrap()
        }
    }

    pub async fn sign_in(&self, answer: &Answer) -> Result<SignedIn> {
        let tokens = self
            .tokens(&[
                ("grant_type", "authorization_code"),
                ("code", &answer.code),
                ("redirect_uri", &answer.redirect),
                ("code_verifier", &answer.verifier),
            ])
            .await?;
        Ok(self.enter(tokens).await?)
    }

    /// New tokens for an account that signed in before.
    pub async fn renew(&self, refresh_token: &str) -> Outcome<Tokens> {
        self.tokens(&[
            ("grant_type", "refresh_token"),
            ("refresh_token", refresh_token),
        ])
        .await
    }

    async fn tokens(&self, about: &[(&str, &str)]) -> Outcome<Tokens> {
        let mut form = vec![("client_id", CLIENT), ("scope", SCOPE)];
        form.extend_from_slice(about);
        let response = self.http.post(&self.tokens).form(&form).send().await?;
        if response.status() == StatusCode::BAD_REQUEST {
            let answer: Value = json(response).await?;
            let error = answer["error"].as_str().unwrap_or_default();
            if ["invalid_grant", "interaction_required"].contains(&error) {
                return Err(Failure::SignInAgain);
            }
            // Its first line. The others are numbers for Microsoft.
            let more = answer["error_description"].as_str().unwrap_or(error);
            let more = more.lines().next().unwrap_or_default();
            return Err(Error::msg(format!("Microsoft couldn't sign you in: {more}")).into());
        }
        Ok(json(check(response)?).await?)
    }

    /// Goes from Microsoft's tokens to Minecraft, if the account owns it.
    pub async fn enter(&self, tokens: Tokens) -> Outcome<SignedIn> {
        let ticket = format!("d={}", tokens.access_token);
        let user = self.http.post(&self.xbox).json(&json!({
            "Properties": {
                "AuthMethod": "RPS",
                "SiteName": "user.auth.xboxlive.com",
                "RpsTicket": ticket,
            },
            "RelyingParty": "http://auth.xboxlive.com",
            "TokenType": "JWT",
        }));
        let user = self.xbox_token(user).await?;
        let services = self.http.post(&self.xsts).json(&json!({
            "Properties": { "SandboxId": "RETAIL", "UserTokens": [user.token] },
            "RelyingParty": "rp://api.minecraftservices.com/",
            "TokenType": "JWT",
        }));
        let services = self.xbox_token(services).await?;
        let user = services.claims.xui.first().map(|claim| &claim.uhs);
        let user = user.ok_or_else(|| Error::msg("Xbox Live gave no user"))?;

        let asked = SystemTime::now();
        let response = self
            .http
            .post(format!("{}/authentication/login_with_xbox", self.minecraft))
            .json(&json!({ "identityToken": format!("XBL3.0 x={user};{}", services.token) }))
            .send()
            .await?;
        if response.status() == StatusCode::FORBIDDEN {
            // It says here if Mojang doesn't know the app's id.
            let answer = response.text().await.unwrap_or_default();
            let answer: String = answer.chars().take(400).collect();
            return Err(Error::detailed(
                "Minecraft doesn't accept a sign-in from Packyard right now. Try again later.",
                &format!("403 from login_with_xbox: {answer}"),
            )
            .into());
        }
        let minecraft: MinecraftToken = json(check(response)?).await?;
        Ok(SignedIn {
            profile: self.profile(&minecraft.access_token).await?,
            refresh_token: tokens.refresh_token,
            access_token: minecraft.access_token,
            ends: asked + Duration::from_secs(minecraft.expires_in),
        })
    }

    async fn xbox_token(&self, request: RequestBuilder) -> Result<XboxToken> {
        let request = request.header("x-xbl-contract-version", "1");
        let response = request.send().await?;
        if response.status() == StatusCode::UNAUTHORIZED {
            let answer: Value = json(response).await.unwrap_or_default();
            return Err(refused(answer["XErr"].as_u64().unwrap_or_default()));
        }
        json(check(response)?).await
    }

    /// Who the account is in Minecraft. Only for an account that owns the game, by
    /// buying it or with Game Pass. Having a profile isn't enough: it stays when a
    /// Game Pass ends.
    async fn profile(&self, access_token: &str) -> Outcome<Profile> {
        let get = |path: &str| {
            let request = self.http.get(format!("{}/{path}", self.minecraft));
            request.bearer_auth(access_token).send()
        };
        let license = format!("entitlements/license?requestId={}", Uuid::new_v4());
        let owned: Owned = json(check(get(&license).await?)?).await?;
        let game =
            |item: &OwnedItem| ["game_minecraft", "product_minecraft"].contains(&&*item.name);
        if !owned.items.iter().any(game) {
            return Err(Failure::NotOwned);
        }
        let response = get("minecraft/profile").await?;
        if response.status() == StatusCode::NOT_FOUND {
            return Err(Error::msg(
                "This account has no Minecraft name yet. Choose one on minecraft.net, and then sign in again.",
            )
            .into());
        }
        Ok(json(check(response)?).await?)
    }

    /// What the account looks like now.
    pub async fn look(&self, access_token: &str) -> Result<Profile> {
        let get = self.http.get(self.at("minecraft/profile"));
        change(get, access_token).await
    }

    /// Gives the account another skin, and says what it looks like then.
    pub async fn wear_skin(&self, access_token: &str, png: Vec<u8>, arms: Arms) -> Result<Profile> {
        let variant = match arms {
            Arms::Classic => "classic",
            Arms::Slim => "slim",
        };
        let file = Part::bytes(png)
            .file_name("skin.png")
            .mime_str("image/png")?;
        let form = Form::new().text("variant", variant).part("file", file);
        let post = self.http.post(self.at("minecraft/profile/skins"));
        change(post.multipart(form), access_token).await
    }

    /// Wears a cape that the account owns, or none.
    pub async fn wear_cape(&self, access_token: &str, cape: Option<Uuid>) -> Result<Profile> {
        let at = self.at("minecraft/profile/capes/active");
        let request = match cape {
            Some(id) => self.http.put(at).json(&json!({ "capeId": id })),
            None => self.http.delete(at),
        };
        change(request, access_token).await
    }

    fn at(&self, path: &str) -> String {
        format!("{}/{path}", self.minecraft)
    }
}

async fn change(request: RequestBuilder, access_token: &str) -> Result<Profile> {
    let response = request.bearer_auth(access_token).send().await?;
    let status = response.status();
    if status.is_client_error() && status != StatusCode::TOO_MANY_REQUESTS {
        let answer: Value = json(response).await.unwrap_or_default();
        let why = answer["errorMessage"].as_str().unwrap_or("no reason given");
        return Err(Error::detailed(
            "Minecraft didn't accept this for your account. Try again later.",
            &format!("{status}: {why}"),
        ));
    }
    json(check(response)?).await
}
