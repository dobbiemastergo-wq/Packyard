//! Finds and closes games that were started from a pack, whoever started them.

use std::{
    path::{Path, PathBuf},
    time::Duration,
};

use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
use tokio::time::Instant;
use uuid::Uuid;

use crate::{Error, Result};

/// Saving a large world can take a while.
const CLOSING: Duration = Duration::from_secs(30);
/// A large pack can take minutes before its window opens.
const OPENING: Duration = Duration::from_secs(300);
const ASK_AGAIN: Duration = Duration::from_secs(3);

/// Ids of the packs whose game is running now.
pub fn playing() -> Vec<String> {
    games().into_iter().map(|(id, _)| id).collect()
}

/// Asks the game to close, like clicking the X on its window, so that it saves
/// the world first. It is never killed.
pub async fn stop(pack_id: &str) -> Result<()> {
    let mine = || {
        let games = games().into_iter();
        games
            .filter_map(|(id, pid)| (id == pack_id).then_some(pid))
            .collect()
    };
    if close(mine, ask_to_close, OPENING, CLOSING).await? {
        return Ok(());
    }
    Err(Error::msg(
        "Minecraft hasn't closed yet. It may still be loading, or saving your world. If it stays open, close it from the game itself.",
    ))
}

/// Asks programs to close until none is left, and says whether that worked.
/// `ask` says whether there was a window to ask. Until there is one, a program
/// can't know that it should close, so only then does its time to do so begin.
pub(crate) async fn close(
    find: impl Fn() -> Vec<Pid>,
    ask: impl Fn(Pid) -> Result<bool>,
    opening: Duration,
    closing: Duration,
) -> Result<bool> {
    let mut give_up = Instant::now() + opening;
    let mut heard = false;
    let mut ask_at = Instant::now();
    while Instant::now() < give_up {
        let open = find();
        if open.is_empty() {
            return Ok(true);
        }
        // Asked again every few seconds, because a game that is still loading
        // may not listen to its window.
        if Instant::now() >= ask_at {
            let mut has_window = false;
            for pid in open {
                has_window |= ask(pid)?;
            }
            if has_window {
                ask_at = Instant::now() + ASK_AGAIN;
                if !heard {
                    heard = true;
                    give_up = Instant::now() + closing;
                }
            }
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    Ok(false)
}

/// Whether any Minecraft is running, also one that isn't from a pack.
pub(crate) fn any_running() -> bool {
    !game_folders().is_empty()
}

/// The process of the running game of a pack.
pub(crate) fn process_of(pack_id: &str) -> Option<u32> {
    let mine = games().into_iter().find(|(id, _)| id == pack_id);
    mine.map(|(_, pid)| pid.as_u32())
}

fn games() -> Vec<(String, Pid)> {
    let all = game_folders().into_iter();
    all.filter_map(|(folder, pid)| Some((pack_of(&folder)?, pid)))
        .collect()
}

/// The game folder of every Minecraft that is running.
fn game_folders() -> Vec<(PathBuf, Pid)> {
    let Ok(mut system) = System::new() else {
        return Vec::new();
    };
    system.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing().with_cmd(UpdateKind::Always),
    );
    system
        .processes()
        .values()
        // On Linux, threads are listed next to the processes they belong to.
        .filter(|p| p.thread_kind().is_none())
        .filter_map(|p| {
            let mut words = p.cmd().iter();
            words.find(|word| *word == "--gameDir")?;
            Some((PathBuf::from(words.next()?), p.pid()))
        })
        .collect()
}

/// The pack a game folder belongs to: `…/packs/<id>/files`, or in a folder that the
/// player chose for them.
fn pack_of(game: &Path) -> Option<String> {
    let pack = game.ends_with("files").then(|| game.parent())??;
    let id = pack.file_name()?.to_str()?;
    let in_packs = pack.parent()?.ends_with("packs") || pack.join("pack.json").is_file();
    (in_packs && Uuid::try_parse(id).is_ok()).then(|| id.to_owned())
}

/// Sends every window of a program the message that clicking its X sends. Says
/// whether it has one.
#[cfg(windows)]
pub(crate) fn ask_to_close(pid: Pid) -> Result<bool> {
    use windows_sys::{
        Win32::{
            Foundation::{HWND, LPARAM},
            UI::WindowsAndMessaging::{
                EnumWindows, GetWindowThreadProcessId, IsWindowVisible, PostMessageW, WM_CLOSE,
            },
        },
        core::BOOL,
    };

    struct Search {
        pid: u32,
        found: bool,
    }

    unsafe extern "system" fn close_if_theirs(window: HWND, search: LPARAM) -> BOOL {
        let mut owner = 0;
        // SAFETY: Windows passes a valid window and the `Search` from below, which
        // nothing else uses meanwhile. `owner` outlives the call.
        unsafe {
            let search = &mut *(search as *mut Search);
            GetWindowThreadProcessId(window, &mut owner);
            if owner == search.pid && IsWindowVisible(window) != 0 {
                search.found |= PostMessageW(window, WM_CLOSE, 0, 0) != 0;
            }
        }
        1 // Go on to the next window.
    }

    let mut search = Search {
        pid: pid.as_u32(),
        found: false,
    };
    // SAFETY: the callback has the right signature, and `search` outlives the call.
    unsafe { EnumWindows(Some(close_if_theirs), &raw mut search as LPARAM) };
    Ok(search.found)
}

#[cfg(not(windows))]
pub(crate) fn ask_to_close(pid: Pid) -> Result<bool> {
    std::process::Command::new("kill")
        .arg(pid.to_string())
        .output()?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_only_pack_folders() {
        let id = "6f1c1f0e-0f43-4b4c-9d3b-1f1f6a1f0a11";
        let pack = |path: String| pack_of(Path::new(&path));
        assert_eq!(
            pack(format!("/home/me/Packyard/packs/{id}/files")).as_deref(),
            Some(id)
        );
        assert_eq!(pack(format!("/home/me/Packyard/packs/{id}")), None);
        assert_eq!(pack(format!("/elsewhere/{id}/files")), None);
        assert_eq!(pack("/home/me/packs/mine/files".into()), None);
        assert_eq!(pack("files".into()), None);
    }

    #[tokio::test(start_paused = true)]
    async fn waits_for_a_window_before_time_starts_running() {
        let seconds = Duration::from_secs;
        // When the window opens, how long closing takes after that, and the outcome.
        for (opens, saves, closed) in [
            (0, 5, true),
            (100, 20, true),
            (0, 40, false),
            (400, 0, false),
        ] {
            let start = Instant::now();
            let asked = std::cell::Cell::new(None);
            let find = || match asked.get() {
                Some(at) if Instant::now() >= at + seconds(saves) => Vec::new(),
                _ => vec![Pid::from_u32(1)],
            };
            let ask = |_| {
                let has_window = start.elapsed() >= seconds(opens);
                if has_window && asked.get().is_none() {
                    asked.set(Some(Instant::now()));
                }
                Ok(has_window)
            };
            let outcome = close(find, ask, OPENING, CLOSING).await.unwrap();
            assert_eq!(outcome, closed, "{opens} {saves}");
        }
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn sees_a_running_game_and_stops_it() {
        let (id, other) = (Uuid::new_v4().to_string(), Uuid::new_v4().to_string());
        let start = |id: &str| {
            std::process::Command::new("sh")
                .args(["-c", "read wait; true", "sh", "--gameDir"])
                .arg(format!("/tmp/packs/{id}/files"))
                .stdin(std::process::Stdio::piped())
                .spawn()
                .unwrap()
        };
        let (mut game, mut second) = (start(&id), start(&other));
        // Waiting would close its input, which ends it.
        let _input = game.stdin.take();
        // Collects the exit code, or the game would stay in the list as a zombie.
        let waiter = std::thread::spawn(move || game.wait());
        while !(playing().contains(&id) && playing().contains(&other)) {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        stop(&id).await.unwrap();
        waiter.join().unwrap().unwrap();
        assert!(!playing().contains(&id));
        assert!(playing().contains(&other), "other packs keep running");
        second.kill().unwrap();
        second.wait().unwrap();
    }
}
