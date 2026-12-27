//! Measures how fast a running game is, with the Java code in `../speed`.

use std::{
    fmt::Write,
    fs,
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};

use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
use tokio::time::Instant;

use crate::{Error, Result};

const JAR: &[u8] = include_bytes!("../speed/packyard-speed.jar");
/// Has to be next to the other one, which names it.
const HOOK: &[u8] = include_bytes!("../speed/packyard-speed-hook.jar");
/// How long the game may take on top of the measuring itself.
const EXTRA: Duration = Duration::from_secs(30);

/// What the Java code saw.
pub(crate) struct Seen {
    /// Microseconds from each frame to the next.
    pub frames: Vec<u32>,
    /// The `class method` that each number in a look stands for.
    pub names: Vec<String>,
    /// The code the drawing thread was in, innermost first, once for every look.
    pub draws: Vec<Vec<usize>>,
    /// The same for the thread that runs the world.
    pub world: Vec<Vec<usize>>,
}

/// Puts the code into the game with this process id and waits for what it saw.
/// Making `<out>.stop` ends it early.
pub(crate) async fn measure(pid: u32, out: &Path, length: Duration) -> Result<Seen> {
    let failed = |why: &str| Error::msg(format!("Couldn't measure the game. {why}"));
    let (java, jar) = (program_of(pid)?, jar()?);
    let _ = fs::remove_file(out);
    let _ = fs::remove_file(stop_file(out));
    let options = format!("{},{}", length.as_millis(), encode(out));
    let mut command = tokio::process::Command::new(java);
    command
        .arg("-cp")
        .arg(&jar)
        .arg("packyard.speed.Attach")
        .arg(pid.to_string())
        .arg(&jar)
        .arg(options)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    command.creation_flags(0x0800_0000); // No console window.
    let attached = command.output().await?;
    if !attached.status.success() {
        let text = String::from_utf8_lossy(&attached.stderr);
        return Err(failed(text.lines().next().unwrap_or_default()));
    }
    let give_up = Instant::now() + length + EXTRA;
    while !out.is_file() {
        if Instant::now() >= give_up {
            return Err(failed("It didn't answer."));
        }
        if program_of(pid).is_err() {
            return Err(failed("It was closed."));
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    let text = fs::read_to_string(out)?;
    let _ = fs::remove_file(out);
    let _ = fs::remove_file(stop_file(out));
    match text.strip_prefix("error ") {
        Some("stopped") => Err(Error::msg("Measuring was stopped")),
        Some(why) => Err(failed(why.lines().next().unwrap_or_default())),
        None => parse(&text).ok_or_else(|| failed("Its answer was cut short.")),
    }
}

pub(crate) fn stop_file(out: &Path) -> PathBuf {
    let mut name = out.as_os_str().to_owned();
    name.push(".stop");
    name.into()
}

/// The program a process runs, which for a game is its Java.
fn program_of(pid: u32) -> Result<PathBuf> {
    let gone = || Error::msg("Start the game first");
    let pid = Pid::from_u32(pid);
    let mut system = System::new().map_err(|_| gone())?;
    system.refresh_processes_specifics(
        ProcessesToUpdate::Some(&[pid]),
        true,
        ProcessRefreshKind::nothing().with_exe(UpdateKind::Always),
    );
    let program = system.process(pid).and_then(|p| p.exe());
    program.map(Path::to_path_buf).ok_or_else(gone)
}

/// The game keeps the files open, so they are only written when they differ.
fn jar() -> Result<PathBuf> {
    let name = format!("packyard-speed-{}-{}", JAR.len(), HOOK.len());
    let folder = std::env::temp_dir().join(name);
    fs::create_dir_all(&folder)?;
    // Java finds the code by these names.
    for (name, code) in [
        ("packyard-speed-hook.jar", HOOK),
        ("packyard-speed.jar", JAR),
    ] {
        let file = folder.join(name);
        if fs::read(&file).ok().as_deref() != Some(code) {
            fs::write(file, code)?;
        }
    }
    Ok(folder.join("packyard-speed.jar"))
}

/// A path as in a web address, so that no letter in it gets lost on the way.
fn encode(path: &Path) -> String {
    let mut text = String::new();
    for byte in path.to_string_lossy().bytes() {
        let _ = write!(text, "%{byte:02X}");
    }
    text
}

fn parse(text: &str) -> Option<Seen> {
    let mut lines = text.lines();
    (lines.next()? == "packyard-speed 1").then_some(())?;
    let frames = lines.next()?.strip_prefix("frames")?;
    let mut seen = Seen {
        frames: frames
            .split_whitespace()
            .map(str::parse)
            .collect::<std::result::Result<_, _>>()
            .ok()?,
        names: Vec::new(),
        draws: Vec::new(),
        world: Vec::new(),
    };
    for line in lines {
        let (kind, rest) = line.split_once(' ').unwrap_or((line, ""));
        let look = || rest.split(' ').filter_map(|n| n.parse().ok()).collect();
        match kind {
            "n" => seen.names.push(rest.to_owned()),
            "d" => seen.draws.push(look()),
            "w" => seen.world.push(look()),
            "end" => return Some(seen),
            _ => return None,
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Stands in for a game: LWJGL's method, called from a loop on the render thread.
    const GAME: [(&str, &str); 2] = [
        (
            "org/lwjgl/glfw/GLFW.java",
            "package org.lwjgl.glfw; public class GLFW { public static void glfwSwapBuffers(long w) { if (w < 0) System.out.print(w); } }",
        ),
        (
            "Game.java",
            "public class Game { public static void main(String[] a) throws Exception { Thread.currentThread().setName(\"Render thread\"); org.lwjgl.glfw.GLFW.glfwSwapBuffers(1); System.out.println(\"ready\"); while (true) slow(); } static void slow() throws Exception { Thread.sleep(10); org.lwjgl.glfw.GLFW.glfwSwapBuffers(1); } }",
        ),
    ];

    #[tokio::test]
    async fn measures_a_running_program() {
        let folder = tempfile::tempdir().unwrap();
        for (name, code) in GAME {
            let file = folder.path().join(name);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, code).unwrap();
        }
        let run = |program: &str| {
            let mut command = std::process::Command::new(program);
            command.current_dir(folder.path());
            command
        };
        let compiled = run("javac").args(GAME.map(|(name, _)| name)).status();
        // Only a PC with a JDK can try this. GitHub's have one.
        if !compiled.is_ok_and(|status| status.success()) {
            return;
        }
        // The `java` on the PATH can be a stand-in that starts the real one, so ask where that is.
        let settings = run("java")
            .args(["-XshowSettings:properties", "-version"])
            .output()
            .unwrap();
        let settings = String::from_utf8_lossy(&settings.stderr);
        let home = settings
            .lines()
            .find_map(|l| l.trim().strip_prefix("java.home = "));
        let java = Path::new(home.unwrap()).join("bin").join("java");
        let mut game = run(java.to_str().unwrap())
            .args(["-cp", ".", "Game"])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut ready = String::new();
        let mut output = std::io::BufReader::new(game.stdout.take().unwrap());
        std::io::BufRead::read_line(&mut output, &mut ready).unwrap();

        let out = folder.path().join("a result é.txt");
        // Twice, as the game has to stay as it was.
        for _ in 0..2 {
            let seen = measure(game.id(), &out, Duration::from_secs(2)).await;
            if seen.is_err() {
                let _ = game.kill();
            }
            let seen = seen.unwrap();
            assert!(
                (50..300).contains(&seen.frames.len()),
                "{}",
                seen.frames.len()
            );
            assert!(seen.names.iter().any(|name| name == "Game slow"));
            assert!(!seen.draws.is_empty());
        }
        game.kill().unwrap();
        game.wait().unwrap();
    }

    #[test]
    fn jar_has_the_code_as_it_is_now() {
        for (jar, name) in [
            (JAR, "Agent.java"),
            (JAR, "Attach.java"),
            (JAR, "Patch.java"),
            (HOOK, "Hook.java"),
        ] {
            let mut jar = zip::ZipArchive::new(std::io::Cursor::new(jar)).unwrap();
            let file = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("speed")
                .join(name);
            let now = fs::read_to_string(file).unwrap().replace('\r', "");
            let mut inside = String::new();
            std::io::Read::read_to_string(&mut jar.by_name(name).unwrap(), &mut inside).unwrap();
            assert_eq!(inside.replace('\r', ""), now, "run speed/build.sh");
        }
    }
}
