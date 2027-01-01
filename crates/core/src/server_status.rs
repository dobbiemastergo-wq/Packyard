//! Asks a server who is on it, the way the game does for its list of servers. A
//! server answers that without an account.

use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::Value;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
};

use crate::{
    Address,
    join::{DEFAULT_PORT, look_up},
};

const TIME: Duration = Duration::from_secs(8);
const PING_TIME: Duration = Duration::from_secs(2);
/// The longest text the game accepts, with up to four bytes for each letter.
const MAX_ANSWER: usize = 4 * 32767;
const MAX_ICON: usize = 100_000;
const MAX_TEXT: usize = 60;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ServerStatus {
    /// Nothing if the server keeps it to itself.
    pub players: Option<u64>,
    pub max_players: Option<u64>,
    /// Some of those who are on it.
    pub names: Vec<String>,
    /// In the server's own words, such as `Paper 1.21.1`.
    pub version: Option<String>,
    /// In milliseconds.
    pub ping: u64,
    /// A PNG image as Base64.
    pub icon: Option<String>,
    /// The message of the day as the server sends it: text with `§` codes, or the
    /// game's own way of writing colored text.
    pub description: Option<Value>,
}

/// Returns nothing if the server is off or doesn't answer.
pub async fn server_status(address: &Address) -> Option<ServerStatus> {
    tokio::time::timeout(TIME, ask(address)).await.ok()?
}

async fn ask(address: &Address) -> Option<ServerStatus> {
    let found = if address.port == DEFAULT_PORT {
        look_up(&address.host).await
    } else {
        None
    };
    let at = found.as_ref().unwrap_or(address);
    let mut server = TcpStream::connect((at.host.as_str(), at.port)).await.ok()?;
    server.set_nodelay(true).ok()?;

    let host = address.host.as_bytes();
    let mut hello = vec![0];
    // No version in particular.
    hello.extend(number(-1));
    hello.extend(number(i32::try_from(host.len()).ok()?));
    hello.extend(host);
    hello.extend(address.port.to_be_bytes());
    // To ask something, not to play.
    hello.push(1);
    let sent = Instant::now();
    let both = [packet(&hello), packet(&[0])].concat();
    server.write_all(&both).await.ok()?;
    let answer = read_packet(&mut server).await?;
    let mut status = read_status(answer.strip_prefix(&[0])?)?;
    status.ping = millis(sent);

    // The first answer also has the time it took to make it.
    let sent = Instant::now();
    let ping = [&[1][..], &[7; 8]].concat();
    let echo = async {
        server.write_all(&packet(&ping)).await.ok()?;
        read_packet(&mut server).await
    };
    // Some servers leave it at that first answer.
    let echo = tokio::time::timeout(PING_TIME, echo).await;
    if echo.is_ok_and(|answer| answer.is_some_and(|a| a == ping)) {
        status.ping = millis(sent);
    }
    Some(status)
}

fn millis(since: Instant) -> u64 {
    u64::try_from(since.elapsed().as_millis())
        .unwrap_or(u64::MAX)
        .max(1)
}

fn packet(data: &[u8]) -> Vec<u8> {
    [&number(data.len() as i32), data].concat()
}

/// Seven bits in each byte, the smallest first.
fn number(value: i32) -> Vec<u8> {
    let mut left = value as u32;
    let mut bytes = Vec::new();
    while left > 0x7F {
        bytes.push(left as u8 | 0x80);
        left >>= 7;
    }
    bytes.push(left as u8);
    bytes
}

async fn read_packet(server: &mut TcpStream) -> Option<Vec<u8>> {
    let mut length = 0;
    for place in 0..4 {
        let byte = server.read_u8().await.ok()?;
        length |= usize::from(byte & 0x7F) << (7 * place);
        if byte < 0x80 {
            break;
        }
    }
    if length > MAX_ANSWER {
        return None;
    }
    let mut data = vec![0; length];
    server.read_exact(&mut data).await.ok()?;
    Some(data)
}

fn read_status(text: &[u8]) -> Option<ServerStatus> {
    // The length is in front, which is known already.
    let start = text.iter().position(|b| *b < 0x80)? + 1;
    let about: Value = serde_json::from_slice(&text[start..]).ok()?;
    about.as_object()?;
    let players = &about["players"];
    // Some servers put advertisements between the names.
    let is_name = |name: &&str| {
        let fits = |c: char| c.is_ascii_alphanumeric() || c == '_';
        (2..=16).contains(&name.len()) && name.chars().all(fits)
    };
    let names = players["sample"].as_array().into_iter().flatten();
    let names = names.filter_map(|p| p["name"].as_str()).filter(is_name);
    let base64 = |c: char| c.is_ascii_alphanumeric() || "+/=".contains(c);
    let icon = about["favicon"]
        .as_str()
        .map(|i| i.replace(['\r', '\n'], ""));
    let icon = icon.and_then(|i| Some(i.strip_prefix("data:image/png;base64,")?.to_owned()));
    let version = about["version"]["name"].as_str().map(crate::store::plain);
    Some(ServerStatus {
        players: players["online"].as_u64(),
        max_players: players["max"].as_u64(),
        names: names.take(12).map(str::to_owned).collect(),
        version: version
            .map(|v| v.chars().take(MAX_TEXT).collect())
            .filter(|v: &String| !v.is_empty()),
        ping: 0,
        description: Some(about["description"].clone()).filter(|d| !d.is_null()),
        icon: icon.filter(|i| !i.is_empty() && i.len() <= MAX_ICON && i.chars().all(base64)),
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use tokio::net::TcpListener;

    use super::*;

    /// A server that gives this answer once. Returns its address.
    async fn serve(answer: Vec<u8>) -> Address {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            let (mut player, _) = listener.accept().await.unwrap();
            let hello = read_packet(&mut player).await.unwrap();
            assert_eq!(hello[..6], [0, 0xFF, 0xFF, 0xFF, 0xFF, 0x0F]);
            assert_eq!(hello[6..16], *b"\x09127.0.0.1");
            assert_eq!(read_packet(&mut player).await.unwrap(), [0]);
            player.write_all(&answer).await.unwrap();
            if let Some(ping) = read_packet(&mut player).await {
                player.write_all(&packet(&ping)).await.unwrap();
            }
        });
        format!("127.0.0.1:{port}").parse().unwrap()
    }

    fn says(about: &Value) -> Vec<u8> {
        let text = about.to_string();
        let data = [&[0][..], &number(text.len() as i32), text.as_bytes()];
        packet(&data.concat())
    }

    #[tokio::test]
    async fn hears_who_is_on_a_server() {
        let about = json!({
            "version": { "name": "§aPaper 1.21.1", "protocol": 767 },
            "players": { "online": 2, "max": 20, "sample": [
                { "name": "Lena_builds" }, { "name": "§6Visit our shop!" },
            ] },
            "favicon": "data:image/png;base64,aWNvbg==",
            "description": "x".repeat(300),
        });
        let status = server_status(&serve(says(&about)).await).await.unwrap();
        assert_eq!((status.players, status.max_players), (Some(2), Some(20)));
        assert_eq!(status.names, ["Lena_builds"]);
        assert_eq!(status.version.as_deref(), Some("Paper 1.21.1"));
        assert_eq!(status.icon.as_deref(), Some("aWNvbg=="));
        assert_eq!(status.description, Some(json!("x".repeat(300))));
        assert!(status.ping > 0);

        let quiet = server_status(&serve(says(&json!({}))).await).await.unwrap();
        assert_eq!((quiet.players, quiet.version), (None, None));
    }

    #[tokio::test]
    async fn gives_up_on_something_that_is_not_a_server() {
        for odd in [
            vec![0xFF; 5],
            packet(b"HTTP/1.1 400 Bad Request"),
            says(&json!("hello")),
            vec![40, 0],
        ] {
            assert_eq!(server_status(&serve(odd).await).await, None);
        }
        // Nothing listens there any more.
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let gone = listener.local_addr().unwrap().to_string();
        drop(listener);
        assert_eq!(server_status(&gone.parse().unwrap()).await, None);
    }

    #[tokio::test]
    #[ignore = "uses the internet"]
    async fn live_asks_a_real_server() {
        // One of the largest, which has been there for years.
        let status = server_status(&"hypixel.net".parse().unwrap()).await;
        let status = status.expect("Hypixel should answer");
        assert!(status.players.is_some_and(|p| p > 100), "{status:?}");
        assert!(status.icon.is_some() && status.version.is_some());
    }
}
