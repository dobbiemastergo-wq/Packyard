// Does what a new player does, in the real app with the real services: install,
// make and share a pack, play, stop, update, undo, make skins, install a newer
// setup over it, uninstall. Only the official launcher and the game itself are
// stand-ins, because those need a Minecraft account.
//
// It installs and uninstalls Packyard and writes to .minecraft, so it only runs
// on a build machine.

import assert from "node:assert/strict";
import * as child from "node:child_process";
import {
  copyFileSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  readdirSync,
  renameSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { createServer } from "node:net";
import { homedir, tmpdir } from "node:os";
import { join } from "node:path";
import { DatabaseSync } from "node:sqlite";
import { after, before, test } from "node:test";
import { setTimeout as sleep } from "node:timers/promises";
import { gzipSync } from "node:zlib";
import { chromium } from "playwright-core";

assert.ok(process.env.CI, "This test changes the PC it runs on. Run it on a build machine.");

// A program that never ends would hang the whole run, because nothing else can
// happen while the test waits for it here.
const execFileSync = (file, args, options) =>
  child.execFileSync(file, args, { timeout: 120_000, ...options });
const spawnSync = (file, args) => child.spawnSync(file, args, { timeout: 120_000 });
const { spawn } = child;

const PORT = 9333;
// Badge services turn the app away at times, which says nothing about Packyard.
const BADGES = /^https:\/\/img\.shields\.io\//;
const POLICY = "HKLM\\Software\\Policies\\Microsoft\\Edge\\WebView2\\AdditionalBrowserArguments";
const installed = join(process.env.LOCALAPPDATA, "Packyard");
const minecraft = join(process.env.APPDATA, ".minecraft");
const list = join(minecraft, "launcher_profiles.json");
const packs = join(homedir(), "Packyard", "packs");
const skins = join(homedir(), "Packyard", "skins");
const desktop = execFileSync(
  "powershell",
  ["-NoProfile", "-Command", "[Environment]::GetFolderPath('Desktop')"],
  { encoding: "utf8" },
).trim();
const shortcut = join(desktop, "First pack.lnk");
const worldShortcut = join(desktop, "My house.lnk");
const screenshots = "test-screenshots";
const shared = mkdtempSync(join(tmpdir(), "packyard-"));
// Another launcher's pack, there before Packyard is opened for the first time.
const theirPack = join(homedir(), "curseforge", "minecraft", "Instances", "Welcome");

let app, browser, page, game, launcher;

async function until(what, check, seconds = 60) {
  for (const end = Date.now() + seconds * 1000; Date.now() < end; ) {
    const value = await check();
    if (value) return value;
    await sleep(100);
  }
  const notice = page?.locator(".notice");
  const said = await notice?.allTextContents().catch(() => []);
  assert.fail(`Waited ${seconds} seconds for ${what}. Packyard said: ${said?.join() || "nothing"}`);
}

/** The first start of Java on a build machine can take a quarter of a minute. */
const opened = (program) =>
  Promise.race([
    new Promise((resolve) => program.stdout.once("data", resolve)),
    sleep(60_000).then(() => assert.fail("Its window didn't open")),
  ]);

const button = (name) => page.getByRole("button", { name, exact: true });

// Names with a dot are Packyard's own work folders.
const packIds = () => readdirSync(packs).filter((name) => !name.startsWith("."));
const modsIn = (pack) => readdirSync(join(packs, pack, "files", "mods")).sort();
const entries = () => JSON.parse(readFileSync(list, "utf8")).profiles;

/** What the game writes down about a world, with only what this test looks at. */
function levelFile(name, seed) {
  const text = (value) => {
    const size = Buffer.alloc(2);
    size.writeUInt16BE(value.length);
    return Buffer.concat([size, Buffer.from(value)]);
  };
  const long = (value) => {
    const data = Buffer.alloc(8);
    data.writeBigInt64BE(BigInt(value));
    return data;
  };
  const tag = (kind, key, data) => Buffer.concat([Buffer.from([kind]), text(key), data]);
  const group = (key, ...tags) => tag(10, key, Buffer.concat([...tags, Buffer.from([0])]));
  const data = group(
    "Data",
    tag(8, "LevelName", text(name)),
    tag(4, "LastPlayed", long(Date.now())),
    tag(1, "Difficulty", Buffer.from([2])),
    tag(1, "allowCommands", Buffer.from([0])),
    group("WorldGenSettings", tag(4, "seed", long(seed))),
  );
  return gzipSync(group("", data));
}

/** A server that only says who is on it, to anyone who asks. */
async function serveStatus() {
  const about = {
    version: { name: "Test 1.21.1", protocol: 767 },
    players: { online: 2, max: 20, sample: [{ name: "Amy" }, { name: "Bob" }] },
    description: "§6§lTest server §r§7- §aopen now",
  };
  const text = Buffer.from(JSON.stringify(about));
  const number = (value) => Buffer.from([(value & 0x7f) | 0x80, value >> 7]);
  const answer = Buffer.concat([Buffer.from([0]), number(text.length), text]);
  const server = createServer((player) => {
    player.on("error", () => {});
    player.once("data", () => player.write(Buffer.concat([number(answer.length), answer])));
  });
  await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
  return server;
}

/** Answers the Windows file picker that the last click opened. */
function chooseFile(path) {
  const script = join("tests", "windows", "choose-file.ps1");
  execFileSync("powershell", ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", script, path], {
    stdio: "inherit",
  });
}

/** What a double click does: Windows finds the app and opens the file or shortcut. */
const doubleClick = (path) =>
  execFileSync("powershell", ["-NoProfile", "-Command", "Invoke-Item -LiteralPath $env:OPEN"], {
    env: { ...process.env, OPEN: path },
  });

function install() {
  const folder = "target/release/bundle/nsis";
  const setup = readdirSync(folder).find((name) => name.endsWith("-setup.exe"));
  execFileSync(join(folder, setup), ["/S"]);
}

async function open() {
  // Lets the test control the window. Build machines run everything as an
  // administrator, and then WebView2 ignores the environment variable for this.
  execFileSync("reg", [
    ...["add", POLICY, "/v", "packyard.exe", "/f"],
    ...["/d", `--remote-debugging-port=${PORT}`],
  ]);
  app = spawn(join(installed, "packyard.exe"));
  await connect();
}

async function connect() {
  browser = await until("the app to open", () =>
    chromium.connectOverCDP(`http://127.0.0.1:${PORT}`).catch(() => null),
  );
  page = await until("the window", () => browser.contexts()[0]?.pages()[0]);
  page.setDefaultTimeout(60_000);
  // What slides out leaves a copy of itself for a moment, and a search for text would find both.
  await page.emulateMedia({ reducedMotion: "reduce" });
}

const powershell = (script) =>
  execFileSync("powershell", ["-NoProfile", "-Command", script], { encoding: "utf8" });

/** The bytes that the window has to itself, as in Task Manager. */
const memory = () =>
  Number(
    powershell(`
      (Get-CimInstance Win32_PerfRawData_PerfProc_Process -Filter "Name LIKE 'msedgewebview2%'" |
        Measure-Object WorkingSetPrivate -Sum).Sum`),
  );

/** 6 minimises the window, and 9 brings it back. By name, because Packyard has more windows. */
const show = (how) =>
  powershell(`
    Add-Type -Name User -Namespace Win -MemberDefinition '
      [DllImport("user32.dll", CharSet = CharSet.Unicode)]
      public static extern IntPtr FindWindow(string kind, string title);
      [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr window, int how);'
    [Win.User]::ShowWindow([Win.User]::FindWindow("Tauri Window", "Packyard"), ${how})`);

/** Like clicking its X. By name, because a shortcut can have opened it. */
async function close() {
  await browser.close();
  spawnSync("taskkill", ["/IM", "packyard.exe"]);
  await until("Packyard to close", () => {
    const { stdout } = spawnSync("tasklist", ["/FI", "IMAGENAME eq packyard.exe"]);
    return !stdout.toString().includes("packyard.exe");
  }, 20);
  await sleep(2000);
}

before(async () => {
  assert.ok(!existsSync(minecraft), "expected a PC without the official launcher");
  mkdirSync(screenshots, { recursive: true });
  mkdirSync(join(theirPack, "config"), { recursive: true });
  writeFileSync(join(theirPack, "config", "test.txt"), "brought along");
  writeFileSync(
    join(theirPack, "minecraftinstance.json"),
    JSON.stringify({
      name: "Brought along",
      gameVersion: "1.21.1",
      baseModLoader: { name: "fabric-0.16.14-1.21.1" },
    }),
  );
  install();
  await open();
});

after(async () => {
  await page?.screenshot({ path: join(screenshots, "end.png"), timeout: 10_000 }).catch(() => {});
  game?.kill();
  launcher?.kill();
  await Promise.race([browser?.close(), sleep(10_000)]);
  spawnSync("taskkill", ["/F", "/IM", "packyard.exe"]);
  execFileSync("reg", ["delete", POLICY, "/v", "packyard.exe", "/f"]);
});

const LIMIT = { timeout: 17 * 60_000 };

test("a new player can make, play, stop and keep a pack", LIMIT, async (t) => {
  let id, code;

  await t.test("offer to bring packs from another launcher on the first start", async () => {
    await page.getByRole("heading", { name: "Bring your packs along" }).waitFor();
    await page.screenshot({ path: join(screenshots, "first-start.png") });
    await page.getByRole("checkbox", { name: /Brought along/ }).check();
    await button("Import 1 pack").click();
    await page.getByText("Brought along was added", { exact: false }).waitFor();
    const [brought] = packIds();
    const setting = join(packs, brought, "files", "config", "test.txt");
    assert.equal(readFileSync(setting, "utf8"), "brought along");
    // The other tests start without it.
    rmSync(theirPack, { recursive: true });
    await button("More for this pack").click();
    await button("Delete").click();
    await button("Delete pack").click();
    await until("that pack to be deleted", () => packIds().length === 0);
  });

  await t.test("make a pack and add a mod", async () => {
    await button("New pack").click();
    await page.getByLabel("Name").fill("First pack");
    // Only Forge was ever made for this one.
    await page.getByLabel("Minecraft version").selectOption("1.12.2");
    await page.getByText("Not made for 1.12.2").first().waitFor();
    assert.ok(await page.getByRole("radio", { name: "Fabric" }).isDisabled());
    assert.ok(await page.getByRole("radio", { name: "Forge", exact: false }).last().isChecked());
    await page.screenshot({ path: join(screenshots, "new-pack.png") });
    await page.getByLabel("Show snapshots").check();
    await page.getByLabel("Minecraft version").selectOption("25w15a");
    await page.getByText("This is a test version of Minecraft", { exact: false }).waitFor();
    await page.getByLabel("Show snapshots").uncheck();
    await page.getByLabel("Minecraft version").selectOption("1.21.1");
    await button("Create pack").click();
    await page.getByRole("searchbox").fill("Mod Menu");
    await button("Add Mod Menu").click();
    await page.getByText("Added Mod Menu", { exact: false }).waitFor();
    [id] = packIds();
    const mods = readdirSync(join(packs, id, "files", "mods"));
    assert.ok(mods.some((name) => name.startsWith("modmenu")), mods.join());
    assert.ok(mods.some((name) => name.startsWith("fabric-api")), mods.join());
    await page.screenshot({ path: join(screenshots, "pack.png") });
  });

  assert.ok(id, "Every other step needs that pack");

  await t.test("remove a mod in the search results, and add it again", async () => {
    const before = modsIn(id);
    await button("Remove Mod Menu").click();
    await page.getByRole("dialog").getByRole("button", { name: "Remove" }).click();
    await button("Add Mod Menu").waitFor();
    // The mods that were only there for it are gone too.
    assert.deepEqual(modsIn(id), []);

    // Adding a mod must not move the list, not even for a moment.
    await page.evaluate(() => {
      const list = document.querySelector(".list");
      const tops = (window.listTops = new Set());
      const look = () => {
        tops.add(list.getBoundingClientRect().top + window.scrollY);
        requestAnimationFrame(look);
      };
      look();
    });
    await button("Add Mod Menu").click();
    await button("Remove Mod Menu").waitFor();
    assert.equal(await page.evaluate(() => window.listTops.size), 1);
    assert.deepEqual(modsIn(id), before);
  });

  await t.test("add a resource pack, and a shader with Iris", async () => {
    const files = (folder) => readdirSync(join(packs, id, "files", folder));
    await button("Resource packs").click();
    await page.getByRole("searchbox").fill("Faithful 32x");
    await button("Add Faithful 32x").click();
    await button("Remove Faithful 32x").waitFor();
    assert.equal(files("resourcepacks").length, 1);
    const options = () => readFileSync(join(packs, id, "files", "options.txt"), "utf8");
    assert.match(options(), /^resourcePacks:.*"file\/[^"]*\.zip"\]/m);

    await button("Shaders").click();
    await page.getByRole("searchbox").fill("BSL Shaders");
    await button("Add BSL Shaders").click();
    await page.getByRole("heading", { name: /^Add Iris/ }).waitFor();
    await page.screenshot({ path: join(screenshots, "shader-question.png") });
    await button("Add both").click();
    await button("Remove BSL Shaders").waitFor();
    assert.equal(files("shaderpacks").length, 1);
    assert.ok(modsIn(id).some((name) => name.startsWith("iris")), modsIn(id).join());
  });

  await t.test("switch a mod off with what needs it, and on again", async () => {
    const before = modsIn(id);
    const use = (name) => page.getByRole("switch", { name: `Use ${name}`, exact: true });
    await page.getByRole("button", { name: /^In this pack/ }).click();
    await use("Fabric API").click();
    await page.getByRole("dialog").getByRole("button", { name: /^Switch \d+ off$/ }).click();
    await until("the mods to be off", () => modsIn(id).some((m) => /^modmenu.*disabled$/.test(m)));
    assert.ok(modsIn(id).some((m) => /^fabric-api.*disabled$/.test(m)));
    await page.screenshot({ path: join(screenshots, "switched-off.png"), fullPage: true });

    await use("Mod Menu").click();
    await page.getByText("was switched on too", { exact: false }).waitFor();
    for (const name of ["BSL Shaders", "Iris Shaders", "Sodium"]) {
      const it = use(name);
      if ((await it.count()) && !(await it.isChecked())) {
        await it.click();
        await page.locator(`[role=switch][aria-label="Use ${name}"]:checked`).waitFor();
      }
    }
    // A switch shows it before the file is renamed.
    await until("every mod to be on", () => modsIn(id).join() === before.join());
  });

  await t.test("group mods, and switch a resource pack in the game's settings", async () => {
    const options = () => readFileSync(join(packs, id, "files", "options.txt"), "utf8");
    const look = page.getByRole("switch", { name: "Use Faithful 32x" });
    await look.click();
    await until("the resource pack to be off", () => !options().includes('"file/'));
    await page.locator('[role=switch][aria-label="Use Faithful 32x"]:not(:checked)').waitFor();
    await look.click();
    await until("the resource pack to be on", () => options().includes('"file/'));

    await button("More for this list").click();
    await button("Make a group of mods").click();
    const dialog = page.getByRole("dialog");
    await dialog.getByLabel("Name").fill("Menus");
    await dialog.getByRole("checkbox", { name: "Mod Menu" }).check();
    await button("Make the group").click();
    const all = page.getByRole("switch", { name: "Use all of Menus" });
    await all.click();
    await until("the group to be off", () => modsIn(id).some((m) => /^modmenu.*disabled$/.test(m)));
    await page.locator('[role=switch][aria-label="Use all of Menus"]:not(:checked)').waitFor();
    await page.screenshot({ path: join(screenshots, "group.png"), fullPage: true });
    await all.click();
    await until("the group to be on", () => !modsIn(id).some((m) => /^modmenu.*disabled$/.test(m)));
    await button("Change Menus").click();
    await button("Ungroup").click();
    await all.waitFor({ state: "detached" });
  });

  await t.test("find a file that was put in the folder by hand", async () => {
    const file = join(packs, id, "files", "mods", "by-hand.jar");
    writeFileSync(file, "not really a mod");
    await button("Your packs").click();
    await button("Open pack").click();
    await button("Remove by-hand.jar").waitFor();
    await page.getByLabel("Search in this pack").fill("by-hand");
    assert.equal(await page.getByRole("switch").count(), 1);
    await page.screenshot({ path: join(screenshots, "by-hand.png") });
    await button("Remove by-hand.jar").click();
    await page.getByRole("dialog").getByRole("button", { name: "Remove" }).click();
    await until("the file to be gone", () => !existsSync(file));
  });

  await t.test("copy a pack in the library, and put it in a group", async () => {
    await button("Your packs").click();
    await button("More for First pack").click();
    await button("Make a copy").click();
    await button("Make the copy").click();
    await page.getByText("First pack copy was made").waitFor();
    // With a second pack, Packyard asks once whether they should share their options.
    await page.getByRole("dialog").getByRole("button", { name: "No, thanks" }).click();
    const copy = packIds().find((name) => name !== id);
    assert.deepEqual(modsIn(copy), modsIn(id));

    // Every pack in the list can be played from there.
    await button("Play First pack copy").waitFor();
    await button("More for First pack copy").click();
    await button("Move to a group").click();
    await page.getByLabel("New group").fill("With friends");
    await button("Make the group").click();
    await page.getByRole("heading", { name: /^With friends/ }).waitFor();
    await page.screenshot({ path: join(screenshots, "library.png"), fullPage: true });

    await button("More for First pack copy").click();
    await button("Delete").click();
    await button("Cancel").click();
    assert.ok(existsSync(join(packs, copy)));
    await button("More for First pack copy").click();
    await button("Delete").click();
    await button("Delete pack").click();
    await page.getByText("First pack copy was moved to the Recycle Bin").waitFor();
    assert.ok(!existsSync(join(packs, copy)));
    await button("Open pack").click();
  });

  await t.test("read about a mod, choose an older version, and keep it", async () => {
    const before = modsIn(id);
    await button("About Mod Menu").click();
    await page.getByRole("heading", { name: "Mod Menu", level: 1 }).waitFor();
    await until("the description", async () => {
      const text = await page.locator(".rich-text").first().textContent().catch(() => "");
      return text.length > 200;
    });
    await page.screenshot({ path: join(screenshots, "mod-page.png") });
    for (const name of ["Modrinth", "Source code"]) {
      await page.locator(".links").getByRole("button", { name, exact: true }).waitFor();
    }

    // The map leads to the pages of what it needs, and back.
    await button("Dependencies").click();
    const needed = page.locator(".map-card", { hasText: "Fabric API" });
    await needed.getByText("In your pack").waitFor();
    await page.screenshot({ path: join(screenshots, "dependencies.png") });
    await needed.click();
    await page.getByRole("heading", { name: "Fabric API", level: 1 }).waitFor();
    await page.locator(".mod-page .back", { hasText: "Mod Menu" }).click();
    await needed.waitFor();

    // What is missing can be put back from the map.
    const library = page.locator(".map-card", { hasText: "Text Placeholder API" });
    await library.click();
    await page.locator(".mod-page").getByRole("button", { name: "Remove", exact: true }).click();
    const dialog = page.getByRole("dialog");
    await dialog.getByRole("checkbox", { name: /^Also remove Mod Menu, which won't/ }).uncheck();
    await dialog.getByRole("button", { name: "Remove", exact: true }).click();
    await page.locator(".mod-in-pack").waitFor({ state: "detached" });
    await page.locator(".mod-page .back", { hasText: "Mod Menu" }).click();
    await library.getByText("Missing").waitFor();
    await page.screenshot({ path: join(screenshots, "dependencies-missing.png") });
    await button("Add Text Placeholder API").click();
    await library.getByText("In your pack").waitFor();
    assert.deepEqual(modsIn(id), before);
    await button("Versions and changes").click();
    await page.getByText("In your pack", { exact: true }).waitFor();
    const rows = page.locator(".versions > li");
    const names = await rows.locator("strong").allTextContents();
    const now = await rows
      .filter({ has: page.getByText("In your pack", { exact: true }) })
      .locator("strong")
      .textContent();
    const older = names[names.indexOf(now) + 1];
    assert.ok(older, names.join());

    const install = async (name) => {
      await button(`Install ${name}`).click();
      const anyway = button("Install anyway");
      const done = page.getByText(`Mod Menu is now version ${name}`, { exact: false });
      await anyway.or(done).first().waitFor();
      if (await anyway.isVisible()) await anyway.click();
      await done.waitFor();
    };
    await install(older);
    assert.notDeepEqual(modsIn(id), before);
    await page.screenshot({ path: join(screenshots, "mod-versions.png") });

    const hold = page.getByRole("switch", { name: "Don't update this mod" });
    const saved = () =>
      JSON.parse(readFileSync(join(packs, id, "pack.json"), "utf8")).files.find(
        (f) => f.title === "Mod Menu",
      );
    await hold.click();
    await until("the choice to be saved", () => saved().pinned);
    await button("First pack").click();
    await button("Updates").click();
    await button("Check for updates").click();
    await page.getByText(/Packyard won't update$/).click();
    await page.getByText("Mod Menu: You chose not to update it").waitFor();
    assert.equal(await page.getByLabel("Update Mod Menu").count(), 0);

    await page.getByRole("button", { name: /^In this pack/ }).click();
    await button("About Mod Menu").click();
    await hold.click();
    await until("the choice to be saved", () => !saved().pinned);
    await button("Versions and changes").click();
    await install(now);
    assert.deepEqual(modsIn(id), before);
    await button("First pack").click();
  });

  await t.test("export the pack, import it as a friend would, and delete that one", async () => {
    const file = join(shared, "First pack.mrpack");
    const game = join(packs, id, "files");
    writeFileSync(join(game, "options.txt"), "fov:0.5\nlastServer:play.example.com\n");
    mkdirSync(join(game, "saves", "World"), { recursive: true });
    writeFileSync(join(game, "saves", "World", "level.dat"), "my world");
    await button("More for this pack").click();
    await button("Export").click();
    assert.ok(await page.getByLabel("Game settings and keys").isChecked());
    assert.ok(!(await page.getByLabel("Your worlds").isChecked()));
    await button("Modrinth pack").click();
    chooseFile(file);
    await page.getByText("First pack was exported").waitFor();
    assert.ok(existsSync(file));

    await button("Your packs").click();
    await button("Import a pack").click();
    chooseFile(file);
    await page.getByText("First pack was imported").waitFor();
    const copy = packIds().find((name) => name !== id);
    assert.deepEqual(modsIn(copy), modsIn(id));
    assert.equal(readFileSync(join(packs, copy, "files", "options.txt"), "utf8"), "fov:0.5\n");
    assert.ok(!existsSync(join(packs, copy, "files", "saves")));
    rmSync(join(game, "saves"), { recursive: true });
    await page.screenshot({ path: join(screenshots, "imported.png") });

    await button("More for this pack").click();
    await button("Delete").click();
    await button("Delete pack").click();
    await button("Import a pack").waitFor();
    await until("the copy to be deleted", () => !existsSync(join(packs, copy)));
    assert.ok(existsSync(join(packs, id, "pack.json")));
    await button("Open pack").click();
  });

  await t.test("export the pack as a zip, and import that", async () => {
    const file = join(shared, "Plain.zip");
    await button("More for this pack").click();
    await button("Export").click();
    await button("Zip file").click();
    chooseFile(file);
    await page.getByText("First pack was exported").waitFor();
    const folder = mkdtempSync(join(shared, "plain-"));
    const tar = join(process.env.SystemRoot, "System32", "tar.exe");
    execFileSync(tar, ["-xf", file, "-C", folder]);
    assert.deepEqual(readdirSync(join(folder, "mods")).sort(), modsIn(id));

    await button("Your packs").click();
    await button("Import a pack").click();
    chooseFile(file);
    await page.getByText("First pack was imported").waitFor();
    const copy = packIds().find((name) => name !== id);
    assert.deepEqual(modsIn(copy), modsIn(id));
    await button("Pack settings").click();
    await button("Delete this pack").click();
    await button("Delete pack").click();
    await button("Import a pack").waitFor();
    await page.getByText("First pack was moved to the Recycle Bin").waitFor();
    // The library may not ask about the deleted pack, which would end in an error.
    await page.waitForTimeout(1000);
    assert.equal(await page.getByRole("alert").count(), 0);
    await until("the copy to be deleted", () => !existsSync(join(packs, copy)));
    await button("Open pack").click();
  });

  await t.test("share the pack with a code, and add it as a friend would", async () => {
    await button("Share").click();
    code = await page.getByRole("textbox", { name: "Code", exact: true }).inputValue();
    await button("Copy code").click();
    await button("Copied").waitFor();
    await page.screenshot({ path: join(screenshots, "share.png") });
    const clipboard = execFileSync("powershell", ["-NoProfile", "-Command", "Get-Clipboard -Raw"]);
    assert.equal(clipboard.toString().trim(), code);
    // The message about the last deleted or imported pack has a Close button too.
    await page.getByRole("dialog").getByRole("button", { name: "Close" }).click();

    await button("Your packs").click();
    await button("Use a code").click();
    await page.getByRole("textbox", { name: "Code", exact: true }).fill(`here it is: ${code}`);
    await page.getByRole("dialog").getByText("Mod Menu", { exact: true }).waitFor();
    await page.screenshot({ path: join(screenshots, "use-code.png") });
    await button("Add pack").click();
    await page.getByText("First pack was added", { exact: false }).waitFor();
    const copy = packIds().find((name) => name !== id);
    assert.deepEqual(modsIn(copy), modsIn(id));

    await button("More for this pack").click();
    await button("Delete").click();
    await button("Delete pack").click();
    await until("the copy to be deleted", () => !existsSync(join(packs, copy)));
    await button("Open pack").click();
  });

  await t.test("share the pack as a small file, with its settings and picture", async () => {
    const file = join(shared, "First pack.packyard");
    const game = join(packs, id, "files");
    mkdirSync(join(game, "config"), { recursive: true });
    writeFileSync(join(game, "config", "shared.txt"), "my setting");
    const picture = Buffer.from([0xff, 0xd8, 0xff, 0xe0, 1, 2, 3]);
    assert.ok(!existsSync(join(packs, id, "picture.jpg")));
    writeFileSync(join(packs, id, "picture.jpg"), picture);
    await button("Share").click();
    await button("Save as a file").click();
    chooseFile(file);
    await button("Saved").waitFor();
    await page.getByRole("dialog").getByRole("button", { name: "Close" }).click();
    rmSync(join(packs, id, "picture.jpg"));

    doubleClick(file);
    await page.getByRole("heading", { name: /^First pack /, level: 3 }).waitFor();
    await page.screenshot({ path: join(screenshots, "opened-small-file.png") });
    await button("Import pack").click();
    await page.getByText("First pack was imported").waitFor();
    const copy = packIds().find((name) => name !== id);
    assert.deepEqual(modsIn(copy), modsIn(id));
    const setting = join(packs, copy, "files", "config", "shared.txt");
    assert.equal(readFileSync(setting, "utf8"), "my setting");
    assert.deepEqual(readFileSync(join(packs, copy, "picture.jpg")), picture);

    await button("More for this pack").click();
    await button("Delete").click();
    await button("Delete pack").click();
    await until("the copy to be deleted", () => !existsSync(join(packs, copy)));
    await button("Open pack").click();
  });

  await t.test("make packs from favourites and a collection, with the quick search", async () => {
    const remove = async (copy) => {
      await page.locator(".notice").getByRole("button", { name: "Close" }).click();
      await button("More for this pack").click();
      await button("Delete").click();
      await button("Delete pack").click();
      // The quick search doesn't open while that question is still there.
      await button("Import a pack").waitFor();
      await until("the pack to be deleted", () => !existsSync(join(packs, copy)));
    };
    const quick = page.getByRole("combobox", { name: "Quick search" });
    const search = async (text, result) => {
      await page.keyboard.press("Control+k");
      await quick.fill(text);
      await page.getByRole("option", { name: result }).first().waitFor();
    };

    await page.getByRole("button", { name: /^In this pack/ }).click();
    await button("Favourite Mod Menu").click();
    const saved = join(homedir(), "Packyard", "favourites.json");
    await until("the favourite to be saved", () => existsSync(saved));
    assert.match(readFileSync(saved, "utf8"), /Mod Menu/);

    // The real search on Modrinth, for the open pack.
    await search("Jade", /^Jade/);
    await page.screenshot({ path: join(screenshots, "quick-search.png") });
    await quick.press("Escape");

    await search("new pack", /^New pack/);
    await quick.press("Enter");
    await page.getByLabel("Name", { exact: true }).fill("Liked");
    await page.getByLabel("Minecraft version").selectOption("1.21.1");
    await page.getByLabel("Add my favourites").check();
    await page.getByText("It works with Fabric 1.21.1").waitFor();
    await page.screenshot({ path: join(screenshots, "add-favourites.png") });
    await button("Create pack").click();
    await page.getByText("Liked was made", { exact: false }).waitFor();
    const liked = packIds().find((name) => name !== id);
    assert.ok(modsIn(liked).some((name) => name.startsWith("modmenu")), modsIn(liked).join());
    assert.ok(modsIn(liked).some((name) => name.startsWith("fabric-api")), modsIn(liked).join());
    await remove(liked);

    await search("https://modrinth.com/collection/JSXAlxBY", "Make a pack from this collection");
    await quick.press("Enter");
    const make = page.getByRole("button", { name: /^Make pack with [1-9]/ });
    await make.waitFor();
    await page.screenshot({ path: join(screenshots, "collection.png") });
    await page.getByLabel("Name", { exact: true }).fill("Collected");
    await make.click();
    await page.getByText("Collected was made", { exact: false }).waitFor({ timeout: 180_000 });
    const collected = packIds().find((name) => name !== id);
    assert.ok(modsIn(collected).length > 3, modsIn(collected).join());
    await page.screenshot({ path: join(screenshots, "collected.png") });
    await remove(collected);
    await button("Open pack").click();
  });

  await t.test("export for CurseForge, and import a pack that needs a download", async () => {
    const file = join(shared, "First pack.zip");
    await button("More for this pack").click();
    await button("Export").click();
    await page.screenshot({ path: join(screenshots, "export.png") });
    await button("CurseForge pack").click();
    chooseFile(file);
    await page.getByText("First pack was exported").waitFor();
    // Unlike the one from Git, Windows' own tar can read and write zips.
    const tar = join(process.env.SystemRoot, "System32", "tar.exe");
    const folder = mkdtempSync(join(shared, "zip-"));
    execFileSync(tar, ["-xf", file, "-C", folder]);
    const manifest = JSON.parse(readFileSync(join(folder, "manifest.json"), "utf8"));
    assert.equal(manifest.manifestType, "minecraftModpack");
    assert.ok(readdirSync(join(folder, "overrides", "mods")).length > 0);

    // A pack with one mod that nobody has. Its page is never opened here.
    const from = join(folder, "modlist.html");
    const mod = "https://www.curseforge.com/minecraft/mc-mods/packyard-test-mod";
    writeFileSync(from, `${readFileSync(from, "utf8")}<a href="${mod}">Test mod (by me)</a>`);
    const changed = join(shared, "Changed.zip");
    execFileSync(tar, ["-a", "-cf", changed, "-C", folder, "manifest.json", "modlist.html", "overrides"]);
    await button("Your packs").click();
    await button("Import a pack").click();
    chooseFile(changed);
    await page.getByText("1 file is missing").waitFor();
    const copy = packIds().find((name) => name !== id);
    assert.deepEqual(modsIn(copy), modsIn(id));
    await page.screenshot({ path: join(screenshots, "missing.png") });

    const jar = join(shared, "test-mod.jar");
    const info = join(folder, "fabric.mod.json");
    writeFileSync(info, JSON.stringify({ schemaVersion: 1, id: "testmod", version: "1.0.0" }));
    execFileSync(tar, ["-a", "-cf", `${jar}.zip`, "-C", folder, "fabric.mod.json"]);
    renameSync(`${jar}.zip`, jar);
    await button("Choose the file for Test mod").click();
    chooseFile(jar);
    await page.getByText("Test mod was added").waitFor();
    assert.ok(modsIn(copy).includes("test-mod.jar"));
    assert.equal(await page.getByText("1 file is missing").count(), 0);

    await button("More for this pack").click();
    await button("Delete").click();
    await button("Delete pack").click();
    await button("Import a pack").waitFor();
    await until("the copy to be deleted", () => !existsSync(join(packs, copy)));
    await button("Open pack").click();
  });

  await t.test("make a server, without the mods only players need", async () => {
    const file = join(shared, "First pack server.zip");
    const tar = join(process.env.SystemRoot, "System32", "tar.exe");
    await button("More for this pack").click();
    await button("Export").click();
    await button("Server pack").click();
    chooseFile(file);
    const dialog = page.getByRole("dialog", { name: "The server for First pack is ready" });
    await dialog.getByText("Mod Menu", { exact: true }).waitFor();
    await page.screenshot({ path: join(screenshots, "server.png") });
    await dialog.getByRole("button", { name: "Close" }).click();
    const only = execFileSync(tar, ["-tf", file]).toString();
    assert.match(only, /^mods\/fabric-api/m);
    assert.doesNotMatch(only, /modmenu|start\.bat|fabric-server/);

    const hosted = join(shared, "Hosted server.zip");
    await button("More for this pack").click();
    await button("Export").click();
    await page.getByLabel("Make the server pack ready to host on this PC").check();
    await button("Server pack").click();
    chooseFile(hosted);
    await dialog.getByText("open start.bat", { exact: false }).waitFor();
    await dialog.getByRole("button", { name: "Close" }).click();
    const inside = execFileSync(tar, ["-tf", hosted]).toString();
    assert.match(inside, /^start\.bat/m);
    assert.match(inside, /^mods\/fabric-api/m);
    assert.doesNotMatch(inside, /modmenu/);
  });

  await t.test("explain that the official launcher is missing", async () => {
    await button("Play").click();
    await page.getByText("The Minecraft Launcher isn't installed", { exact: false }).waitFor();
  });

  await t.test("hand the pack to the official launcher", async () => {
    mkdirSync(minecraft);
    writeFileSync(list, JSON.stringify({ profiles: {} }));
    await button("Play").click();
    await page.getByText("The Minecraft Launcher is opening", { exact: false }).waitFor();
    const entry = entries()[`modwright-${id}`];
    assert.equal(entry.gameDir.toLowerCase(), join(packs, id, "files").toLowerCase());
    const version = entry.lastVersionId;
    assert.ok(existsSync(join(minecraft, "versions", version, `${version}.json`)));
  });

  await t.test("change the settings, and hand those over too", async () => {
    const entry = () => entries()[`modwright-${id}`];
    const automatic = entry().javaArgs;
    assert.match(automatic, /^-Xmx\d+G -XX:\+UseG1GC$/);
    const setting = (name) => page.getByRole("region", { name, exact: true });
    const choose = (name) => setting(name).getByRole("button", { name: "Choose myself" }).click();

    await button("Settings").click();
    await choose("Window size");
    await page.getByLabel("Width").fill("1600");
    await page.getByLabel("Width").press("Enter");
    await page.getByLabel("Height").fill("900");
    await page.getByLabel("Height").press("Enter");
    await page.screenshot({ path: join(screenshots, "settings.png") });

    // Asks the window itself, because Playwright decides what the page thinks the system prefers.
    const shows = (theme) =>
      until(`the ${theme} theme`, async () => {
        const now = await page.evaluate(async () => [
          document.documentElement.dataset.theme,
          await window.__TAURI_INTERNALS__.invoke("plugin:window|theme", { label: "main" }),
        ]);
        return now.every((shown) => shown === theme);
      });
    await shows("dark");
    await button("Look").click();
    await button("Light").click();
    await button("Blue").click();
    await shows("light");
    await page.reload();
    await shows("light");
    await button("Settings").click();
    await button("Look").click();
    assert.equal(await button("Blue").getAttribute("aria-pressed"), "true");
    await page.screenshot({ path: join(screenshots, "light.png"), fullPage: true });
    await button("Yellow").click();
    await button("Dark").click();
    await shows("dark");

    await button("General").click();
    await setting("Packyard").getByText(/^Version \d+\.\d+\.\d+$/).waitFor();
    await button("What's new").click();
    await page.getByRole("dialog").getByRole("button", { name: "Close" }).click();
    await page.screenshot({ path: join(screenshots, "general.png") });

    await button("Packs").click();
    await button("Open pack").click();
    await button("Pack settings").click();
    // The quick search goes to the setting itself, whatever group is open.
    await page.keyboard.press("Control+k");
    await page.getByRole("combobox", { name: "Quick search" }).fill("ram");
    await page.getByRole("option", { name: /^RAM/ }).first().waitFor();
    await page.keyboard.press("Enter");
    await choose("RAM");
    await page.getByLabel("RAM in GB").fill("3");
    await page.getByText("3 GB", { exact: true }).waitFor();
    await button("General").click();
    await page.getByLabel("Pack name").fill("Renamed pack");
    await page.getByLabel("Pack name").press("Enter");
    await page.getByRole("heading", { name: "Renamed pack" }).waitFor();
    await page.getByLabel("Picture file").setInputFiles("src-tauri/icons/128x128.png");
    await button("Remove picture").waitFor();
    await button("Choose a landscape").click();
    await button("Desert").click();
    await button("Back to automatic").waitFor();
    assert.ok(existsSync(join(packs, id, "cover.json")));
    assert.ok(!existsSync(join(packs, id, "picture.jpg")));
    await page.getByLabel("Picture file").setInputFiles("src-tauri/icons/128x128.png");
    await button("Remove picture").waitFor();
    const java = page.getByRole("combobox", { name: "Java", exact: true });
    await button("Minecraft").click();
    await until("the list of Java", async () => (await java.locator("option").count()) > 1);
    await java.selectOption({ index: 1 });
    await page.screenshot({ path: join(screenshots, "pack-settings.png"), fullPage: true });

    const old = entry().icon;
    await button("Play").click();
    await until("the settings to reach the launcher", () => entry().name === "Renamed pack");
    assert.equal(entry().javaArgs, "-Xmx3G -XX:+UseG1GC");
    assert.deepEqual(entry().resolution, { width: 1600, height: 900 });
    assert.ok(existsSync(entry().javaDir), entry().javaDir);
    assert.notEqual(entry().icon, old);

    // Back to how it was, which the rest of this test counts on.
    await java.selectOption({ index: 0 });
    await button("Minecraft").click();
    await setting("RAM").getByRole("button", { name: "Use the setting for all packs" }).click();
    await button("General").click();
    await button("Remove picture").click();
    await button("Choose a picture").waitFor();
    await page.getByLabel("Pack name").fill("First pack");
    await page.getByLabel("Pack name").press("Enter");
    await page.getByRole("heading", { name: "First pack" }).waitFor();
    await button("Play").click();
    await until("the old settings to be back", () => entry().name === "First pack");
    assert.equal(entry().javaArgs, automatic);
    assert.equal(entry().javaDir, undefined);
    assert.equal(entry().icon, old);
  });

  await t.test("change a mod's settings, and undo that", async () => {
    const config = join(packs, id, "files", "config");
    const file = join(config, "modmenu.json");
    const before = '{\r\n  "count_children": true,\r\n  "mods_shown": 5\r\n}\r\n';
    mkdirSync(config, { recursive: true });
    writeFileSync(file, before);
    const now = () => readFileSync(file, "utf8");
    await button("Mod settings").click();
    await page.getByRole("searchbox").fill("mod menu children");
    await page.getByRole("switch", { name: "Count children" }).click();
    await until("the setting to change", () => now() === before.replace("true", "false"));
    await page.getByRole("searchbox").fill("");
    await button("Edit modmenu.json as text").click();
    const text = page.getByLabel("Text of the file");
    await text.fill('{ "mods_shown": }');
    await button("Save").click();
    await page.getByText("Something is wrong at line 1", { exact: false }).waitFor();
    await text.fill('{\n  "mods_shown": 9\n}');
    await button("Save").click();
    await until("the text to be saved", () => now() === '{\r\n  "mods_shown": 9\r\n}');
    await page.screenshot({ path: join(screenshots, "mod-settings.png") });
    await button("Undo").click();
    await until("the text to be undone", () => now() === before.replace("true", "false"));
    await button("Undo").click();
    await until("the setting to be undone", () => now() === before);
    await page.locator("button:disabled", { hasText: "Undo" }).waitFor();
    rmSync(file);
  });

  await t.test("repair a pack with damaged and missing files", async () => {
    const mods = join(packs, id, "files", "mods");
    const names = modsIn(id);
    const [menu, api] = ["modmenu", "fabric-api"].map((start) =>
      join(mods, names.find((name) => name.startsWith(start))),
    );
    const good = readFileSync(menu);
    writeFileSync(menu, good.subarray(0, 1000));
    rmSync(api);
    const own = join(mods, "own.jar");
    writeFileSync(own, "half a mod");
    await button("Your packs").click();
    await button("Open pack").click();
    await button("Remove own.jar").waitFor();
    await button("Pack settings").click();
    await button("Files").click();
    await button("Check this pack").click();
    await page.getByText(/^Repaired .*Mod Menu/).waitFor();
    assert.ok(readFileSync(menu).equals(good));
    assert.ok(existsSync(api));
    await page.getByText("You added it yourself", { exact: false }).waitFor();
    await page.screenshot({ path: join(screenshots, "repair.png"), fullPage: true });

    const again = join(shared, "again.jar");
    copyFileSync(menu, again);
    await button("Choose the file for own.jar").click();
    chooseFile(again);
    await until("the chosen file to be there", () => readFileSync(own).equals(good));
    await button("Choose the file for own.jar").waitFor({ state: "detached" });
    await button("Check this pack").click();
    await page.getByText(/^All \d+ files are fine/).waitFor();
    assert.deepEqual(modsIn(id), [...names, "own.jar"].sort());

    await page.getByRole("button", { name: /^In this pack/ }).click();
    await page.getByLabel("Search in this pack").fill("own.jar");
    await page.getByRole("button", { name: /^Remove / }).click();
    await page.getByRole("dialog").getByRole("button", { name: "Remove" }).click();
    await until("the file to be gone", () => !existsSync(own));
  });

  await t.test("go back to a server that was played on", async () => {
    const logs = join(packs, id, "files", "logs");
    mkdirSync(logs, { recursive: true });
    const log = join(logs, "latest.log");
    writeFileSync(log, "[00:00:01] [Render thread/INFO]: Connecting to mc.example.net, 25570\n");
    await button("Servers").click();
    await page.getByText("mc.example.net:25570", { exact: true }).waitFor();
    await page.screenshot({ path: join(screenshots, "servers.png") });
    await button("Your packs").click();
    await page.getByRole("region", { name: "Jump back in" }).waitFor();
    await page.screenshot({ path: join(screenshots, "jump-back-in.png") });
    await button("Play on mc.example.net:25570").click();
    const joining = await until("the server to reach the launcher", () => entries()["modwright-join"]);
    assert.equal(joining.name, "First pack: mc.example.net:25570");
    const version = joining.lastVersionId;
    const file = join(minecraft, "versions", version, `${version}.json`);
    const { arguments: options } = JSON.parse(readFileSync(file, "utf8"));
    assert.deepEqual(options.game.slice(-2), ["--quickPlayMultiplayer", "mc.example.net:25570"]);
    assert.notEqual(entries()[`modwright-${id}`].lastVersionId, version);

    // Playing the pack itself doesn't join the server.
    await button("Play on mc.example.net:25570").waitFor();
    await button("Play").click();
    await until("the server to be gone", () => !entries()["modwright-join"]);
    rmSync(log);
    await button("Open pack").click();
  });

  await t.test("add, rename and remove a server, and see who is on it", async () => {
    const server = await serveStatus();
    const address = `127.0.0.1:${server.address().port}`;
    const saved = () => readFileSync(join(packs, id, "files", "servers.dat"), "latin1");
    await button("Servers").click();
    await button("Add a server").click();
    await page.getByLabel("Address").fill(address);
    await page.getByLabel("Name", { exact: true }).fill("Friends");
    await button("Add").click();
    // The game's letters are pictures, so what they say is their name.
    await page.getByRole("img", { name: "2 of 20 online" }).or(page.getByText("2/20", { exact: true })).first().waitFor();
    await page.getByTitle("Amy and Bob", { exact: true }).waitFor();
    await page.getByText(/Test 1\.21\.1/).waitFor();
    assert.ok(saved().includes(address) && saved().includes("Friends"));
    await page.screenshot({ path: join(screenshots, "server-status.png") });
    await button("Edit Friends").click();
    await page.getByLabel("Name", { exact: true }).fill("Best friends");
    await button("Save").click();
    await button("Play on Best friends").waitFor();
    await button("Edit Best friends").click();
    await button("Remove server").click();
    await page.getByText("Best friends was removed").waitFor();
    assert.ok(!saved().includes(address));
    server.close();
  });

  await t.test("add a downloaded map, change it, and look for empty land", async () => {
    const map = join(shared, "Castle map");
    mkdirSync(join(map, "region"), { recursive: true });
    writeFileSync(join(map, "level.dat"), levelFile("The Castle", 7));
    const theirs = join(minecraft, "saves", "Old home");
    mkdirSync(theirs, { recursive: true });
    writeFileSync(join(theirs, "level.dat"), levelFile("Grandpa's farm", 8));
    await button("Worlds and logs").click();

    await button("From normal Minecraft").click();
    await page.getByLabel("Grandpa's farm").check();
    await page.screenshot({ path: join(screenshots, "launcher-worlds.png") });
    await button("Copy 1 world").click();
    await button("More for Grandpa's farm").waitFor();
    const copied = join(packs, id, "files", "saves", "Old home");
    assert.deepEqual(readFileSync(join(copied, "level.dat")), readFileSync(join(theirs, "level.dat")));
    rmSync(copied, { recursive: true });
    rmSync(join(minecraft, "saves"), { recursive: true });

    await button("Add a map").click();
    chooseFile(join(map, "level.dat"));
    await page.getByText("The Castle is in the worlds of", { exact: false }).waitFor();
    const world = join(packs, id, "files", "saves", "Castle map");
    assert.ok(existsSync(join(world, "level.dat")));

    await button("More for The Castle").click();
    await page.getByLabel("Name", { exact: true }).fill("My castle");
    await page.getByLabel("Difficulty").selectOption("Hard");
    await button("Save changes").click();
    await page.getByText("My castle was changed").waitFor();
    await button("More for My castle").click();
    assert.equal(await page.getByLabel("Difficulty").inputValue(), "Hard");
    await page.screenshot({ path: join(screenshots, "world-settings.png") });
    await button("Backups").click();
    await page.getByText("Before changing the world's settings").waitFor();
    await button("Make smaller").click();
    await page.getByText("There is no empty land to take out of this world.").waitFor();
    await button("Cancel").click();
    await page.getByRole("dialog").getByRole("button", { name: "Close" }).click();
    rmSync(world, { recursive: true });
    rmSync(join(packs, id, "world-backups"), { recursive: true });
    await page.getByRole("button", { name: /^In this pack/ }).click();
  });

  await t.test("close the official launcher when it is in the way", async () => {
    // Windows goes by the name of the program.
    const java = join(process.env.JAVA_HOME, "bin");
    const program = join(java, "MinecraftLauncher.exe");
    copyFileSync(join(java, "java.exe"), program);
    const open = async () => {
      launcher = spawn(program, ["tests/windows/FakeGame.java"]);
      const closed = new Promise((resolve) => launcher.once("exit", resolve));
      await opened(launcher);
      return { closed };
    };
    // It has the pack from before something was changed.
    const old = JSON.parse(readFileSync(list, "utf8"));
    old.profiles[`modwright-${id}`].name = "Old name";
    writeFileSync(list, JSON.stringify(old));
    const { closed } = await open();
    await button("Play").click();
    const question = page.getByRole("dialog", { name: "Close the Minecraft Launcher?" });
    await question.waitFor();
    await page.screenshot({ path: join(screenshots, "close-launcher.png") });
    await question.getByRole("button", { name: "Cancel" }).click();
    assert.equal(launcher.exitCode, null, "it stays open until the player agrees");
    const before = entries()[`modwright-${id}`].lastUsed;

    await button("Play").click();
    await button("Close it and play").click();
    assert.equal(await closed, 0, "the launcher closed by itself and wasn't killed");
    await until("the pack to be handed over", () => {
      return entries()[`modwright-${id}`].lastUsed !== before;
    });
    await button("Play").waitFor();

    // It knows the pack now, so it can stay open.
    const again = await open();
    await button("Play").click();
    await page.getByText("The Minecraft Launcher was open already", { exact: false }).waitFor();
    assert.equal(await question.count(), 0);
    assert.equal(launcher.exitCode, null);
    launcher.kill();
    await again.closed;
  });

  await t.test("show Playing, and stop the game", async () => {
    const { gameDir } = entries()[`modwright-${id}`];
    const before = memory();
    game = spawn("java", ["tests/windows/FakeGame.java", "--gameDir", gameDir]);
    const closed = new Promise((resolve) => game.once("exit", resolve));
    await page.getByText("Playing", { exact: true }).waitFor();
    await opened(game);
    await page.screenshot({ path: join(screenshots, "playing.png") });

    // The game can use the memory that the window doesn't need meanwhile.
    show(6);
    await until("the window to give memory back", () => memory() < 0.7 * before);
    show(9);

    // The game still counts as running on every other page.
    await button("Skins").click();
    await page.getByRole("heading", { name: "Your skins" }).waitFor();
    await button("Packs").click();
    await page.getByText("Playing", { exact: true }).waitFor();
    await page.screenshot({ path: join(screenshots, "playing-library.png") });
    await button("Open pack").click();

    // Its files are in use, so nothing may change them now.
    await button("Updates").click();
    await button("Back up now").click();
    await page.getByText("Close Minecraft first", { exact: false }).waitFor();
    const mods = modsIn(id);
    await button("More for this pack").click();
    await button("Delete").click();
    await button("Delete pack").click();
    await button("Stop").waitFor();
    assert.deepEqual(modsIn(id), mods);

    await button("Stop").click();
    await button("Play").waitFor();
    assert.equal(await closed, 0, "the game closed by itself and wasn't killed");
  });

  await t.test("stop a game that is still loading", async () => {
    const { gameDir } = entries()[`modwright-${id}`];
    const loading = ["--loading", "5"];
    game = spawn("java", ["tests/windows/FakeGame.java", "--gameDir", gameDir, ...loading]);
    const closed = new Promise((resolve) => game.once("exit", resolve));
    await button("Stop").click();
    await button("Play").waitFor();
    assert.equal(await closed, 0, "it closed as soon as it had a window");
  });

  await t.test("measure how fast the running game is", async () => {
    const { gameDir } = entries()[`modwright-${id}`];
    // A stand-in that shows frames the way the game does.
    const classes = join(shared, "frames");
    execFileSync("javac", ["-d", classes, "tests/windows/FakeGame.java", "tests/windows/GLFW.java"]);
    game = spawn("java", ["-cp", classes, "FakeGame", "--gameDir", gameDir, "--frames"]);
    const closed = new Promise((resolve) => game.once("exit", resolve));
    await opened(game);
    await page.getByRole("button", { name: /^In this pack/ }).click();
    await button("More for this list").click();
    await button("Measure speed").click();
    const dialog = page.getByRole("dialog");
    await dialog.getByRole("button", { name: "Measure", exact: true }).click();
    // It takes a minute.
    await dialog.getByText(/^\d+ FPS$/).waitFor({ timeout: 150_000 });
    await page.screenshot({ path: join(screenshots, "speed.png") });
    await dialog.getByRole("button", { name: "Close" }).click();
    await button("Stop").click();
    await button("Play").waitFor();
    await closed;
  });

  await t.test("put a world back, look at a screenshot, and copy a clean log", async () => {
    const files = join(packs, id, "files");
    const region = join(files, "saves", "Home", "region", "r.0.0.mca");
    for (const folder of [join("saves", "Home", "region"), "screenshots", "logs"]) {
      mkdirSync(join(files, folder), { recursive: true });
    }
    writeFileSync(join(files, "saves", "Home", "level.dat"), "not a real one");
    writeFileSync(region, "old");
    copyFileSync(
      join("src-tauri", "icons", "128x128.png"),
      join(files, "screenshots", "2026-12-23_10.00.00.png"),
    );
    writeFileSync(
      join(files, "logs", "latest.log"),
      `[10:00:00] [main/INFO]: In ${homedir()}\\Packyard\n[10:30:00] [main/WARN]: Bye\n`,
    );

    await button("Worlds and logs").click();
    await page.getByText("Played for 30 minutes", { exact: false }).waitFor();
    await button("More for Home").click();
    await button("Backups").click();
    await button("Back up now").click();
    await page.getByText("Home was backed up").waitFor();
    writeFileSync(region, "new");
    await button("More for Home").click();
    await button("Backups").click();
    await page.getByRole("button", { name: /^Go back to/ }).click();
    await button("Go back").click();
    await page.getByText("Home is back to how it was", { exact: false }).waitFor();
    assert.equal(readFileSync(region, "utf8"), "old");

    const zip = join(shared, "Home.zip");
    await button("More for Home").click();
    await button("Save as zip").click();
    chooseFile(zip);
    await page.getByText("Home was saved as a zip", { exact: false }).waitFor();
    assert.ok(existsSync(zip));

    await button("More for Home").click();
    await button("Delete world").click();
    await button("Delete world").click();
    await page.getByText("Home was moved to the Recycle Bin").waitFor();
    assert.ok(!existsSync(region));
    // The newest backup is the world as it was before going back.
    await button("Bring back Home").click();
    await page.getByRole("button", { name: /^Bring back to/ }).first().click();
    await button("Bring back").click();
    await button("Play Home").waitFor();
    assert.equal(readFileSync(region, "utf8"), "new");

    await page.getByRole("button", { name: /^Screenshot of/ }).click();
    // The picture is drawn at its own size once it is loaded.
    await page.locator('.wide-dialog canvas[width="128"]').waitFor();
    // A notice has a Close button too.
    await page.getByRole("dialog").getByRole("button", { name: "Close" }).click();
    await page.screenshot({ path: join(screenshots, "worlds.png"), fullPage: true });

    await button("Read Last game").click();
    await page.getByLabel("Log", { exact: true }).getByText("Bye").waitFor();
    await page.screenshot({ path: join(screenshots, "log.png") });
    await button("Copy to share").click();
    await button("Copied").waitFor();
    const clipboard = execFileSync("powershell", ["-NoProfile", "-Command", "Get-Clipboard -Raw"]);
    assert.match(clipboard.toString(), /Users\\\(user\)\\Packyard/);
    await page.getByRole("dialog").getByRole("button", { name: "Close" }).click();
  });

  await t.test("try a mod, play with it, and undo it", async () => {
    const title = "Roughly Enough Items (REI)";
    const folder = join(packs, id);
    const files = () => JSON.parse(readFileSync(join(folder, "pack.json"), "utf8")).files;
    const log = join(folder, "files", "logs", "latest.log");
    const [filesBefore, modsBefore, logBefore] = [files(), modsIn(id), readFileSync(log)];

    await button("Add more").click();
    await page.getByRole("searchbox").fill("Roughly Enough Items");
    await button(`Try ${title}`).click();
    await button(`Undo ${title}`).waitFor();
    await page.getByText("On trial. Play to see if you like it.").waitFor();
    const added = files().filter((f) => !filesBefore.some((old) => old.path === f.path));
    assert.ok(added.length > 1, "it brought other mods along");
    assert.equal(modsIn(id).length, modsBefore.length + added.length);
    await page.screenshot({ path: join(screenshots, "trial.png") });

    game = spawn("java", ["tests/windows/FakeGame.java", "--gameDir", join(folder, "files")]);
    const closed = new Promise((resolve) => game.once("exit", resolve));
    await page.getByText("Playing", { exact: true }).waitFor();
    // The app looks again when the player comes back to it.
    await page.evaluate(() => window.dispatchEvent(new Event("focus")));
    await page.getByText("On trial. You're playing with it now.").waitFor();
    // The stand-in game doesn't write these itself.
    writeFileSync(log, "[11:00:00] [Render thread/INFO]: Sound engine started\n");
    writeFileSync(join(folder, "files", "saves", "Home", "level.dat"), "not a real one");
    await opened(game);
    await button("Stop").click();
    await closed;

    const question = page.getByRole("dialog", { name: `Keep ${title}?` });
    await question.waitFor();
    const reasons = () =>
      readdirSync(join(folder, "world-backups"))
        .filter((name) => !name.startsWith("."))
        .map((name) => readFileSync(join(folder, "world-backups", name, "backup.json"), "utf8"));
    await until("the worlds to be backed up after playing", () =>
      reasons().some((text) => text.includes("After you played")),
    );
    await page.screenshot({ path: join(screenshots, "keep-or-undo.png") });
    await question.getByRole("button", { name: "Undo" }).click();
    const undo = page.getByRole("dialog", { name: `Undo ${title}?` });
    await undo.getByText("You played Home with it", { exact: false }).waitFor();
    await undo.getByRole("checkbox", { name: /^Back up this world first/ }).check();
    await page.screenshot({ path: join(screenshots, "undo-trial.png") });
    await undo.getByRole("button", { name: "Undo" }).click();
    await page.getByText("Home backed up.", { exact: false }).waitFor();

    assert.deepEqual(files(), filesBefore);
    assert.deepEqual(modsIn(id), modsBefore);
    await button(`Undo ${title}`).waitFor({ state: "detached" });
    const backups = readdirSync(join(folder, "world-backups")).map((name) =>
      readFileSync(join(folder, "world-backups", name, "backup.json"), "utf8"),
    );
    assert.ok(backups.some((text) => text.includes(`Before removing ${title}`)), backups.join());
    writeFileSync(log, logBefore);
  });

  await t.test("find that screenshot, and clean up old backups and loaders", async () => {
    await button("Screenshots").click();
    await page.getByRole("button", { name: /^Screenshot of .* in / }).click();
    await page.locator('.wide-dialog canvas[width="128"]').waitFor();
    await page.mouse.click(5, 300);
    await page.getByRole("dialog").waitFor({ state: "detached" });

    // Joining a server left another unused one behind earlier.
    // One that Packyard installed for a pack that is gone, and one that is not ours.
    const versions = join(minecraft, "versions");
    const inUse = entries()[`modwright-${id}`].lastVersionId;
    const [ours, theirs] = ["quilt-loader-0.1-1.21.1", "quilt-loader-0.2-1.21.1"];
    for (const version of [ours, theirs]) {
      mkdirSync(join(versions, version));
      writeFileSync(join(versions, version, `${version}.json`), "{}");
    }
    writeFileSync(join(versions, ours, "packyard-made"), "");

    const backups = join(packs, id, "world-backups");
    assert.ok(readdirSync(backups).length > 0);
    await button("Settings").click();
    await button("General").click();
    await button("Open storage").click();
    const pack = page.getByRole("region", { name: "First pack" });
    await pack.locator("summary").click();
    // Every world that was there when the game stopped has one.
    for (const box of await pack.getByRole("checkbox", { name: /^(Home|World)\b/ }).all()) await box.check();
    await page.screenshot({ path: join(screenshots, "storage.png"), fullPage: true });
    await page.getByRole("button", { name: /^Delete \d+ backups? \(/ }).click();
    await page.getByRole("dialog").getByRole("button", { name: /^Delete backup/ }).click();
    await until("the backups to be deleted", () => readdirSync(backups).length === 0);
    assert.ok(existsSync(join(packs, id, "files", "saves", "Home", "level.dat")));

    await page.getByRole("button", { name: /^Delete (it|all \d+) \(/ }).click();
    await button("Delete versions").click();
    await until("the loader to be deleted", () => !existsSync(join(versions, ours)));
    assert.ok(existsSync(join(versions, theirs)));
    assert.ok(existsSync(join(versions, inUse)));

    await button("Packs").click();
    await button("Open pack").click();
    // The pack says it too. Its own backups are still there.
    const taken = page.locator(".pack-size");
    await taken.getByText(/^\d+(\.\d)? [KMG]B$/).waitFor();
    const legend = taken.locator(".stored-parts");
    await legend.getByText(/^Mods \d/).waitFor();
    await legend.getByText("Worlds less than 1 MB").waitFor();
    assert.ok(readdirSync(join(packs, id, "backups")).length > 0);
    await legend.getByText(/^Backups /).waitFor();
    await page.screenshot({ path: join(screenshots, "pack-size.png") });
  });

  await t.test("update an old mod, see a crash, and undo it", async () => {
    // Swaps Mod Menu for the first version that was made for this Minecraft.
    const query = new URLSearchParams({ loaders: '["fabric"]', game_versions: '["1.21.1"]' });
    const answer = await fetch(`https://api.modrinth.com/v2/project/modmenu/version?${query}`);
    const old = (await answer.json()).at(-1);
    const file = old.files.find((f) => f.primary) ?? old.files[0];
    const folder = join(packs, id);
    const mods = join(folder, "files", "mods");
    const saved = JSON.parse(readFileSync(join(folder, "pack.json"), "utf8"));
    const entry = saved.files.find((f) => f.title === "Mod Menu");
    const newest = entry.path.replace("mods/", "");
    rmSync(join(mods, newest));
    const jar = await fetch(file.url);
    writeFileSync(join(mods, file.filename), Buffer.from(await jar.arrayBuffer()));
    Object.assign(entry, {
      path: `mods/${file.filename}`,
      version_number: old.version_number,
      version_id: old.id,
      url: file.url,
      sha1: file.hashes.sha1,
      sha512: file.hashes.sha512,
      size: file.size,
      dependencies: old.dependencies,
    });
    writeFileSync(join(folder, "pack.json"), JSON.stringify(saved));

    // Packyard hasn't seen these changes, so start it afresh: it may hold an older check.
    await page.reload();
    await button("Open pack").click();
    await button("Updates").click();
    // The check starts by itself if the library had already seen an update.
    const check = button("Check for updates");
    await check.or(page.getByLabel("Update Mod Menu")).first().waitFor();
    if (await check.isVisible()) await check.click();
    await page.getByLabel("Update Mod Menu").check();
    // Iris can hold Sodium on an older version, and then that has an update too.
    for (const box of await page.getByLabel(/^Update (?!Mod Menu$)/).all()) {
      if ((await box.getAttribute("type")) !== "checkbox") continue;
      t.diagnostic(`${await box.getAttribute("aria-label")}, chosen: ${await box.isChecked()}`);
      await box.uncheck();
    }
    await page.screenshot({ path: join(screenshots, "updates.png") });
    await page.getByRole("button", { name: "Update 1 selected" }).click();
    await page.getByText("Before updating Mod Menu").waitFor();
    assert.ok(existsSync(join(mods, newest)));
    assert.ok(!existsSync(join(mods, file.filename)));

    mkdirSync(join(folder, "files", "logs"), { recursive: true });
    writeFileSync(
      join(folder, "files", "logs", "latest.log"),
      "Could not execute entrypoint stage 'client' due to errors, provided by 'modmenu' at 'x'!",
    );
    await page.evaluate(() => window.dispatchEvent(new Event("focus")));
    await page.getByText("The most likely cause is Mod Menu").waitFor();
    await page.screenshot({ path: join(screenshots, "crash.png") });
    await button("Undo last update").click();
    await page.getByRole("dialog").getByRole("button", { name: "Go back" }).click();
    await page.getByText("Before going back to a backup").waitFor();
    assert.ok(existsSync(join(mods, file.filename)));
    assert.ok(!existsSync(join(mods, newest)));
  });

  await t.test("make the pack faster, and undo it", async () => {
    const before = modsIn(id);
    await page.getByRole("button", { name: /^In this pack/ }).click();
    await button("More for this list").click();
    await button("Make it faster").click();
    const dialog = page.getByRole("dialog");
    // The shader already brought Sodium along.
    await dialog.getByRole("checkbox", { name: "Lithium", exact: true }).waitFor();
    await page.screenshot({ path: join(screenshots, "faster.png") });
    assert.deepEqual(modsIn(id), before, "nothing is added before the player agrees");
    await dialog.getByRole("button", { name: /^Add \d+ selected$/ }).click();
    await page.getByText("You can undo it under Updates", { exact: false }).waitFor();
    assert.ok(modsIn(id).some((name) => name.startsWith("lithium")), modsIn(id).join());

    await button("Updates").click();
    const row = page.getByRole("listitem").filter({ hasText: "Before making it faster" });
    await row.getByRole("button", { name: /^Go back/ }).click();
    await dialog.getByRole("button", { name: "Go back" }).click();
    await until("the mods to be gone", () => modsIn(id).join() === before.join());

    // Name a backup, and delete it.
    const folder = join(packs, id, "backups");
    await row.getByRole("button", { name: /^Name the backup/ }).click();
    await dialog.getByLabel("Name").fill("My own name");
    await dialog.getByRole("button", { name: "Save name" }).click();
    const named = page.getByRole("listitem").filter({ hasText: "My own name" });
    await named.waitFor();
    await page.screenshot({ path: join(screenshots, "backups.png") });
    const count = readdirSync(folder).length;
    await named.getByRole("button", { name: /^Delete the backup/ }).click();
    await dialog.getByRole("button", { name: "Delete backup" }).click();
    await until("the backup to be gone", () => readdirSync(folder).length === count - 1);
  });

  await t.test("explain a crash without an update, unless the player doesn't want that", async () => {
    const log = join(packs, id, "files", "logs", "latest.log");
    const before = modsIn(id);
    const menu = before.find((name) => name.startsWith("modmenu"));
    const blame =
      "Could not execute entrypoint stage 'client' due to errors, provided by 'modmenu' at 'x'!";
    const lookAgain = () => page.evaluate(() => window.dispatchEvent(new Event("focus")));
    const crash = page.getByRole("region", { name: "Crash" });
    const isOff = page.getByText("Mod Menu is off.", { exact: false });

    writeFileSync(log, blame);
    await lookAgain();
    await crash.getByText("The most likely cause is Mod Menu.").waitFor();
    await page.screenshot({ path: join(screenshots, "crash-explained.png") });
    await crash.getByRole("button", { name: "Switch Mod Menu off" }).click();
    await isOff.waitFor();
    await crash.waitFor({ state: "detached" });
    assert.ok(modsIn(id).includes(`${menu}.disabled`), modsIn(id).join());
    await page.getByRole("button", { name: /^In this pack/ }).click();
    await page.getByRole("switch", { name: "Use Mod Menu", exact: true }).click();
    await until("Mod Menu to be on", () => modsIn(id).join() === before.join());

    // Out of memory, which is solved in the pack's settings.
    writeFileSync(log, "java.lang.OutOfMemoryError: Java heap space\nCrash report saved to: x");
    await lookAgain();
    await crash.getByText("It ran out of memory", { exact: false }).waitFor();

    const explain = async (on) => {
      await button("Settings").click();
      await button("General").click();
      const box = page.getByRole("checkbox", { name: "Explain crashes" });
      await box.setChecked(on);
      await until("the setting to be saved", () => {
        const file = join(packs, "..", "crashes.json");
        return existsSync(file) && JSON.parse(readFileSync(file, "utf8")).explain === on;
      });
      if (!on) await page.screenshot({ path: join(screenshots, "crash-setting.png"), fullPage: true });
      await button("Packs").click();
      await button("Open pack").click();
      await page.getByRole("button", { name: /^In this pack/ }).waitFor();
      await lookAgain();
    };
    await explain(false);
    await button("More for this list").waitFor();
    assert.equal(await crash.count(), 0);
    await explain(true);
    await crash.getByRole("button", { name: "Hide" }).click();
    await crash.waitFor({ state: "detached" });
    // Finding the broken mod starts with the one that a crash points at.
    writeFileSync(log, blame);
  });

  await t.test("find the mod that breaks the pack, and get everything back", async () => {
    // The last game crashed on Mod Menu, so that one goes off first.
    const files = join(packs, id, "files");
    const world = (name) => join(files, "saves", name, "region", "r.0.0.mca");
    mkdirSync(join(files, "saves", "Farm", "region"), { recursive: true });
    writeFileSync(join(files, "saves", "Farm", "level.dat"), "not a real one");
    writeFileSync(world("Farm"), "cows");
    const home = readFileSync(world("Home"), "utf8");
    const before = modsIn(id);
    const menu = before.find((name) => name.startsWith("modmenu"));

    await page.getByRole("button", { name: /^In this pack/ }).click();
    await button("More for this list").click();
    await button("Find the broken mod").click();
    await page.getByLabel("Try it in").selectOption("Home");
    await page.screenshot({ path: join(screenshots, "find-broken-mod.png") });
    await button("Start").click();
    await page.getByText("Try 1", { exact: true }).waitFor();
    assert.deepEqual(modsIn(id), before.filter((name) => name !== menu));
    assert.deepEqual(readdirSync(join(files, "saves")), ["Home"], "other worlds are put away");

    // It is still going on after closing the app.
    await close();
    await open();
    await button("Open pack").click();
    await page.getByText("Try 1", { exact: true }).waitFor();
    const { gameDir, lastUsed } = entries()[`modwright-${id}`];
    await button("Play").click();
    await until("the try to be handed over", () => {
      return entries()[`modwright-${id}`].lastUsed !== lastUsed;
    });

    // The game is started from the official launcher, and nothing moves meanwhile.
    game = spawn("java", ["tests/windows/FakeGame.java", "--gameDir", gameDir]);
    await page.getByText("Playing", { exact: true }).waitFor();
    await opened(game);
    writeFileSync(world("Home"), "holes");
    await button("Yes, still broken").click();
    await page.getByText("It is using this pack", { exact: false }).waitFor();
    assert.equal(readFileSync(world("Home"), "utf8"), "holes");
    await page.screenshot({ path: join(screenshots, "broken-mod-try.png"), fullPage: true });
    await button("Stop").click();
    await button("Play").waitFor();

    await button("No, it's fine").click();
    await page.getByRole("heading", { name: "Mod Menu breaks this pack" }).waitFor();
    await page.screenshot({ path: join(screenshots, "broken-mod-found.png"), fullPage: true });
    await button("Switch it off").click();
    await page.getByText("Everything else is back as it was", { exact: false }).waitFor();
    const expected = before.map((name) => (name === menu ? `${menu}.disabled` : name));
    assert.deepEqual(modsIn(id), expected.sort());
    assert.equal(readFileSync(world("Home"), "utf8"), home);
    assert.equal(readFileSync(world("Farm"), "utf8"), "cows");

    await page.getByRole("switch", { name: "Use Mod Menu", exact: true }).click();
    await until("Mod Menu to be on", () => modsIn(id).join() === before.join());
    rmSync(join(files, "saves", "Farm"), { recursive: true });
  });

  await t.test("make a copy for another Minecraft version, and change that one back", async () => {
    const move = async (version) => {
      await button("Change version").click();
      await page.getByLabel("Minecraft version").selectOption(version);
      await button("Check mods").click();
      await button("Make a copy").waitFor();
      await page.screenshot({ path: join(screenshots, `change-to-${version}.png`) });
    };
    const saved = (pack) => JSON.parse(readFileSync(join(packs, pack, "pack.json"), "utf8"));
    const before = modsIn(id);
    await move("1.21.4");
    await button("Make a copy").click();
    await button("Make the copy").click();
    await page.getByText("First pack 1.21.4 was made", { exact: false }).waitFor();
    const copy = readdirSync(packs).find((name) => name !== id && !name.startsWith("."));
    assert.equal(saved(copy).minecraft, "1.21.4");
    assert.ok(modsIn(copy).some((name) => name.startsWith("modmenu")), modsIn(copy).join());
    assert.equal(saved(id).minecraft, "1.21.1");
    assert.deepEqual(modsIn(id), before);

    await move("1.21.1");
    await button("Change this pack").click();
    await button("Change First pack 1.21.4").click();
    await page.getByText("is now on Fabric 1.21.1", { exact: false }).waitFor();
    assert.equal(saved(copy).minecraft, "1.21.1");
    await button("Updates").click();
    await page.getByText("Before changing to Fabric 1.21.1").waitFor();

    await button("More for this pack").click();
    await button("Delete").click();
    await button("Delete pack").click();
    await until("the copy to be deleted", () => !existsSync(join(packs, copy)));
    await button("Open pack").click();
  });

  await t.test("copy a player's skin and paint on it", async () => {
    await button("Skins").click();
    await button("Copy a player").first().click();
    await page.getByLabel("Player name").fill("jeb_");
    await button("Copy skin").click();
    await button("Paint").waitFor();
    await page.screenshot({ path: join(screenshots, "skins.png") });
    const [skin] = readdirSync(skins);
    const image = join(skins, skin, "skin.png");
    const before = readFileSync(image);
    await button("Paint").click();
    const player = await page.locator(".model canvas").boundingBox();
    await page.mouse.click(player.x + player.width / 2, player.y + player.height / 2);
    await page.getByText("Saved", { exact: true }).waitFor();
    assert.notDeepEqual(readFileSync(image), before);
    await page.screenshot({ path: join(screenshots, "skin-editor.png") });
  });

  await t.test("make a skin, paint it, undo that, and save it for Minecraft", async () => {
    await button("Your skins").click();
    const old = readdirSync(skins);
    await button("New skin").click();
    await page.getByRole("dialog").getByLabel("Name").fill("Test skin");
    await button("Start painting").click();
    await page.getByRole("heading", { name: "Test skin" }).waitFor();
    const mine = readdirSync(skins).find((name) => !old.includes(name));
    const image = join(skins, mine, "skin.png");
    const before = readFileSync(image);
    const player = await page.locator(".model canvas").boundingBox();
    await page.mouse.click(player.x + player.width / 2, player.y + player.height / 2);
    await until("the paint to be saved", () => !readFileSync(image).equals(before));
    await button("Undo").click();
    await until("the undo to be saved", () => readFileSync(image).equals(before));

    await button("Your skins").click();
    await button("Use in Minecraft").click();
    await button("Save skin file").click();
    const file = join(shared, "Test skin.png");
    chooseFile(file);
    await page.getByText("Saved as Test skin.png").waitFor();
    assert.deepEqual(readFileSync(file), before);
    await button("Done").click();
  });

  await t.test("install over the old version, and keep everything", async () => {
    const mods = modsIn(id);
    await close();
    // Played while Packyard was closed, so it backs this up when it opens.
    const played = join(packs, id, "files", "saves", "Meanwhile");
    mkdirSync(played, { recursive: true });
    writeFileSync(join(played, "level.dat"), levelFile("Meanwhile", 9));
    install();
    await open();
    await page.getByRole("heading", { name: "First pack" }).waitFor();
    assert.deepEqual(modsIn(id), mods);
    const backups = join(packs, id, "world-backups");
    const missed = await until("a backup of the world", () =>
      existsSync(backups) &&
      readdirSync(backups).find((name) =>
        !name.startsWith(".") && existsSync(join(backups, name, "saves", "Meanwhile", "level.dat")),
      ),
    );
    rmSync(join(backups, missed), { recursive: true });
    rmSync(played, { recursive: true });
    await page.screenshot({ path: join(screenshots, "library.png") });
    await button("Skins").click();
    await button("Test skin").waitFor();
    assert.ok(entries()[`modwright-${id}`]);
  });

  await t.test("show the open window when Packyard is opened again", async () => {
    const work = join(packs, ".tmp-unfinished");
    mkdirSync(work);
    const second = spawn(join(installed, "packyard.exe"));
    const code = await Promise.race([
      new Promise((resolve) => second.once("exit", resolve)),
      sleep(20_000, "still open"),
    ]);
    second.kill();
    assert.equal(code, 0);
    assert.ok(existsSync(work), "unfinished work of the first window is left alone");
    rmSync(work, { recursive: true });
    assert.equal(app.exitCode, null);
  });

  await t.test("play a pack from its desktop shortcut", async () => {
    await button("Packs").click();
    await button("Open pack").click();
    await button("Pack settings").click();
    await button("Add to desktop").click();
    await button("Remove from desktop").waitFor();
    await page.screenshot({ path: join(screenshots, "shortcut.png") });
    assert.ok(existsSync(shortcut), "the shortcut is on the desktop");

    const before = entries()[`modwright-${id}`].lastUsed;
    await button("Skins").click();
    doubleClick(shortcut);
    await page.getByText("The Minecraft Launcher is opening", { exact: false }).waitFor();
    assert.notEqual(entries()[`modwright-${id}`].lastUsed, before);

    // The same, when Packyard isn't open yet.
    await close();
    doubleClick(shortcut);
    await connect();
    await page.getByText("The Minecraft Launcher is opening", { exact: false }).waitFor();
  });

  await t.test("play a world, and see what is known about it", async () => {
    const home = join(packs, id, "files", "saves", "Home");
    mkdirSync(home, { recursive: true });
    writeFileSync(join(home, "level.dat"), levelFile("My house", 4815162342108));
    const joining = () => entries()["modwright-join"];

    await button("Worlds and logs").click();
    await button("Play My house").click();
    const { name, lastVersionId, lastUsed } = await until("the world to reach the launcher", joining);
    assert.equal(name, "First pack: My house");
    const file = join(minecraft, "versions", lastVersionId, `${lastVersionId}.json`);
    const { arguments: options } = JSON.parse(readFileSync(file, "utf8"));
    assert.deepEqual(options.game.slice(-2), ["--quickPlaySingleplayer", "Home"]);

    await button("More for My house").click();
    await page.getByText("4815162342108").waitFor();
    await button("Add to desktop").click();
    await button("Remove from desktop").waitFor();
    assert.ok(existsSync(worldShortcut), "the shortcut is on the desktop");
    await page.screenshot({ path: join(screenshots, "world.png") });
    await page.getByRole("dialog").getByRole("button", { name: "Close" }).click();

    // One chunk with a number in it, which isn't compressed.
    const chunk = (number) => {
      const file = Buffer.alloc(3 * 4096);
      file.writeUInt32BE((2 << 8) | 1, 0);
      const data = Buffer.from([10, 0, 0, 1, 0, 1, 97, number, 0]);
      file.writeUInt32BE(data.length + 1, 8192);
      file[8196] = 3;
      data.copy(file, 8197);
      return file;
    };
    const region = join(home, "region", "r.0.0.mca");
    mkdirSync(join(home, "region"), { recursive: true });
    writeFileSync(region, chunk(1));
    await button("More for My house").click();
    await button("Backups").click();
    await button("Back up now").click();
    await page.getByText("My house was backed up").waitFor();
    writeFileSync(region, chunk(2));
    await button("More for My house").click();
    await button("Backups").click();
    await page.getByRole("button", { name: /^Only an area of/ }).first().click();
    await page.getByLabel("Middle, X").fill("5");
    await page.getByLabel("Middle, Z").fill("-3");
    await page.screenshot({ path: join(screenshots, "only-an-area.png") });
    await button("Bring it back").click();
    await page.getByText("The area around 5, -3 is back", { exact: false }).waitFor();
    assert.deepEqual(readFileSync(region), chunk(1));

    doubleClick(worldShortcut);
    await until("the shortcut to play the world", () => joining()?.lastUsed !== lastUsed);
    await button("Packs").click();
    const recent = page.getByRole("region", { name: "Jump back in" });
    await recent.getByRole("button", { name: "Play My house" }).waitFor();
    await button("Open pack").click();
  });

  await t.test("add a data pack to a world, and remove it", async () => {
    const pack = join(packs, id);
    const inWorld = () => readdirSync(join(pack, "files", "saves", "Home", "datapacks"));
    await button("Worlds and logs").click();
    await button("More for My house").click();
    await button("Data packs").click();
    await page.getByRole("searchbox").fill("Terralith");
    await button("Add Terralith").click();
    await button("Remove Terralith").waitFor();
    assert.ok(inWorld().some((name) => /terralith/i.test(name)), inWorld().join());
    await page.screenshot({ path: join(screenshots, "data-packs.png") });

    const backups = () => readdirSync(join(pack, "world-backups")).length;
    const before = backups();
    await button("Remove Terralith").click();
    await button("Remove").click();
    await button("Remove Terralith").waitFor({ state: "detached" });
    await until("the data pack to be gone", () => !inWorld().some((n) => /terralith/i.test(n)));
    assert.equal(backups(), before + 1);
    await page.getByRole("dialog").getByRole("button", { name: "Close" }).click();
  });

  await t.test("open a world for friends, and keep others out", async () => {
    const game = join(packs, id, "files");
    const names = () => JSON.parse(readFileSync(join(game, "whitelist.json"), "utf8")).map((f) => f.name);
    await button("Play My house with friends").click();
    await page.getByText("Nobody can join yet.", { exact: false }).waitFor();
    await page.getByLabel("Minecraft name of a friend").fill("jeb_");
    await button("Add friend").click();
    await button("Remove jeb_").waitFor();
    await page.screenshot({ path: join(screenshots, "with-friends.png") });
    await page.getByRole("dialog").getByRole("button", { name: "Play", exact: true }).click();
    // The message, not the steps in the window, which is still there while it closes.
    await page.locator(".notice:not(.leaving)").getByText("choose Open to LAN", { exact: false }).waitFor();
    assert.ok(modsIn(id).some((name) => name.startsWith("e4mc")), modsIn(id).join());
    assert.match(readFileSync(join(game, "config", "e4mc", "e4mc.toml"), "utf8"), /^useWhiteList = true$/m);
    assert.deepEqual(names(), ["jeb_"]);

    await button("Play My house with friends").click();
    await button("Remove jeb_").click();
    await until("them to be off the list", () => names().length === 0);
    await button("Cancel").click();
  });

  await t.test("open a pack file that is double-clicked", async () => {
    const file = join(shared, "Friend's pack.mrpack");
    const zip = `
      Add-Type -AssemblyName System.IO.Compression.FileSystem
      $zip = [IO.Compression.ZipFile]::Open($env:PACK, "Create")
      $entry = New-Object IO.StreamWriter $zip.CreateEntry("modrinth.index.json").Open()
      $entry.Write($env:INDEX)
      $entry.Dispose()
      $zip.Dispose()`;
    const index = {
      formatVersion: 1,
      game: "minecraft",
      versionId: "3.0",
      name: "From a friend",
      files: [],
      dependencies: { minecraft: "1.21.1", "fabric-loader": "0.16.14" },
    };
    execFileSync("powershell", ["-NoProfile", "-Command", zip], {
      env: { ...process.env, PACK: file, INDEX: JSON.stringify(index) },
    });
    const count = packIds().length;
    doubleClick(file);
    await page.getByRole("heading", { name: "From a friend 3.0" }).waitFor();
    await page.screenshot({ path: join(screenshots, "opened-file.png") });
    assert.equal(packIds().length, count, "nothing is imported yet");
    await button("Import pack").click();
    await page.getByText("From a friend was imported").waitFor();
    assert.equal(packIds().length, count + 1);

    await button("Settings").click();
    await button("General").click();
    await page.getByText("Packyard opens them", { exact: false }).waitFor();
    await button("Packs").click();
  });

  await t.test("install a modpack from Modrinth", async () => {
    await button("Packyard").click();
    await button("Find packs").click();
    await page.getByLabel("Minecraft version").selectOption("1.21.1");
    await page.getByLabel("Search modpacks").fill("Fabulously Optimized");
    await button("Install Fabulously Optimized").waitFor();
    await page.screenshot({ path: join(screenshots, "find-packs.png") });

    // Cancel it first. In the page itself, because it can be done within a second.
    const before = readdirSync(packs).filter((name) => name !== ".updates").sort();
    const cancel = button("Cancel Installing Fabulously Optimized");
    await page.evaluate(async () => {
      const find = (label) => document.querySelector(`button[aria-label^="${label}"]`);
      find("Install Fabulously Optimized").click();
      find("Downloads").click();
      const label = "Cancel Installing Fabulously Optimized";
      for (let frames = 0; !find(label); frames++) {
        if (frames > 600) throw new Error("The install isn't in the list");
        await new Promise(requestAnimationFrame);
      }
      find(label).click();
    });
    await cancel.waitFor({ state: "detached" });
    await page.keyboard.press("Escape");
    const left = () => readdirSync(packs).filter((name) => name !== ".updates").sort().join();
    await until("the cancelled install to be gone", () => left() === before.join(), 120).catch(
      (error) => assert.fail(`${error.message}. Left: ${left()}, before: ${before.join()}`),
    );

    await button("Install Fabulously Optimized").click();
    // The rest of the app keeps working meanwhile.
    await button("Skins").click();
    await button("Packs").click();
    await page.getByRole("button", { name: /^Downloads/ }).click();
    await page.screenshot({ path: join(screenshots, "downloads.png") });
    await page.keyboard.press("Escape");
    await page
      .getByText("Fabulously Optimized was added", { exact: false })
      .waitFor({ timeout: 180_000 });
    await page.screenshot({ path: join(screenshots, "modpack.png") });
    const saved = packIds().map((pack) =>
      JSON.parse(readFileSync(join(packs, pack, "pack.json"), "utf8")),
    );
    assert.ok(saved.some((pack) => pack.origin?.source.kind === "modrinth"));
  });

  await t.test("give a modpack its own picture", async () => {
    const saved = () =>
      packIds().find((pack) => {
        const { origin } = JSON.parse(readFileSync(join(packs, pack, "pack.json"), "utf8"));
        return origin?.source.kind === "modrinth";
      });
    await until("its picture", () => existsSync(join(packs, saved(), "picture.jpg")));
    assert.ok(existsSync(join(packs, saved(), "icon.png")));
    await button("Packs").click();
    await page.locator(".cover.picture").first().waitFor();
    await page.screenshot({ path: join(screenshots, "modpack-picture.png") });
  });

  await t.test("open what was chosen on modrinth.com, and see who made it", async () => {
    // The way a browser opens it.
    const follow = (link) => execFileSync("powershell", ["-NoProfile", "-Command", `Start-Process '${link}'`]);
    const count = packIds().length;
    follow("modrinth://modpack/fabulously-optimized");
    await page.locator(".mod-about h1", { hasText: "Fabulously Optimized" }).waitFor();
    await button("What's in it").click();
    await page.locator(".contained button", { hasText: "Sodium" }).first().waitFor();
    await page.screenshot({ path: join(screenshots, "modpack-page.png") });
    assert.equal(packIds().length, count, "nothing is installed yet");

    follow("modrinth://mod/sodium");
    await page.locator(".mod-about h1", { hasText: "Sodium" }).waitFor();
    await page.locator(".facts .maker-link").click();
    await button("About Lithium").waitFor();
    await page.screenshot({ path: join(screenshots, "maker-page.png") });
    await page.locator(".mod-page .back").click();
    await button("Add to a pack").click();
    await page.getByRole("dialog").getByText("From a friend").first().waitFor();
    await page.screenshot({ path: join(screenshots, "which-pack.png") });
    await button("Cancel").click();

    await button("Settings").click();
    await button("General").click();
    await page.getByText("They open Packyard").waitFor();
    await button("Packs").click();
  });

  await t.test("update a whole modpack, and match it with a friend's", async () => {
    const query = new URLSearchParams({ game_versions: '["1.21.1"]' });
    const answer = await fetch(
      `https://api.modrinth.com/v2/project/fabulously-optimized/version?${query}`,
    );
    const old = (await answer.json()).filter((v) => v.version_type === "release").at(-1);
    const file = join(shared, "Old.mrpack");
    const download = await fetch((old.files.find((f) => f.primary) ?? old.files[0]).url);
    writeFileSync(file, Buffer.from(await download.arrayBuffer()));
    const before = readdirSync(packs);
    await button("Packyard").click();
    await button("Import a pack").click();
    chooseFile(file);
    await page.getByText("was imported", { exact: false }).waitFor({ timeout: 180_000 });
    const copy = readdirSync(packs).find((name) => !before.includes(name) && !name.startsWith("."));
    const saved = () => JSON.parse(readFileSync(join(packs, copy, "pack.json"), "utf8"));
    const { version } = saved();
    const world = join(packs, copy, "files", "saves", "Home", "level.dat");
    mkdirSync(join(world, ".."), { recursive: true });
    writeFileSync(world, "my home");

    await button("Updates").click();
    await page.getByRole("button", { name: "See what changes" }).click();
    await button("Update pack").waitFor({ timeout: 180_000 });
    await page.screenshot({ path: join(screenshots, "whole-pack.png") });
    await button("Update pack").click();
    await page.getByText("was updated", { exact: false }).waitFor({ timeout: 60_000 });
    assert.notEqual(saved().version, version);
    assert.equal(readFileSync(world, "utf8"), "my home");

    await button("Compare with a friend").click();
    await page.getByRole("textbox", { name: "Code", exact: true }).fill(code);
    await button("Compare").click();
    await button("Match my mods").waitFor({ timeout: 60_000 });
    await page.screenshot({ path: join(screenshots, "compare.png") });
    await button("Match my mods").click();
    await page.getByText("Your mods now match", { exact: false }).waitFor({ timeout: 60_000 });
    await button("Compare with a friend").click();
    await page.getByRole("textbox", { name: "Code", exact: true }).fill(code);
    await button("Compare").click();
    await page.getByText("You have the same mods.").waitFor({ timeout: 60_000 });
    assert.equal(readFileSync(world, "utf8"), "my home");
    await page.getByRole("dialog").getByRole("button", { name: "Close" }).click();
    await button("More for this pack").click();
    await button("Delete").click();
    await button("Delete pack").click();
    await until("the copy to be deleted", () => !existsSync(join(packs, copy)));
  });

  await t.test("copy packs from the Modrinth App and CurseForge", async () => {
    const theirs = join(process.env.APPDATA, "ModrinthApp");
    const world = join("saves", "World", "level.dat");
    mkdirSync(join(theirs, "profiles", "Mine", "saves", "World"), { recursive: true });
    writeFileSync(join(theirs, "profiles", "Mine", world), "my world");
    const db = new DatabaseSync(join(theirs, "app.db"));
    db.exec(`
      PRAGMA journal_mode = WAL;
      CREATE TABLE settings (id INTEGER, custom_dir TEXT);
      CREATE TABLE instances (id TEXT, path TEXT, applied_content_set_id TEXT, name TEXT, last_played INTEGER);
      CREATE TABLE instance_content_sets (id TEXT, game_version TEXT, loader TEXT, loader_version TEXT);
      INSERT INTO settings VALUES (0, NULL);
      INSERT INTO instances VALUES ('i', 'Mine', 's', 'My old pack', 1);
      INSERT INTO instance_content_sets VALUES ('s', '1.21.1', 'fabric', '0.16.14');
    `);
    const cursed = join(homedir(), "curseforge", "minecraft", "Instances", "Cursed");
    mkdirSync(join(cursed, "config"), { recursive: true });
    writeFileSync(join(cursed, "config", "test.txt"), "my setting");
    const about = {
      name: "My CurseForge pack",
      gameVersion: "1.21.1",
      baseModLoader: { name: "fabric-0.16.14-1.21.1" },
    };
    writeFileSync(join(cursed, "minecraftinstance.json"), JSON.stringify(about));
    // The database stays open here, as it does while the Modrinth App runs.
    await button("Packyard").click();
    await button("Find packs").click();
    await button("From other launchers (2)").click();
    await page.screenshot({ path: join(screenshots, "other-launchers.png") });
    await button("Copy My CurseForge pack").click();
    await page.getByText("My CurseForge pack was added", { exact: false }).waitFor();
    const settings = packIds().map((pack) => join(packs, pack, "files", "config", "test.txt"));
    const [setting] = settings.filter((file) => existsSync(file));
    assert.equal(readFileSync(setting, "utf8"), "my setting");
    assert.ok(existsSync(join(cursed, "config", "test.txt")));
    await button("More for this pack").click();
    await button("Delete").click();
    await button("Delete pack").click();
    await until("that pack to be deleted", () => !existsSync(setting));

    await button("Packyard").click();
    await button("Find packs").click();
    await button("From other launchers (2)").click();
    await button("Copy My old pack").click();
    await page.getByText("My old pack was added", { exact: false }).waitFor();
    db.close();
    const copied = packIds().map((pack) => join(packs, pack, "files", world));
    const [copy] = copied.filter((file) => existsSync(file));
    assert.equal(readFileSync(copy, "utf8"), "my world");
  });

  await t.test("copy options and keybinds to the other packs", async () => {
    const options = (pack) => join(packs, pack, "files", "options.txt");
    const jump = "key_key.jump:key.keyboard.j";
    const mine = packIds().find((pack) => {
      const saved = JSON.parse(readFileSync(join(packs, pack, "pack.json"), "utf8"));
      return saved.name === "My old pack";
    });
    writeFileSync(options(mine), `version:3955\nfov:0.25\n${jump}\n`);
    await button("Pack settings").click();
    await button("Files").click();
    await button("Copy to other packs").click();
    const dialog = page.getByRole("dialog");
    await dialog.getByLabel("All packs").check();
    await page.screenshot({ path: join(screenshots, "copy-options.png") });
    await dialog.getByRole("button", { name: "Copy", exact: true }).click();
    await dialog.getByText("Copied", { exact: true }).first().waitFor();
    assert.ok(readFileSync(options(id), "utf8").includes(jump));
    await dialog.getByRole("button", { name: "Done" }).click();
  });

  await t.test("show the real pictures on the pages of mods", async (t) => {
    await button("Packyard").click();
    await button("New pack").click();
    await page.getByLabel("Name").fill("Pictures");
    await page.getByLabel("Minecraft version").selectOption("1.21.1");
    // A forced check can miss while the window slides in. The label waits until it is still.
    await page.locator("label.choice", { hasText: "NeoForge" }).click();
    await button("Create pack").click();
    await page.getByRole("searchbox").waitFor();
    const notice = page.locator(".notice").getByRole("button", { name: "Close" });
    if (await notice.count()) await notice.click();

    // Popular mods with pictures from the most sites that aren't Modrinth's.
    const ask = async (at) => (await fetch(`https://api.modrinth.com/v2/${at}`)).json();
    const facets = '[["project_type:mod"],["versions:1.21.1"],["categories:neoforge"]]';
    const search = new URLSearchParams({ facets, limit: "60", index: "downloads" });
    const ids = (await ask(`search?${search}`)).hits.map((hit) => hit.project_id);
    const popular = await ask(`projects?${new URLSearchParams({ ids: JSON.stringify(ids) })}`);
    const sites = ({ body }) => {
      const found = body.matchAll(/(?:!\[[^\]]*\]\(|<img[^>]*?src=["'])(https?:\/\/[^\s)"']+)/g);
      const hosts = [...found].map(([, url]) => new URL(url).host);
      return new Set(hosts.filter((host) => host !== "cdn.modrinth.com"));
    };
    const outside = popular.filter((mod) => sites(mod).size > 0);
    outside.sort((a, b) => sites(b).size - sites(a).size);
    const titles = new Set(["Sodium", "Create", ...outside.slice(0, 4).map((mod) => mod.title)]);
    t.diagnostic(`Other sites: ${[...new Set(outside.flatMap((mod) => [...sites(mod)]))].join()}`);

    const pictures = () =>
      page.locator(".mod-page").evaluate((it) =>
        [...it.querySelectorAll("img")].map((img) => ({
          from: img.dataset.source ?? img.src,
          shown: img.src,
          ok: img.complete && img.naturalWidth > 0,
        })),
      );
    const wrong = [];
    let fromOutside = 0;
    for (const title of titles) {
      const name = title.replaceAll(/\W+/g, "-");
      await page.getByRole("searchbox").fill(title);
      await button(`About ${title}`).first().click();
      await page.locator(".mod-page .facts", { hasText: "downloads" }).waitFor();
      // Pictures load when they are scrolled to.
      await page.locator(".mod-page").evaluate(async (it) => {
        for (const img of it.querySelectorAll("img")) {
          img.loading = "eager";
          img.scrollIntoView();
          await new Promise((resolve) => setTimeout(resolve, 100));
        }
        window.scrollTo(0, 0);
      });
      // The page scrolls as a whole. A part with its own scrollbar would hide the text.
      const hidden = await page
        .locator(".mod-panel")
        .evaluate((it) => it.scrollHeight - it.clientHeight);
      assert.ok(hidden <= 1, `${hidden} pixels of the description of ${title} are cut off`);
      const loaded = async () => (await pictures()).every((picture) => picture.ok);
      for (let i = 0; i < 40 && !(await loaded()); i++) await sleep(500);
      await page.screenshot({ path: join(screenshots, `page-${name}.png`) });
      await page.screenshot({ path: join(screenshots, `page-${name}-full.png`), fullPage: true });
      const all = await pictures();
      const other = all.filter((p) => p.ok && new URL(p.from).host !== "cdn.modrinth.com");
      fromOutside += other.length;
      t.diagnostic(`${title}: ${all.length} pictures, ${other.length} from other sites`);
      assert.ok(all[0]?.ok, `the icon of ${title}`);

      const broken = await page
        .locator(".mod-page [data-broken]")
        .evaluateAll((links) => links.map((link) => link.dataset.broken));
      for (const from of [...broken, ...all.filter((p) => !p.ok).map((p) => p.from)]) {
        // Some are gone from the internet, and then nobody can show them.
        const answer = await fetch(from).catch(() => null);
        const exists = answer?.ok && answer.headers.get("content-type")?.startsWith("image/");
        t.diagnostic(`${title} misses ${from}, which ${exists ? "exists" : "is gone"}`);
        if (exists && !BADGES.test(from)) wrong.push(from);
      }

      const gallery = page.getByRole("button", { name: /^Pictures \(/ });
      if (await gallery.count()) {
        await gallery.click();
        await until(`the gallery of ${title}`, () =>
          page.locator(".gallery img").first().evaluate((img) => img.naturalWidth > 0),
        );
        await page.screenshot({ path: join(screenshots, `gallery-${name}.png`) });
        // A click on the picture keeps it open, and one beside it closes it.
        await page.locator(".gallery button").first().click();
        await page.locator(".large-picture").click();
        await page.getByRole("dialog").waitFor();
        await page.mouse.click(5, 300);
        await page.getByRole("dialog").waitFor({ state: "detached" });
      }
      await page.locator(".mod-page .back").click();
    }
    assert.deepEqual(wrong, []);
    assert.ok(fromOutside > 0, "expected pictures from other sites");

    // Its page on Modrinth says that it needs Fabric API, which NeoForge doesn't have.
    const picky = "LambDynamicLights - Dynamic Lights";
    await page.getByRole("searchbox").fill("LambDynamicLights");
    await button(`About ${picky}`).first().click();
    await button("Dependencies").click();
    await page.locator(".map-card", { hasText: "This one" }).waitFor();
    // Only the mod file says that this is inside it.
    await page.locator(".map-card:disabled", { hasText: "Yumi" }).getByText("Inside Lamb").waitFor();
    await page.screenshot({ path: join(screenshots, "dependencies-neoforge.png") });
    await button("Add to pack").click();
    await page.locator(".mod-in-pack").waitFor();
    await page.locator(".mod-page .back").click();

    // It works together with dozens of mods, which are one card until it is opened.
    const wide = "Every Compat (Wood Good)";
    await page.getByRole("searchbox").fill(wide);
    await button(`About ${wide}`).first().click();
    await button("Dependencies").click();
    const group = page.locator(".map").getByRole("button", { name: /\d+ optional mods/ });
    await group.click();
    await page.locator(".map-group .map-add").first().waitFor();
    await page.screenshot({ path: join(screenshots, "dependencies-wide.png") });
    await group.click();
    await page.locator(".map-group").waitFor({ state: "detached" });
    await page.locator(".mod-page .back").click();
    await button("More for this pack").click();
    await button("Delete").click();
    await button("Delete pack").click();
    await button("New pack").waitFor();
  });

  await t.test("keep the packs on another drive, and move them back", async (t) => {
    const drive = "D:\\";
    const other = existsSync(drive) ? join(drive, "Games") : join(shared, "Games");
    t.diagnostic(`The packs go to ${other}`);
    mkdirSync(other, { recursive: true });
    const moved = join(other, "Packyard packs");
    const before = packIds().sort();
    const gameOf = (packsFolder) => join(packsFolder, id, "files");
    const known = () => entries()[`modwright-${id}`].gameDir;
    assert.equal(known(), gameOf(packs));

    const settings = async () => {
      await button("Settings").click();
      await button("General").click();
    };
    const move = async (to) => {
      const dialog = page.getByRole("dialog");
      await dialog.getByText(to, { exact: false }).waitFor();
      await page.screenshot({ path: join(screenshots, "move-packs.png") });
      await dialog.getByRole("button", { name: "Move them" }).click();
      await page
        .getByText(`Your packs are in ${to} now`, { exact: false })
        .waitFor({ timeout: 300_000 });
    };
    await settings();
    await button("Move them").click();
    chooseFile(other);
    await move(moved);
    await page.screenshot({ path: join(screenshots, "moved-packs.png") });
    assert.deepEqual(readdirSync(moved).filter((n) => !n.startsWith(".")).sort(), before);
    assert.ok(!existsSync(packs), "nothing is left in the old folder");
    assert.equal(known(), gameOf(moved));

    // It still knows after a restart, and says so when the drive is gone.
    await close();
    const unplugged = join(other, "unplugged");
    renameSync(moved, unplugged);
    await open();
    await page.getByText("Your packs aren't here now").waitFor();
    await page.screenshot({ path: join(screenshots, "packs-away.png") });
    renameSync(unplugged, moved);
    await button("Try again").click();
    await button("Open pack").waitFor();

    await settings();
    await button("Move them back").click();
    await move(packs);
    assert.deepEqual(packIds().sort(), before);
    assert.ok(!existsSync(moved));
    assert.equal(known(), gameOf(packs));
  });

  await t.test("use every tool", async () => {
    // Nothing that was said during the tests before.
    await close();
    await open();
    const main = page.locator("main");
    const tool = async (name, title, use) => {
      await main.getByRole("button", { name }).click();
      await page.getByRole("heading", { level: 1, name: title }).waitFor();
      await use?.();
      await page.screenshot({ path: join(screenshots, `tool-${title.split(" ")[0].toLowerCase()}.png`) });
      await page.locator("button.back").click();
    };
    const world = () => page.getByLabel("World", { exact: true });
    await button("Tools").click();

    await tool("Open seed map", "Seed map", async () => {
      await world().getByRole("option", { name: /My house/ }).waitFor({ state: "attached" });
    });
    await tool("Open world map", "World map", async () => {
      await world().getByRole("option", { name: /My house/ }).waitFor({ state: "attached" });
      await button("Nether").click();
      await button("End").click();
      await button("Overworld").click();
    });

    // A structure of one block of stone, as a structure block saves it.
    const text = (value) => {
      const size = Buffer.alloc(2);
      size.writeUInt16BE(value.length);
      return Buffer.concat([size, Buffer.from(value)]);
    };
    const int = (value) => {
      const data = Buffer.alloc(4);
      data.writeInt32BE(value);
      return data;
    };
    const tag = (kind, key, data) => Buffer.concat([Buffer.from([kind]), text(key), data]);
    const list = (key, kind, all) => tag(9, key, Buffer.concat([Buffer.from([kind]), int(all.length), ...all]));
    const compound = (...tags) => Buffer.concat([...tags, Buffer.from([0])]);
    const build = join(shared, "one-block.nbt");
    const structure = compound(
      list("size", 3, [int(1), int(1), int(1)]),
      list("palette", 10, [compound(tag(8, "Name", text("minecraft:stone")))]),
      list("blocks", 10, [compound(list("pos", 3, [int(0), int(0), int(0)]), tag(3, "state", int(0)))]),
    );
    writeFileSync(build, gzipSync(tag(10, "", structure)));
    await tool(/^Schematic preview/, "Schematic preview", async () => {
      await button("Open a file").click();
      chooseFile(build);
      await page.getByText("1 wide, 1 high, 1 long").waitFor();
    });
    // The build that is open stays open.
    await tool(/^Material list/, "Material list", async () => {
      await page.getByRole("cell", { name: "Stone" }).waitFor();
    });
    await tool(/^Circles and domes/, "Circles and domes", async () => {
      await button("Dome").click();
      await page.getByText("on this layer", { exact: false }).waitFor();
    });
    await tool(/^Map art/, "Map art", async () => {
      await page.locator("input[type=file]").setInputFiles("src-tauri/icons/128x128.png");
      await page.getByRole("heading", { name: "What it takes" }).waitFor();
    });
    await tool(/^Nether portals/, "Nether portals", async () => {
      await page.getByLabel("X of your portal").fill("800");
      await page.getByLabel("Z of your portal").fill("-1600");
      await page.getByText("X 100, Y 64, Z -200").waitFor();
    });
    await tool(/^Enchantment planner/, "Enchantment planner", async () => {
      await page.getByRole("checkbox", { name: "Sharpness" }).check();
      await page.getByText("levels in all", { exact: false }).waitFor();
    });
    await tool(/^Commands/, "Commands");
    assert.deepEqual(await page.locator(".notice").allTextContents(), [], "no tool had a problem");
  });

  await t.test("uninstall, and keep the packs and skins", async () => {
    await close();
    // This is what puts Packyard in the list of apps in the Windows settings.
    const apps = "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Packyard";
    execFileSync("reg", ["query", apps]);
    execFileSync(join(installed, "uninstall.exe"), ["/S"]);
    await until("the uninstall", () => !existsSync(join(installed, "packyard.exe")));
    assert.ok(!existsSync(shortcut), "the shortcut is gone");
    assert.ok(!existsSync(worldShortcut), "the shortcut to a world is gone");
    for (const kind of ["Packyard.mrpack", "Packyard.packyard", "modrinth"]) {
      const key = `HKCU\\Software\\Classes\\${kind}`;
      assert.throws(() => execFileSync("reg", ["query", key], { stdio: "ignore" }), kind);
    }
    assert.ok(existsSync(join(packs, id, "pack.json")));
    assert.equal(readdirSync(skins).length, 2);
  });
});
