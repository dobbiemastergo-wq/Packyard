use serde_json::{Value, json};
use tempfile::TempDir;
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{body_partial_json, body_string_contains, header, method, path},
};

use super::*;

const ANN: &str = "0000000000000000000000000000000a";
const BOB: &str = "0000000000000000000000000000000b";

struct World {
    server: MockServer,
    folder: TempDir,
    accounts: Accounts,
}

fn id(text: &str) -> Uuid {
    text.parse().unwrap()
}

fn answer() -> browser::Answer {
    browser::Answer {
        code: "code".into(),
        redirect: "http://localhost:1".into(),
        verifier: "verifier".into(),
    }
}

impl World {
    async fn new() -> Self {
        let server = MockServer::start().await;
        let folder = tempfile::tempdir().unwrap();
        let world = Self {
            accounts: open(&server, &folder),
            server,
            folder,
        };
        world.is(ANN, "Ann").await;
        world
    }

    /// Whoever signs in from now on is this player.
    async fn is(&self, id: &str, name: &str) {
        self.server.reset().await;
        self.on("/token", 200, tokens("first")).await;
        let xbox = json!({ "Token": "xbox", "DisplayClaims": { "xui": [{ "uhs": "me" }] } });
        Mock::given(path("/xbox"))
            .and(body_partial_json(
                json!({ "Properties": { "RpsTicket": "d=microsoft" } }),
            ))
            .respond_with(ResponseTemplate::new(200).set_body_json(&xbox))
            .mount(&self.server)
            .await;
        self.on("/xsts", 200, xbox).await;
        Mock::given(path("/authentication/login_with_xbox"))
            .and(body_partial_json(
                json!({ "identityToken": "XBL3.0 x=me;xbox" }),
            ))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_json(json!({ "access_token": "play", "expires_in": 86400 })),
            )
            .mount(&self.server)
            .await;
        let items = json!({ "items": [{ "name": "game_minecraft" }] });
        self.on("/entitlements/license", 200, items).await;
        let skins = json!([
            { "state": "INACTIVE", "url": "http://textures.minecraft.net/texture/0ld" },
            { "state": "ACTIVE", "url": "http://textures.minecraft.net/texture/12ef", "variant": "SLIM" },
        ]);
        Mock::given(path("/minecraft/profile"))
            .and(header("authorization", "Bearer play"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_json(json!({ "id": id, "name": name, "skins": skins })),
            )
            .mount(&self.server)
            .await;
        Mock::given(path("/textures/12ef"))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(b"image"))
            .mount(&self.server)
            .await;
    }

    /// Goes before what the service said there until now.
    async fn on(&self, at: &str, status: u16, answer: Value) {
        Mock::given(path(at))
            .respond_with(ResponseTemplate::new(status).set_body_json(answer))
            .with_priority(if status == 200 { 5 } else { 1 })
            .mount(&self.server)
            .await;
    }

    async fn sign_in(&self) -> Result<AccountList> {
        self.accounts.finish(answer()).await
    }

    /// Packyard, closed and opened again.
    fn again(&self) -> Accounts {
        open(&self.server, &self.folder)
    }

    fn file(&self) -> String {
        fs::read_to_string(self.folder.path().join("accounts.json")).unwrap()
    }
}

fn open(server: &MockServer, folder: &TempDir) -> Accounts {
    let mut accounts = Accounts::at(folder.path().join("accounts.json")).unwrap();
    accounts.service = Service::on(&server.uri());
    accounts.players = Players::with_textures(format!("{}/textures", server.uri()));
    accounts
}

fn tokens(refresh: &str) -> Value {
    json!({ "access_token": "microsoft", "refresh_token": refresh })
}

#[tokio::test]
async fn signs_in_and_stays_signed_in() {
    let world = World::new().await;
    let list = world.sign_in().await.unwrap();
    assert_eq!(list.current, Some(id(ANN)));
    let ann = &list.accounts[0];
    assert_eq!((ann.name.as_str(), ann.arms), ("Ann", Arms::Slim));
    assert_eq!(ann.skin.as_deref(), Some("aW1hZ2U="));

    let file = world.file();
    for secret in ["first", "play", "microsoft\""] {
        assert!(!file.contains(secret), "{secret} is in {file}");
    }

    // The next time it renews with what was kept, and keeps the newest token.
    let accounts = world.again();
    assert_eq!(accounts.list().unwrap(), list);
    world.is(ANN, "Anna").await;
    Mock::given(method("POST"))
        .and(path("/token"))
        .and(body_string_contains("refresh_token=first"))
        .respond_with(ResponseTemplate::new(200).set_body_json(tokens("second")))
        .with_priority(1)
        .expect(1)
        .mount(&world.server)
        .await;
    let session = accounts.session(id(ANN)).await.unwrap();
    assert_eq!((&*session.name, &*session.access_token), ("Anna", "play"));
    // This one is still good, so it doesn't ask again.
    accounts.session(id(ANN)).await.unwrap();
    assert_eq!(accounts.list().unwrap().accounts[0].name, "Anna");
    let saved = read(&world.folder.path().join("accounts.json")).unwrap();
    assert_eq!(secret::unlock(&saved.accounts[0].token).unwrap(), "second");
}

#[tokio::test]
async fn switches_between_accounts() {
    let world = World::new().await;
    world.sign_in().await.unwrap();
    world.is(BOB, "Bob").await;
    let list = world.sign_in().await.unwrap();
    assert_eq!((list.accounts.len(), list.current), (2, Some(id(BOB))));
    // Signing in again doesn't add it twice.
    assert_eq!(world.sign_in().await.unwrap().accounts.len(), 2);

    let accounts = &world.accounts;
    assert_eq!(accounts.choose(id(ANN)).unwrap().current, Some(id(ANN)));
    let nobody = Uuid::nil();
    assert_eq!(accounts.choose(nobody).unwrap().current, Some(id(ANN)));
    let left = accounts.sign_out(id(ANN)).unwrap();
    assert_eq!((left.accounts.len(), left.current), (1, Some(id(BOB))));
    assert!(!world.file().contains("\"Ann\""));
    assert!(accounts.session(id(ANN)).await.is_err());
    let none = accounts.sign_out(id(BOB)).unwrap();
    assert_eq!(none, AccountList::default());

    let home = world.folder.path();
    let data = home.join("Packyard");
    fs::create_dir(&data).unwrap();
    fs::write(data.join(ACCOUNTS), "[]").unwrap();
    forget_accounts(home);
    assert!(!data.join(ACCOUNTS).exists());
}

#[tokio::test]
async fn refuses_accounts_without_the_game() {
    let world = World::new().await;
    // Also when it still has a profile.
    let nothing = json!({ "items": [] });
    Mock::given(path("/entitlements/license"))
        .respond_with(ResponseTemplate::new(200).set_body_json(nothing))
        .with_priority(1)
        .mount(&world.server)
        .await;
    let error = world.sign_in().await.unwrap_err().to_string();
    assert!(error.contains("doesn't own Minecraft"), "{error}");
    assert_eq!(world.accounts.list().unwrap(), AccountList::default());
}

#[tokio::test]
async fn says_why_it_cant_sign_in() {
    for (at, status, answer, reason) in [
        ("/xsts", 401, json!({ "XErr": 2148916238_u64 }), "A parent"),
        ("/xsts", 401, json!({ "XErr": 2148916233_u64 }), "no Xbox"),
        ("/xsts", 401, json!({ "XErr": 5 }), "code 5"),
        (
            "/authentication/login_with_xbox",
            403,
            json!({ "errorMessage": "Invalid app registration" }),
            "Details: 403 from login_with_xbox: {\"errorMessage\":\"Invalid app",
        ),
        ("/authentication/login_with_xbox", 429, json!({}), "busy"),
        ("/minecraft/profile", 404, json!({}), "no Minecraft name"),
        (
            "/token",
            400,
            json!({ "error": "invalid_client", "error_description": "No app\r\nTrace: 1" }),
            "No app",
        ),
    ] {
        let world = World::new().await;
        world.on(at, status, answer).await;
        let error = world.sign_in().await.unwrap_err().to_string();
        assert!(error.contains(reason), "{error}");
        assert!(!error.contains("Trace"), "{error}");
    }
}

#[tokio::test]
async fn marks_an_account_that_needs_the_player() {
    let world = World::new().await;
    world.sign_in().await.unwrap();
    let accounts = world.again();
    let problem = || accounts.list().unwrap().accounts[0].problem;

    // Being offline or a busy server is no reason to sign in again.
    world.on("/token", 503, json!({})).await;
    assert!(accounts.session(id(ANN)).await.is_err());
    assert_eq!(problem(), None);

    world.is(ANN, "Ann").await;
    world
        .on("/token", 400, json!({ "error": "invalid_grant" }))
        .await;
    assert!(accounts.session(id(ANN)).await.is_err());
    assert_eq!(problem(), Some(Problem::SignIn));

    world.is(ANN, "Ann").await;
    world.sign_in().await.unwrap();
    assert_eq!(problem(), None);
}

#[tokio::test]
async fn a_damaged_file_is_no_accounts() {
    let world = World::new().await;
    let file = world.folder.path().join("accounts.json");
    fs::write(&file, "{ \"accounts\": [").unwrap();
    assert_eq!(world.accounts.list().unwrap(), AccountList::default());
    world.sign_in().await.unwrap();

    // One from another PC: the token can't be read there.
    let mut saved = read(&file).unwrap();
    saved.accounts[0].token = "AAAA".into();
    fs::write(&file, serde_json::to_vec(&saved).unwrap()).unwrap();
    assert!(world.again().session(id(ANN)).await.is_err());
    let list = world.accounts.list().unwrap();
    assert_eq!(list.accounts[0].problem, Some(Problem::SignIn));
}

#[tokio::test]
async fn plays_without_internet_after_signing_in() {
    let w = World::new().await;
    w.sign_in().await.unwrap();
    let player = w.accounts.player(id(ANN)).await.unwrap();
    assert_eq!((&*player.access_token, player.offline), ("play", false));

    // Nothing answers there.
    let mut later = w.again();
    later.service = Service::on("http://127.0.0.1:1");
    let player = later.player(id(ANN)).await.unwrap();
    assert_eq!((&*player.name, player.offline), ("Ann", true));
    assert_eq!(player.access_token, "0");
    assert!(later.player(id(BOB)).await.is_err());

    // The services being down is no reason not to play either.
    w.on("/token", 503, json!({})).await;
    let player = w.again().player(id(ANN)).await.unwrap();
    assert!(player.offline);

    // An account that may not play can't get around that by going offline.
    later.fail(id(ANN), Problem::NotOwned);
    assert!(later.player(id(ANN)).await.is_err());
}

const CAPE: &str = "000000000000000000000000000000c1";

/// The account's profile with a cape, worn or not.
#[tokio::test]
async fn gives_the_skin_that_is_worn_now() {
    let w = World::new().await;
    w.sign_in().await.unwrap();
    let wears = async |file: &str| {
        w.server.reset().await;
        let url = format!("http://textures.minecraft.net/texture/{file}");
        let skin = json!({ "state": "ACTIVE", "url": url, "variant": "SLIM" });
        let profile = json!({ "id": ANN, "name": "Ann", "skins": [skin] });
        w.on("/minecraft/profile/skins", 200, profile.clone()).await;
        w.on("/minecraft/profile", 200, profile).await;
        Mock::given(path("/textures/12ef"))
            .respond_with(ResponseTemplate::new(200).set_body_string("elsewhere"))
            .mount(&w.server)
            .await;
    };
    let encode = |image: &[u8]| base64::Engine::encode(&base64::prelude::BASE64_STANDARD, image);
    let png = encode(b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR\0\0\0\x40\0\0\0\x40");

    // Mojang's server doesn't have the image yet, but it is the one that was sent.
    wears("aa").await;
    let worn = w.accounts.wear_skin(id(ANN), &png, Arms::Slim).await;
    assert_eq!(worn.unwrap().accounts[0].skin.as_deref(), Some(&*png));
    let now = w.accounts.worn_skin(id(ANN)).await.unwrap().unwrap();
    assert_eq!((now.png, now.arms), (png, Arms::Slim));

    // Changed elsewhere since.
    wears("12ef").await;
    let now = w.accounts.worn_skin(id(ANN)).await.unwrap().unwrap();
    assert_eq!(now.png, encode(b"elsewhere"));
    wears("bb").await;
    let missing = w.accounts.worn_skin(id(ANN)).await;
    assert!(missing.is_err(), "an older one isn't given instead");
}

fn with_cape(state: &str) -> Value {
    json!({
        "id": ANN, "name": "Ann",
        "skins": [{ "state": "ACTIVE", "url": "http://textures.minecraft.net/texture/404", "variant": "CLASSIC" }],
        "capes": [{ "id": CAPE, "state": state, "url": "http://textures.minecraft.net/texture/12ef", "alias": "Migrator" }],
    })
}

#[tokio::test]
async fn wears_skins_and_capes() {
    let w = World::new().await;
    w.sign_in().await.unwrap();
    let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR\0\0\0\x40\0\0\0\x40".to_vec();
    png.extend(b"pixels");
    let png = base64::Engine::encode(&base64::prelude::BASE64_STANDARD, png);

    Mock::given(method("POST"))
        .and(path("/minecraft/profile/skins"))
        .and(header("authorization", "Bearer play"))
        .and(|request: &wiremock::Request| {
            let body = String::from_utf8_lossy(&request.body);
            let wanted = [
                "name=\"variant\"",
                "\r\n\r\nslim\r\n",
                "filename=\"skin.png\"",
                "pixels",
            ];
            wanted.iter().all(|part| body.contains(part))
        })
        .respond_with(ResponseTemplate::new(200).set_body_json(with_cape("INACTIVE")))
        .expect(1)
        .mount(&w.server)
        .await;
    let ann = |list: AccountList| list.accounts[0].clone();
    let worn = ann(w
        .accounts
        .wear_skin(id(ANN), &png, Arms::Slim)
        .await
        .unwrap());
    // Its image isn't on Mojang's server yet, so it is the one that was sent.
    assert_eq!(worn.skin.as_deref(), Some(&*png));
    assert_eq!(
        (&*worn.capes[0].name, worn.capes[0].worn),
        ("Migrator", false)
    );
    assert!(worn.capes[0].image.is_some());
    let wrong = w.accounts.wear_skin(id(ANN), "bm8=", Arms::Slim).await;
    assert!(wrong.is_err(), "only a real skin is sent");

    let active = "/minecraft/profile/capes/active";
    Mock::given(method("PUT"))
        .and(path(active))
        .and(body_partial_json(json!({ "capeId": id(CAPE) })))
        .respond_with(ResponseTemplate::new(200).set_body_json(with_cape("ACTIVE")))
        .mount(&w.server)
        .await;
    Mock::given(method("DELETE"))
        .and(path(active))
        .respond_with(ResponseTemplate::new(200).set_body_json(with_cape("INACTIVE")))
        .mount(&w.server)
        .await;
    let on = w.accounts.wear_cape(id(ANN), Some(id(CAPE))).await.unwrap();
    assert!(ann(on).capes[0].worn);
    assert!(ann(w.again().list().unwrap()).capes[0].worn, "it is kept");
    let off = w.accounts.wear_cape(id(ANN), None).await.unwrap();
    assert!(!ann(off).capes[0].worn);

    // A cape that the account doesn't own.
    w.server.reset().await;
    let answer = json!({ "errorMessage": "profile does not own cape" });
    w.on(active, 400, answer).await;
    let refused = w.accounts.wear_cape(id(ANN), Some(id(BOB))).await;
    let refused = refused.unwrap_err().to_string();
    assert!(refused.contains("does not own cape"), "{refused}");
}
