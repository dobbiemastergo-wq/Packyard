//! The Microsoft accounts that the player signed in with.
//!
//! Signing in happens on Microsoft's own page in the browser, see `browser.rs`.
//! What is kept from it is one token for each account, which only this Windows user
//! can read, see `secret.rs`. Whoever needs to act for an account asks for a
//! [`Session`], which renews by itself.

mod browser;
mod secret;
mod service;

use std::{
    collections::HashMap,
    fs, io,
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard, PoisonError},
    time::{Duration, SystemTime},
};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{Arms, Error, Players, Result, WornSkin, friends::replace, skins::read_png};
pub use browser::Attempt;
use service::{Failure, Profile, Service, SignedIn};

/// The file with the accounts, in the data folder.
pub const ACCOUNTS: &str = "accounts.json";
/// A session that ends sooner than this is renewed first.
const MARGIN: Duration = Duration::from_secs(10 * 60);

/// Why an account can't be used until the player does something about it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Problem {
    /// The player has to sign in again.
    SignIn,
    /// The account doesn't own Minecraft: Java Edition any more.
    NotOwned,
}

/// What may be shown of an account. It has no tokens in it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Account {
    /// The player's id. It stays the same when they change their name.
    pub id: Uuid,
    pub name: String,
    pub arms: Arms,
    /// The image of the skin they wear, as base64, if there is one.
    pub skin: Option<String>,
    /// Where that image is on Mojang's server, to know whether it is still the one.
    #[serde(default)]
    pub skin_at: Option<String>,
    /// The capes that the account owns.
    #[serde(default)]
    pub capes: Vec<Cape>,
    pub problem: Option<Problem>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cape {
    pub id: Uuid,
    /// Such as `Migrator`.
    pub name: String,
    /// The image as base64, if it could be loaded.
    pub image: Option<String>,
    /// Only one can be worn.
    pub worn: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct AccountList {
    pub accounts: Vec<Account>,
    /// The account that is in use. There is one whenever there are accounts.
    pub current: Option<Uuid>,
}

/// What Minecraft and Mojang's services need to act for an account. Never give
/// this to the window, and never write it to a file or a log.
#[derive(Clone)]
pub struct Session {
    pub id: Uuid,
    pub name: String,
    pub access_token: String,
    /// Without internet there is no token, and the game can't join servers.
    pub offline: bool,
    ends: SystemTime,
}

impl Session {
    /// For what doesn't sign in: tests, and test starts.
    pub(crate) fn stand_in(name: &str, access_token: &str) -> Self {
        Self {
            id: Uuid::nil(),
            name: name.into(),
            access_token: access_token.into(),
            offline: false,
            ends: SystemTime::now(),
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
struct Saved {
    #[serde(flatten)]
    account: Account,
    /// Microsoft's token, locked by `secret.rs`.
    token: String,
}

/// What the file holds.
#[derive(Default, Serialize, Deserialize)]
struct Everything {
    current: Option<Uuid>,
    accounts: Vec<Saved>,
}

impl Everything {
    fn list(&self) -> AccountList {
        AccountList {
            accounts: self.accounts.iter().map(|a| a.account.clone()).collect(),
            current: self.current,
        }
    }

    fn find(&mut self, id: Uuid) -> Option<&mut Saved> {
        self.accounts.iter_mut().find(|a| a.account.id == id)
    }
}

pub struct Accounts {
    /// Locked while the file is read or changed, which is always short.
    file: Mutex<PathBuf>,
    service: Service,
    players: Players,
    sessions: Mutex<HashMap<Uuid, Session>>,
    /// Locked while a session renews. Microsoft gives a new token each time, so
    /// two at once could leave the oldest one in the file.
    renewing: tokio::sync::Mutex<()>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn unknown() -> Error {
    Error::msg("You are signed out of this account")
}

impl Accounts {
    pub fn at(file: PathBuf) -> Result<Self> {
        Ok(Self {
            file: Mutex::new(file),
            service: Service::new()?,
            players: Players::new()?,
            sessions: Mutex::default(),
            renewing: tokio::sync::Mutex::default(),
        })
    }

    pub fn list(&self) -> Result<AccountList> {
        Ok(read(&lock(&self.file))?.list())
    }

    /// Starts signing in. Open the attempt's address in the browser, wait for its
    /// answer, and give that to [`Accounts::finish`].
    pub async fn begin(&self) -> Result<Attempt> {
        Attempt::start(&self.service.sign_in_page).await
    }

    /// Adds the account that signed in, or renews it, and uses it from now on.
    pub async fn finish(&self, answer: browser::Answer) -> Result<AccountList> {
        let signed_in = self.service.sign_in(&answer).await?;
        let account = self.describe(&signed_in.profile, None).await;
        let id = account.id;
        let saved = Saved {
            account,
            token: secret::lock(&signed_in.refresh_token)?,
        };
        let _turn = self.renewing.lock().await;
        let list = self.change(|all| {
            match all.find(id) {
                Some(old) => *old = saved,
                None => all.accounts.push(saved),
            }
            all.current = Some(id);
        })?;
        self.remember(&signed_in);
        Ok(list)
    }

    /// Uses another account from now on.
    pub fn choose(&self, id: Uuid) -> Result<AccountList> {
        self.change(|all| {
            if all.find(id).is_some() {
                all.current = Some(id);
            }
        })
    }

    /// Forgets an account and everything that was kept for it.
    pub fn sign_out(&self, id: Uuid) -> Result<AccountList> {
        let list = self.change(|all| {
            all.accounts.retain(|a| a.account.id != id);
            if all.current == Some(id) {
                all.current = all.accounts.first().map(|a| a.account.id);
            }
        })?;
        lock(&self.sessions).remove(&id);
        Ok(list)
    }

    /// Something to act for this account with, which is valid for a while. Needs
    /// the internet when the last one has ended, and then also checks again that
    /// the account owns the game.
    pub async fn session(&self, id: Uuid) -> Result<Session> {
        let _turn = self.renewing.lock().await;
        if let Some(session) = lock(&self.sessions).get(&id)
            && session.ends > SystemTime::now() + MARGIN
        {
            return Ok(session.clone());
        }
        let saved = read(&lock(&self.file))?.find(id).cloned();
        let saved = saved.ok_or_else(unknown)?;
        let Ok(token) = secret::unlock(&saved.token) else {
            // The file comes from another PC or another Windows user.
            return Err(self.fail(id, Problem::SignIn));
        };

        let tokens = match self.service.renew(&token).await {
            Ok(tokens) => tokens,
            Err(Failure::SignInAgain) => return Err(self.fail(id, Problem::SignIn)),
            Err(failure) => return Err(failure.into()),
        };
        // Right away, because the old one may not work any more.
        let token = secret::lock(&tokens.refresh_token)?;
        self.change(|all| {
            if let Some(saved) = all.find(id) {
                saved.token = token;
            }
        })?;
        let signed_in = match self.service.enter(tokens).await {
            Ok(signed_in) if signed_in.profile.id == id => signed_in,
            Ok(_) => return Err(self.fail(id, Problem::SignIn)),
            Err(Failure::NotOwned) => return Err(self.fail(id, Problem::NotOwned)),
            Err(failure) => return Err(failure.into()),
        };

        self.renew_account(&signed_in.profile, Some(&saved.account))
            .await?;
        Ok(self.remember(&signed_in))
    }

    /// Keeps what an account looks like now.
    async fn renew_account(
        &self,
        profile: &Profile,
        before: Option<&Account>,
    ) -> Result<AccountList> {
        let account = self.describe(profile, before).await;
        let mut here = false;
        let list = self.change(|all| {
            if let Some(saved) = all.find(profile.id) {
                saved.account = account;
                here = true;
            }
        })?;
        // The player can sign out meanwhile.
        if here { Ok(list) } else { Err(unknown()) }
    }

    /// The skin and capes as they are now. They can be changed elsewhere too.
    pub async fn look(&self, id: Uuid) -> Result<AccountList> {
        let session = self.session(id).await?;
        let profile = self.service.look(&session.access_token).await?;
        self.changed(id, &profile, None).await
    }

    /// The skin that the account wears at this moment, to keep it before it is
    /// replaced. Fails if it can't be loaded, sooner than giving an older one.
    pub async fn worn_skin(&self, id: Uuid) -> Result<Option<WornSkin>> {
        let session = self.session(id).await?;
        let profile = self.service.look(&session.access_token).await?;
        let Some(worn) = profile.skin() else {
            return Ok(None);
        };
        let known = self.list()?.accounts.into_iter().find(|a| a.id == id);
        let known = known.filter(|a| a.skin_at.as_ref() == Some(&worn.url));
        let png = match known.and_then(|account| account.skin) {
            Some(png) => png,
            None => self.players.image(&worn.url).await?,
        };
        Ok(Some(WornSkin {
            arms: worn.arms(),
            name: profile.name,
            png,
        }))
    }

    /// Puts this image, as base64, on the account as its skin.
    pub async fn wear_skin(&self, id: Uuid, png: &str, arms: Arms) -> Result<AccountList> {
        let image = read_png(png)?;
        let session = self.session(id).await?;
        let token = &session.access_token;
        let profile = self.service.wear_skin(token, image, arms).await?;
        self.changed(id, &profile, Some(png)).await
    }

    /// Wears one of the account's own capes, or none.
    pub async fn wear_cape(&self, id: Uuid, cape: Option<Uuid>) -> Result<AccountList> {
        let session = self.session(id).await?;
        let profile = self.service.wear_cape(&session.access_token, cape).await?;
        self.changed(id, &profile, None).await
    }

    async fn changed(
        &self,
        id: Uuid,
        profile: &Profile,
        skin: Option<&str>,
    ) -> Result<AccountList> {
        if profile.id != id {
            return Err(unknown());
        }
        let mut before = self.list()?.accounts.into_iter().find(|a| a.id == id);
        // A new image can take a moment to appear on Mojang's server.
        if let (Some(before), Some(skin)) = (&mut before, skin) {
            before.skin = Some(skin.to_owned());
            before.skin_at = profile.skin().map(|worn| worn.url.clone());
        }
        self.renew_account(profile, before.as_ref()).await
    }

    /// Who plays the game now. Without internet, or while the sign-in services are
    /// down, that still works for an account that signed in before and owned the game
    /// then, like in the official launcher.
    pub async fn player(&self, id: Uuid) -> Result<Session> {
        let error = match self.session(id).await {
            Ok(session) => return Ok(session),
            Err(error) => error,
        };
        let saved = read(&lock(&self.file))?.find(id).cloned();
        match saved {
            Some(Saved { account, .. }) if error.is_down() && account.problem.is_none() => {
                Ok(Session {
                    id,
                    name: account.name,
                    // What the game takes for nobody.
                    access_token: "0".into(),
                    offline: true,
                    ends: SystemTime::now(),
                })
            }
            _ => Err(error),
        }
    }

    fn remember(&self, signed_in: &SignedIn) -> Session {
        let session = Session {
            id: signed_in.profile.id,
            name: signed_in.profile.name.clone(),
            access_token: signed_in.access_token.clone(),
            offline: false,
            ends: signed_in.ends,
        };
        lock(&self.sessions).insert(session.id, session.clone());
        session
    }

    /// Marks what is wrong with an account, and gives the error that says so.
    fn fail(&self, id: Uuid, problem: Problem) -> Error {
        let marked = self.change(|all| {
            if let Some(saved) = all.find(id) {
                saved.account.problem = Some(problem);
            }
        });
        match (marked, problem) {
            (Err(error), _) => error,
            (_, Problem::SignIn) => Failure::SignInAgain.into(),
            (_, Problem::NotOwned) => Failure::NotOwned.into(),
        }
    }

    /// An account without its picture is better than none, so a skin that can't be
    /// loaded leaves the one there was.
    async fn describe(&self, profile: &Profile, before: Option<&Account>) -> Account {
        let worn = profile.skin();
        let (skin, skin_at) = match worn {
            Some(worn) => {
                let old = before.map(|b| (b.skin.clone(), b.skin_at.clone()));
                let old = old.unwrap_or_default();
                if old.0.is_some() && old.1.as_ref() == Some(&worn.url) {
                    old
                } else {
                    match self.players.image(&worn.url).await {
                        Ok(image) => (Some(image), Some(worn.url.clone())),
                        Err(_) => old,
                    }
                }
            }
            None => (None, None),
        };
        let mut capes = Vec::new();
        for cape in &profile.capes {
            // The picture of a cape never changes.
            let known = before.and_then(|b| b.capes.iter().find(|c| c.id == cape.id));
            let image = match known.and_then(|cape| cape.image.clone()) {
                Some(image) => Some(image),
                None => self.players.image(&cape.url).await.ok(),
            };
            capes.push(Cape {
                id: cape.id,
                name: cape.alias.clone(),
                image,
                worn: cape.state == "ACTIVE",
            });
        }
        Account {
            id: profile.id,
            name: profile.name.clone(),
            arms: worn.map_or(Arms::Classic, |worn| worn.arms()),
            skin,
            skin_at,
            capes,
            problem: None,
        }
    }

    fn change(&self, action: impl FnOnce(&mut Everything)) -> Result<AccountList> {
        let file = lock(&self.file);
        let mut all = read(&file)?;
        action(&mut all);
        if let Some(folder) = file.parent() {
            fs::create_dir_all(folder)?;
        }
        replace(&file, &serde_json::to_vec_pretty(&all)?)?;
        Ok(all.list())
    }
}

/// Signs out of everything, for when Packyard is uninstalled. The folder may still
/// have its old name.
pub fn forget_accounts(home: &Path) {
    for folder in [home.join("Packyard"), home.join("Modwright")] {
        let _ = fs::remove_file(folder.join(ACCOUNTS));
    }
}

/// A damaged file counts as no accounts, because signing in again mends that.
fn read(file: &Path) -> Result<Everything> {
    match fs::read(file) {
        Ok(text) => Ok(serde_json::from_slice(&text).unwrap_or_default()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Everything::default()),
        Err(e) => Err(e.into()),
    }
}

// The secrets are only kept on Windows, where the app runs.
#[cfg(all(test, windows))]
mod tests;
