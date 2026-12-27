// Installs the app from when it was called Modwright, and updates it to Packyard
// and then to a newer Packyard the way a player would.
// .github/workflows/app-update.yml builds all three, and this serves the new ones.
//
// It installs Packyard, so it only runs on a build machine.

import assert from "node:assert/strict";
import * as child from "node:child_process";
import { existsSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { homedir } from "node:os";
import { join } from "node:path";
import { after, before, test } from "node:test";
import { setTimeout as sleep } from "node:timers/promises";
import { chromium } from "playwright-core";

assert.ok(process.env.CI, "This test changes the PC it runs on. Run it on a build machine.");

// A program that never ends would hang the whole run, because nothing else can
// happen while the test waits for it here.
const execFileSync = (file, args, options) =>
  child.execFileSync(file, args, { timeout: 120_000, ...options });
const { spawn } = child;

const PORT = 9333;
const POLICY = "HKLM\\Software\\Policies\\Microsoft\\Edge\\WebView2\\AdditionalBrowserArguments";
const { RENAMED, NEW, LOCALAPPDATA, APPDATA } = process.env;
const IDENTIFIER = "io.github.dobbiemastergo-wq.";
const UNINSTALL = "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\";
const oldExe = join(LOCALAPPDATA, "Modwright", "modwright.exe");
const exe = join(LOCALAPPDATA, "Packyard", "packyard.exe");
const oldHome = join(homedir(), "Modwright");
const home = join(homedir(), "Packyard");
const minecraft = join(APPDATA, ".minecraft");
const launcherList = join(minecraft, "launcher_profiles.json");
const WORLD = join("packs", "old-pack", "files", "saves", "World", "level.dat");
const screenshots = "test-screenshots";

let app, browser, page;
let served = "renamed";
let tamper = true;
let downloads = 0;

const server = createServer((request, response) => {
  const file = readFileSync(join(served, request.url));
  if (request.url.endsWith(".exe")) {
    if (tamper) file[file.length - 1] ^= 1;
    response.on("finish", () => downloads++);
  }
  response.end(file);
});

async function until(what, check, seconds = 60) {
  for (const end = Date.now() + seconds * 1000; Date.now() < end; ) {
    const value = await check();
    if (value) return value;
    await sleep(100);
  }
  assert.fail(`Waited ${seconds} seconds for ${what}`);
}

const powershell = (command) =>
  execFileSync("powershell", ["-NoProfile", "-Command", command], { encoding: "utf8" }).trim();
const installedVersion = () => powershell(`(Get-Item '${exe}').VersionInfo.ProductVersion`);
const running = (name = "packyard") =>
  powershell(`@(Get-Process ${name} -ErrorAction SilentlyContinue).Id -join ','`);
const updateButton = () => page.getByRole("button", { name: "Update Packyard", exact: true });

function install(folder) {
  const setup = readdirSync(folder).find((name) => name.endsWith("-setup.exe"));
  execFileSync(join(folder, setup), ["/S"]);
}

const gameIn = (folder) => join(folder, "packs", "old-pack", "files");

/** The packs are in this folder and not in the other, and the launcher knows. */
function packsAreIn(folder) {
  assert.equal(readFileSync(join(folder, WORLD), "utf8"), "still here");
  assert.ok(!existsSync(folder === home ? oldHome : home), "the packs are in one place");
  const { profiles } = JSON.parse(readFileSync(launcherList, "utf8"));
  assert.equal(profiles["modwright-old-pack"].gameDir, gameIn(folder));
  assert.equal(profiles.own.gameDir, "C:\\Games\\Mine");
}

/** Whether Windows lists the app, and has shortcuts to it. */
function traces(name) {
  const desktop = powershell("[Environment]::GetFolderPath('Desktop')");
  const startMenu = join(APPDATA, "Microsoft", "Windows", "Start Menu", "Programs");
  return {
    listed: powershell(`Test-Path 'HKCU:\\${UNINSTALL}${name}'`),
    folder: existsSync(join(LOCALAPPDATA, name)),
    startMenu: existsSync(join(startMenu, `${name}.lnk`)),
    desktop: existsSync(join(desktop, `${name}.lnk`)),
  };
}

const EVERYWHERE = { listed: "True", folder: true, startMenu: true, desktop: true };
const NOWHERE = { listed: "False", folder: false, startMenu: false, desktop: false };

function onlyPackyard() {
  assert.deepEqual(traces("Packyard"), EVERYWHERE);
  assert.deepEqual(traces("Modwright"), NOWHERE);
}

async function open(exe) {
  app = spawn(exe, { stdio: "ignore" });
  await connect();
}

async function connect() {
  browser = await until("the app to open", () =>
    chromium.connectOverCDP(`http://127.0.0.1:${PORT}`).catch(() => null),
  );
  page = await until("the window", () => browser.contexts()[0]?.pages()[0]);
  page.setDefaultTimeout(60_000);
}

before(async () => {
  mkdirSync(screenshots, { recursive: true });
  mkdirSync(join(oldHome, WORLD, ".."), { recursive: true });
  writeFileSync(join(oldHome, WORLD), "still here");
  mkdirSync(minecraft, { recursive: true });
  const profiles = {
    "modwright-old-pack": { name: "Old pack", gameDir: gameIn(oldHome) },
    own: { name: "Mine", gameDir: "C:\\Games\\Mine" },
  };
  writeFileSync(launcherList, JSON.stringify({ profiles, version: 3 }));
  await new Promise((resolve) => server.listen(9444, "127.0.0.1", resolve));
  install("modwright");
  assert.deepEqual(traces("Modwright"), EVERYWHERE);
  // Lets the test control the window. Build machines run everything as an
  // administrator, and then WebView2 ignores the environment variable for this.
  for (const name of ["modwright.exe", "packyard.exe"]) {
    execFileSync("reg", [
      ...["add", POLICY, "/v", name, "/f"],
      ...["/d", `--remote-debugging-port=${PORT}`],
    ]);
  }
});

after(async () => {
  const end = join(screenshots, "update-end.png");
  await page?.screenshot({ path: end, timeout: 10_000 }).catch(() => {});
  await Promise.race([browser?.close().catch(() => {}), sleep(10_000)]);
  // PowerShell reports a failure if either of them isn't running.
  powershell(
    "Get-Process modwright, packyard -ErrorAction SilentlyContinue | Stop-Process -Force; exit 0",
  );
  for (const name of ["modwright.exe", "packyard.exe"]) {
    execFileSync("reg", ["delete", POLICY, "/v", name, "/f"]);
  }
  server.closeAllConnections();
  server.close();
});

/** Clicks through the update to `version`, and waits for the app to open again. */
async function update(version) {
  await updateButton().click();
  await page.getByText(`Packyard ${version} is ready`).waitFor();
  await page.getByText("Made for the update test.").waitFor();
  await page.screenshot({ path: join(screenshots, `update-ready-${version}.png`) });
  const old = String(app.pid);
  await page.getByRole("button", { name: "Restart and update", exact: true }).click();
  await until("the new version", () => existsSync(exe) && installedVersion() === version, 90);
  const id = await until("the app to open again", () => {
    const now = running();
    return now && now !== old && now;
  });
  await browser.close();
  await connect();
  await page.getByRole("button", { name: "New pack", exact: true }).waitFor();
  await sleep(3000);
  assert.equal(running(), id, "the new version stays open");
  assert.equal(await updateButton().count(), 0, "there is nothing newer");
}

async function close(name) {
  await browser.close();
  powershell(`Get-Process ${name} -ErrorAction SilentlyContinue | Stop-Process -Force`);
  await until("the app to close", () => !running(name));
}

const LIMIT = { timeout: 7 * 60_000 };

test("Modwright becomes Packyard, and Packyard updates itself", LIMIT, async (t) => {
  await t.test("take Modwright's place when installed by hand", async () => {
    install("renamed");
    onlyPackyard();
    execFileSync(join(exe, "..", "uninstall.exe"), ["/S"]);
    await until("the uninstall", () => traces("Packyard").listed === "False");
    await until("the files to go", () => !existsSync(join(exe, "..")));
    assert.deepEqual(traces("Packyard"), NOWHERE);
    install("modwright");
  });

  await t.test("refuse an installer that was changed after signing", async () => {
    await open(oldExe);
    await until("the download", () => downloads === 1);
    await sleep(3000);
    assert.equal(await updateButton().count(), 0);
    // Something that the window should still know under the new name.
    await page.evaluate(() => localStorage.setItem("update-test", "remembered"));
    await sleep(2000);
    await close("modwright");
    packsAreIn(oldHome);
    tamper = false;
  });

  await t.test("take Modwright's place as an update", async () => {
    await open(oldExe);
    await update(RENAMED);
    onlyPackyard();
    assert.equal(running("modwright"), "");
    assert.ok(!existsSync(join(LOCALAPPDATA, `${IDENTIFIER}modwright`)));
    const known = await page.evaluate(() => localStorage.getItem("update-test"));
    assert.equal(known, "remembered");
    packsAreIn(home);
  });

  await t.test("update Packyard to a newer version", async () => {
    await close("packyard");
    served = "target/release/bundle/nsis";
    await open(exe);
    await update(NEW);
    onlyPackyard();
    packsAreIn(home);
  });
});
