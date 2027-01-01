// Makes the pictures on the website and in the README, from the app's own interface
// with example packs. Run it when something in them looks different:
//
//   npm run pictures              all of them
//   npm run pictures updates      only docs/img/updates.webp
//   npm run pictures clip         the clip at the top of the website, which needs ffmpeg
//
// Nothing here is installed or changed. It answers the interface's questions to the
// app itself, and gets names and icons from Modrinth. If it says that a question has
// no answer, add one to `answers`.
import { execFile } from "node:child_process";
import { mkdir, mkdtemp, readdir, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { promisify } from "node:util";
import { chromium } from "playwright-core";
import { createServer } from "vite";

const here = new URL("./", import.meta.url);
const root = new URL("../../", here);
const out = new URL("docs/img/", root);
const HOUR = 3600;
const now = Math.floor(Date.now() / 1000);

// What is in the example packs. The version is what the pack has now.
const mods = {
  sodium: "0.6.9",
  lithium: "0.15.0",
  iris: "1.8.8",
  "fabric-api": "0.116.7",
  modmenu: "11.0.3",
  jade: "15.10.3",
  appleskin: "3.0.6",
  "simple-voice-chat": "2.6.20",
  "ferrite-core": "7.0.2",
  entityculling: "1.8.2",
  "mouse-tweaks": "2.26",
  "xaeros-minimap": "25.2.10",
  waystones: "21.1.20",
  "cloth-config": "15.0.140",
  create: "6.0.8",
  jei: "15.20.0",
  "farmers-delight": "1.2.8",
  supplementaries: "3.1.30",
  distanthorizons: "2.3.4",
  terralith: "2.5.8",
  betterend: "21.0.11",
  bclib: "21.0.13",
  litematica: "0.19.60",
  "fresh-animations": "1.9.2",
  "faithful-32x": "1.21.1",
  "better-leaves": "9.4",
  worldweaver: "21.0.13",
  "placeholder-api": "2.4.2",
  emi: "1.1.22",
  balm: "21.0.56",
};
const valley = ["sodium", "lithium", "iris", "fabric-api", "modmenu", "jade", "appleskin", "simple-voice-chat", "ferrite-core", "entityculling", "mouse-tweaks", "xaeros-minimap", "waystones", "cloth-config"];
const trains = ["create", "jei", "farmers-delight", "jade", "supplementaries", "waystones"];
const far = ["sodium", "lithium", "distanthorizons", "iris", "fabric-api", "terralith"];

async function modrinth(path) {
  const answer = await fetch(`https://api.modrinth.com/v2/${path}`, {
    headers: { "User-Agent": "packyard-pictures" },
  });
  if (!answer.ok) throw new Error(`Modrinth said ${answer.status} for ${path}`);
  return answer.json();
}

const projects = new Map();
for (const p of await modrinth(`projects?ids=${encodeURIComponent(JSON.stringify(Object.keys(mods)))}`)) {
  // Some names have an emoji, which looks different on every computer.
  p.title = p.title.replace(/\s*\p{Extended_Pictographic}/gu, "");
  projects.set(p.slug, p);
}
const missing = Object.keys(mods).filter((slug) => !projects.has(slug));
if (missing.length) throw new Error(`Not on Modrinth any more: ${missing.join(", ")}`);

const named = (slug) => ({ title: projects.get(slug).title, icon_url: projects.get(slug).icon_url });
const file = (slug) => ({
  ...named(slug),
  path: `mods/${slug}.jar`,
  version_number: mods[slug],
  project_id: projects.get(slug).id,
  version_id: slug,
  size: 1024 * 1024,
  automatic: slug === "fabric-api" || slug === "cloth-config",
  dependencies: [],
});
const look = (slug) => ({ ...file(slug), path: `resourcepacks/${slug}.zip` });
const fabric = { minecraft: "1.21.1", loader: "fabric", loader_version: "0.16.14", version: "1" };
const forge = { minecraft: "1.20.1", loader: "forge", loader_version: "47.4.0", version: "1" };
const packs = [
  { id: "valley", name: "Cosy Valley", ...fabric, files: valley.map(file) },
  { id: "trains", name: "Trains with Tom", ...forge, files: trains.map(file) },
  { id: "far", name: "Far horizons", ...fabric, files: far.map(file) },
  { id: "sky", name: "Skyblock nights", ...fabric, files: valley.slice(0, 9).map(file) },
  { id: "winter", name: "Winter SMP", ...forge, files: trains.slice(1).map(file) },
];
const looks = { valley: "village", trains: "autumn", far: "aurora", sky: "islands", winter: "festive" };
const waiting = { valley: 5, far: 2 };

const update = (slug, to, risk, ...reasons) => ({
  ...named(slug),
  key: slug,
  from: mods[slug],
  to,
  risk,
  reasons,
  also_adds: [],
  newer: null,
});
const related = (slug) => ({ ...named(slug), id: projects.get(slug).id, kind: "mod", available: true, has_page: true });
const item = (slug) => ({ ...named(slug), project_id: projects.get(slug).id, kind: "mod" });
const link = (from, to, kind) => ({ from: projects.get(from).id, to: projects.get(to)?.id ?? to, kind });

function page(p) {
  return { ...p, members: [], organization: null, gallery: [], donations: [], body: "", source_url: null, issues_url: null, wiki_url: null, discord_url: null };
}

/** A modpack as it is on Modrinth, with what is in its newest full release. */
const modpack = await modrinth("project/fabulously-optimized");
const modpackVersions = (await modrinth(`project/${modpack.id}/version?include_changelog=false`)).filter(
  (v) => v.version_type === "release",
);
const inModpack = modpackVersions[0].dependencies.flatMap((d) => d.project_id ?? []);
const contained = (await modrinth(`projects?ids=${encodeURIComponent(JSON.stringify(inModpack))}`))
  .map((p) => ({ project: p.id, title: p.title, icon_url: p.icon_url, kind: p.project_type }))
  .sort((a, b) => a.title.localeCompare(b.title));

const skins = await Promise.all(
  (await readdir(new URL("skins/", here))).map(async (name) => ({
    id: name,
    name: name.replace(".png", ""),
    arms: "classic",
    png: (await readFile(new URL(`skins/${encodeURIComponent(name)}`, here))).toString("base64"),
  })),
);
// The one that is open in the editor comes first.
skins.sort((a, b) => (b.name === "Ranger") - (a.name === "Ranger"));

const server = async (icon, name, pack_id, hours) => ({
  name,
  pack_id,
  address: `${icon}.example`,
  icon: (await readFile(new URL(`servers/${icon}.png`, here))).toString("base64"),
  last_played: now - hours * HOUR - 60,
});

const setting = (name, kind, value, about = "", more = {}) => ({
  name: name.split("/"), kind, value, about, options: [], min: null, max: null, default: null, ...more,
});
const settingsFile = (slug, path, settings) => ({ ...named(slug), path, settings, more: false });
const modSettings = {
  files: [
    settingsFile("entityculling", "entityculling.json", [
      setting("tracingDistance", "number", "128"),
      setting("skipMarkerArmorStands", "switch", true),
      setting("tickCulling", "switch", true),
    ]),
    settingsFile("jade", "jade/jade.json", [
      setting("general/displayTooltip", "switch", true),
      setting("general/reachDistance", "number", "0.0"),
    ]),
    settingsFile("sodium", "sodium-options.json", [
      setting("quality/weather_quality", "text", "DEFAULT"),
      setting("performance/use_fog_occlusion", "switch", true),
    ]),
    settingsFile("simple-voice-chat", "voicechat/voicechat-server.properties", [
      setting("port", "text", "24454", "The port of the voice chat server"),
      setting("max_voice_distance", "text", "48.0", "The distance to which the voice can be heard"),
      setting("whisper_distance", "text", "24.0", "The distance to which the voice can be heard when whispering"),
      setting("enable_groups", "switch", true, "If group chats are allowed"),
    ]),
    settingsFile("waystones", "waystones-common.toml", [
      setting("restrictions/allowSilkTouch", "switch", true, "If enabled, waystones can be picked up with silk touch"),
      setting("worldGen/chunksBetweenWildWaystones", "number", "25", "Approximate distance between wild waystones, in chunks", { min: 0 }),
    ]),
  ],
  undo: { path: "jade/jade.json", name: ["general", "reachDistance"] },
};

const world = (folder, hours, more) => ({
  folder,
  name: folder,
  here: true,
  last_played: now - hours * HOUR - 60,
  mode: "Survival",
  minecraft: "1.21.1",
  size: 214 * 1024 * 1024,
  can_play: true,
  for_friends: true,
  can_lock: true,
  backups: [
    { id: "2", created: now - 30 * HOUR, reason: "Before updating 4 mods", of_pack: true },
    { id: "1", created: now - 90 * HOUR, reason: "You made this backup", of_pack: false },
  ],
  ...more,
});
const worlds = [world("Riverside", 1), world("Sky garden", 50, { mode: "Creative", size: 61 * 1024 * 1024 })];
const worldLooks = { Riverside: "sea", "Sky garden": "islands", "The long line": "desert" };
const recent = ({ folder, name, last_played }, pack_id) => ({ pack_id, folder, name, last_played });

const advancement = (title, description, hours) => ({
  title,
  description,
  done: hours !== undefined,
  done_at: hours === undefined ? null : now - hours * HOUR,
});
const others = (count) => Array.from({ length: count }, (_, i) => advancement(`Other ${i}`, ""));
const done = (count) => Array.from({ length: count }, (_, i) => advancement(`Done ${i}`, "", i));
const details = {
  seed: "4815162342108",
  difficulty: "Normal",
  hardcore: false,
  cheats: false,
  rules: [
    { id: "doDaylightCycle", name: "Advance time of day", value: "true" },
    { id: "keepInventory", name: "Keep inventory after death", value: "true" },
    { id: "mobGriefing", name: "Allow destructive mob actions", value: "false" },
    { id: "randomTickSpeed", name: "Random tick speed rate", value: "3" },
  ],
  advancements: [
    {
      name: "Minecraft",
      advancements: [
        advancement("Diamonds!", "Acquire diamonds", 3),
        advancement("Isn't It Iron Pick", "Upgrade your pickaxe", 20),
        ...done(9),
        ...others(5),
      ],
    },
    { name: "Nether", advancements: [...done(4), ...others(20)] },
    { name: "Adventure", advancements: [...done(17), ...others(28)] },
    { name: "Husbandry", advancements: [...done(12), ...others(18)] },
  ],
};
const friends = ["Lena_builds", "Pim", "TrainTom"].map((name, i) => ({ uuid: String(i), name }));

// Signed in, wearing one of the skins.
const worn = skins.find((skin) => skin.name === "Ranger");
const player = { id: "1", name: "Lena_builds", arms: worn.arms, skin: worn.png, capes: [], problem: null };
const signedIn = { accounts: [player], current: player.id };

// A pack that moves to Fabric, where two of its mods only exist as community versions.
const ports = Object.fromEntries(
  (await modrinth(`projects?ids=${encodeURIComponent(JSON.stringify(["create-fabric", "farmers-delight-refabricated"]))}`))
    .map((p) => [p.slug, p]),
);
const port = async (slug) => {
  const p = ports[slug];
  const members = await modrinth(`project/${p.id}/members`);
  const author = (members.find((m) => m.role === "Owner") ?? members[0]).user.username;
  return { id: p.id, title: p.title.replace(/\s*\p{Extended_Pictographic}/gu, ""), icon_url: p.icon_url, author, downloads: p.downloads };
};
const moved = (slug, fate = "works", more = {}) => ({
  ...named(slug),
  from: mods[slug],
  to: fate === "left_out" ? null : mods[slug],
  fate,
  reasons: fate === "left_out" ? ["It has no version for Fabric 1.20.1."] : [],
  missing: fate === "left_out" ? slug : null,
  ...more,
});
const move = {
  minecraft: "1.20.1",
  loader: "fabric",
  loader_version: "0.16.14",
  older: false,
  worlds: [],
  mods: [
    moved("create", "left_out"),
    moved("farmers-delight", "left_out"),
    ...["jei", "jade", "supplementaries", "waystones"].map((slug) => moved(slug)),
  ],
  also_adds: [],
  packs: [],
};
const movePorts = {
  create: [await port("create-fabric")],
  "farmers-delight": [await port("farmers-delight-refabricated")],
};

/** What the app would say, by command. */
const answers = {
  list_packs: { packs, unreadable: [] },
  library: Object.fromEntries(
    packs.map((p, i) => [
      p.id,
      {
        group: p.id === "trains" || p.id === "winter" ? "With friends" : null,
        last_played: now - (2 + 20 * i) * HOUR,
        created: now - 300 * HOUR,
        worlds: 2,
      },
    ]),
  ),
  play_times: { valley: 41 * HOUR, trains: 28 * HOUR, far: 12 * HOUR, sky: 7 * HOUR, winter: 35 * HOUR },
  check_memory: { needs: 4, free: 9 * 1024 ** 3, enough: true },
  list_accounts: { accounts: [], current: null },
  refresh_account: { accounts: [], current: null },
  recent_servers: [],
  sharing_offer: [],
  new_pack_settings: { from: "latest", servers: true },
  share_settings: { packs: 0, skipped: [] },
  app_settings: {
    defaults: { memory: null, window: null, java_args: "", windows_chooses_card: false, official_launcher: false },
    memory: { total: 16, most: 12 },
    cards: [],
  },
  recent_worlds: [],
  list_worlds: worlds,
  world_details: details,
  has_shortcut: false,
  list_friends: friends,
  play_time: { seconds: 41 * HOUR, last_played: now - HOUR },
  list_screenshots: [],
  list_logs: [],
  list_trials: [],
  take_opened: [],
  find_app_update: null,
  playing: [],
  current_search: null,
  last_run: null,
  last_crash: null,
  missing_files: [],
  find_by_hand: null,
  contents: { in_use: [], groups: [], added: {}, schematics: null },
  newer_versions: null,
  pack_picture: null,
  own_picture: null,
  list_backups: [],
  pack_storage: { size: 771 * 1024 ** 2, mods: 412 * 1024 ** 2, worlds: 275 * 1024 ** 2, backups_size: 61 * 1024 ** 2, backups: [] },
  search_content: { hits: [{ ...projects.get("betterend"), project_id: projects.get("betterend").id, author: "" }], offset: 0, total_hits: 1 },
  project_page: page(projects.get("betterend")),
  version_choices: [
    { id: "1", version_number: mods.betterend, version_type: "release", date_published: projects.get("betterend").updated, changelog: "" },
  ],
  dependency_map: {
    projects: ["betterend", "modmenu", "emi", "bclib", "placeholder-api", "worldweaver", "fabric-api"].map(related).concat({
      id: "inside:wunderlib", title: "WunderLib", icon_url: null, kind: null, available: true, has_page: false,
    }),
    links: [
      link("betterend", "modmenu", "optional"),
      link("betterend", "emi", "optional"),
      link("betterend", "bclib", "required"),
      link("bclib", "worldweaver", "required"),
      link("worldweaver", "fabric-api", "required"),
      link("worldweaver", "inside:wunderlib", "embedded"),
      link("modmenu", "placeholder-api", "required"),
      link("modmenu", "fabric-api", "required"),
    ],
    elsewhere: [],
  },
  check_updates: {
    updates: [
      {
        ...update("sodium", "0.6.13", "safe"),
        newer: { version: "0.8.15", reason: "Iris Shaders needs Sodium 0.6.x. This pack would have 0.8.15." },
      },
      update("iris", "1.8.14-beta.1", "needs_a_look", "It is a test version, not a full release."),
      update("lithium", "0.15.4", "safe"),
      update("simple-voice-chat", "2.6.28", "safe"),
      update("jade", "15.11.1", "safe"),
    ],
    held_back: [],
    already_broken: [],
    unchecked: [],
  },
  stop_download: null,
  mod_settings: modSettings,
  keys: { clashes: [], used: [] },
  list_skins: { skins, unreadable: [] },
  favourites: ["sodium", "jade", "appleskin", "mouse-tweaks", "betterend"].map(item),
  minecraft_versions: ["1.21.4", "1.21.1", "1.20.1"],
  available_loaders: ["fabric", "neoforge", "forge", "quilt"],
  loader_versions: ["0.17.2", "0.16.14", "0.16.13"],
  other_packs: [],
  packs_folder: { folder: "D:\\Games\\Packyard packs", usual: false, away: false },
  explains_crashes: true,
  play_backups: { before: true, after: true, keep: 5 },
  back_up_played: null,
  missed_backups: { packs: [], at: 0 },
  caught_up: null,
  launcher_worlds: [],
  opens_pack_files: true,
  added_by_you: null,
  collection_news: null,
  last_working: null,
  search_modpacks: { hits: [], offset: 0, total_hits: 0 },
};
const search = {
  step: "halve",
  played: 2,
  left: 2,
  total: 12,
  possible: 3,
  off: ["waystones", "jade", "mouse-tweaks"].map(named),
  found: [],
  one_of: [],
  dependents: [],
  sure: false,
  world: "Home",
  ready: true,
  ending: false,
  switch_off: false,
  share_settings: { packs: 0, skipped: [] },
};

const servers = await Promise.all([
  server("friends", "Friends SMP", "winter", 2),
  server("trains", "Tom's railway", "trains", 26),
]);

const online = {
  "friends.example": { players: 3, max_players: 20, names: ["Lena_builds", "Pim", "TrainTom"], version: "Paper 1.21.1", ping: 24, icon: null },
  "trains.example": { players: 0, max_players: 10, names: [], version: "Fabric 1.21.1", ping: 31, icon: null },
  "sky.example": { players: 1284, max_players: 5000, names: [], version: "Velocity 1.8-26.1", ping: 48, icon: null },
};
const packServers = [...servers, await server("sky", "Sky islands", "valley", 90)];

const cosy = ["supplementaries", "farmers-delight", "terralith", "waystones", "jade", "appleskin", "sodium", "iris", "mouse-tweaks", "create", "jei"];
const hit = (slug) => ({ ...projects.get(slug), project_id: projects.get(slug).id, author: "" });

const button = (tab, name) => tab.getByRole("button", { name });

async function openWorlds(tab) {
  await button(tab, "Open pack").click();
  await button(tab, "Worlds and logs").click();
}

const organised = [
  ...["sodium", "lithium", "iris", "litematica", "entityculling", "mouse-tweaks", "jade", "waystones"].map(file),
  ...["fresh-animations", "better-leaves", "faithful-32x"].map(look),
];

/** Each opens the app, goes somewhere and gives what to take a picture of. */
const pictures = {
  tools: {
    width: 900,
    height: 1200,
    go: async (tab) => {
      await tab.getByRole("button", { name: "Tools", exact: true }).click();
      return tab.locator("main:visible").last();
    },
  },
  library: { height: 945 },
  contents: {
    width: 1180,
    height: 1200,
    answers: {
      list_packs: {
        packs: [{ ...packs[0], files: organised }, ...packs.slice(1)],
        unreadable: [],
      },
      contents: {
        in_use: ["fresh-animations", "better-leaves", "faithful-32x"].map((slug) => look(slug).path),
        groups: [
          { name: "Building", paths: ["litematica", "mouse-tweaks"].map((slug) => file(slug).path) },
          { name: "Looks", paths: ["iris", "entityculling", "sodium", "lithium"].map((slug) => file(slug).path) },
        ],
        added: {},
        schematics: [
          { path: "schematics/a", name: "Harbour house.litematic", size: 1, mods: ["Litematica"] },
          { path: "schematics/b", name: "Windmill.litematic", size: 1, mods: ["Litematica"] },
        ],
      },
    },
    go: async (tab) => {
      await button(tab, "Open pack").click();
      await button(tab, /^Looks/).click();
      return tab.locator(".contents");
    },
  },
  updates: {
    width: 1000,
    height: 1200,
    go: async (tab) => {
      await button(tab, "Open pack").click();
      await tab.getByRole("button", { name: "Updates", exact: true }).click();
      // The pack has updates waiting, so the app looks by itself.
      return tab.locator(".update-section").filter({ has: tab.locator(".update-heading") });
    },
  },
  settings: {
    width: 1000,
    height: 1200,
    go: async (tab) => {
      await button(tab, "Open pack").click();
      await button(tab, "Mod settings").click();
      await tab.getByRole("searchbox").fill("distance");
      return tab.locator(".mod-settings");
    },
  },
  sharing: {
    width: 900,
    height: 1200,
    answers: { sharing_choices: { options: true, mods: true, excluded: ["sky"] } },
    go: async (tab) => {
      await button(tab, "Settings").click();
      await tab.getByRole("button", { name: "Minecraft", exact: true }).click();
      const part = tab.locator(".setting").filter({ has: tab.getByRole("group", { name: "Packs that take part" }) });
      await part.waitFor();
      return part;
    },
  },
  crash: {
    width: 900,
    height: 1200,
    answers: {
      last_crash: {
        at: 1,
        reached_menu: false,
        cause: {
          kind: "missing",
          text: "Waystones needs Balm, which isn't in this pack.",
          id: "balm",
          by: "mods/waystones.jar",
          off: null,
        },
        details: "Waystones requires any version of balm, which is missing!",
        undo: null,
      },
      missing_mod: related("balm"),
      last_working: { at: now - 26 * HOUR, minecraft: "1.21.1" },
    },
    go: async (tab) => {
      await button(tab, "Open pack").click();
      await button(tab, "Add Balm").waitFor();
      return tab.getByRole("region", { name: "Crash" });
    },
  },
  culprit: {
    width: 900,
    height: 1200,
    answers: { current_search: search },
    go: async (tab) => {
      await button(tab, "Open pack").click();
      return tab.locator("section").filter({ hasText: "off for now" });
    },
  },
  servers: {
    width: 636,
    height: 1200,
    answers: {
      recent_servers: servers,
      recent_worlds: [recent(worlds[0], "valley"), recent(world("The long line", 49), "trains")],
    },
    go: (tab) => tab.getByRole("region", { name: "Jump back in" }),
  },
  online: {
    width: 900,
    height: 1200,
    answers: { list_servers: packServers, server_status: online },
    go: async (tab) => {
      await button(tab, "Open pack").click();
      await tab.getByRole("button", { name: "Servers", exact: true }).click();
      await tab.getByText("1,284 of 5,000 online").waitFor();
      return tab.locator(".servers");
    },
  },
  smaller: {
    width: 760,
    height: 900,
    answers: {
      world_land: {
        chunks: 21000,
        choices: [
          { seconds: 15, chunks: 5100, bytes: 58 * 1024 * 1024 },
          { seconds: 60, chunks: 9800, bytes: 112 * 1024 * 1024 },
          { seconds: 300, chunks: 13900, bytes: 151 * 1024 * 1024 },
        ],
      },
    },
    go: async (tab) => {
      await openWorlds(tab);
      await button(tab, "More for Riverside").click();
      await button(tab, "Make smaller").click();
      await tab.getByText("1 minute").waitFor();
      return tab.getByRole("dialog");
    },
  },
  world: {
    width: 900,
    go: async (tab) => {
      await openWorlds(tab);
      await button(tab, "More for Riverside").click();
      return tab.getByRole("dialog");
    },
  },
  friends: {
    width: 760,
    height: 900,
    go: async (tab) => {
      await openWorlds(tab);
      await button(tab, "Play Riverside with friends").click();
      return tab.getByRole("dialog");
    },
  },
  share: {
    width: 900,
    answers: {
      share_pack: {
        code: "MW1-EFpvw6sncyBwYWNrIPCfjq4GMS4yMS4xAQ4yMS4xLjc3LWJldGErMwABAAEAAQAAAAHGlERvAP8AAAAAAAB3nmE",
        left_out: [],
        off: 0,
      },
    },
    go: async (tab) => {
      await button(tab, "Open pack").click();
      await tab.getByRole("button", { name: "Share", exact: true }).click();
      return tab.getByRole("dialog");
    },
  },
  needs: {
    width: 1180,
    height: 1200,
    // Mod Menu is still a choice here, so that the map shows what comes with it.
    answers: {
      list_packs: {
        packs: [{ ...packs[0], files: packs[0].files.filter((f) => f.version_id !== "modmenu") }, ...packs.slice(1)],
        unreadable: [],
      },
    },
    go: async (tab) => {
      await button(tab, "Open pack").click();
      await button(tab, "Add more").click();
      await tab.getByText("BetterEnd", { exact: true }).click();
      await button(tab, "Dependencies").click();
      return tab.locator(".dependencies .mod-panel").first();
    },
  },
  collection: {
    width: 1000,
    height: 760,
    answers: {
      find_collection: {
        name: "Cosy building",
        description: "Everything I use for a calm building world.",
        icon_url: null,
        items: cosy.map(item),
        others: 0,
        suggested: ["1.21.1", "fabric"],
      },
      which_fit: cosy.slice(0, -2).map((slug) => projects.get(slug).id),
    },
    go: async (tab) => {
      await button(tab, "Find packs").click();
      await button(tab, "From a collection").click();
      await tab.getByLabel("Link to a collection").fill("https://modrinth.com/collection/Ab12Cd34");
      await button(tab, /^Make pack with/).waitFor();
    },
  },
  modpack: {
    width: 1080,
    height: 800,
    answers: {
      search_modpacks: { hits: [{ ...modpack, project_id: modpack.id, author: "" }], offset: 0, total_hits: 1 },
      project_page: {
        ...page(modpack),
        gallery: modpack.gallery,
        organization: { id: modpack.organization, name: modpack.title, icon_url: null },
      },
      modpack_versions: modpackVersions,
      modpack_contents: { items: contained, elsewhere: [] },
    },
    go: async (tab) => {
      await button(tab, "Find packs").click();
      await button(tab, `About ${modpack.title}`).click();
      await button(tab, "What's in it").click();
      await tab.locator(".contained").first().waitFor();
    },
  },
  quick: {
    width: 1000,
    height: 900,
    answers: {
      search_content: null,
      search_modpacks: { hits: [], offset: 0, total_hits: 0 },
      search_by_kind: { mod: ["farmers-delight", "distanthorizons"].map(hit) },
    },
    go: async (tab) => {
      await button(tab, "Quick search").waitFor();
      await tab.keyboard.press("Control+k");
      await tab.getByRole("combobox", { name: "Quick search" }).fill("far");
      await tab.getByText("Searching Modrinth").waitFor({ state: "detached" });
      return tab.getByRole("dialog");
    },
  },
  account: {
    answers: { list_accounts: signedIn, refresh_account: signedIn, look_at_account: signedIn, worn_skin: { png: worn.png, arms: worn.arms } },
    go: async (tab) => {
      await button(tab, "Skins").click();
      await button(tab, "Wearing it").waitFor();
    },
  },
  version: {
    width: 900,
    height: 1300,
    answers: { check_move: move, move_ports: movePorts, can_test_start: true },
    go: async (tab) => {
      await tab.getByText("Trains with Tom", { exact: true }).click();
      await button(tab, "Change version").click();
      await tab.getByRole("radio", { name: /^Fabric/ }).check();
      await button(tab, "Check mods").click();
      await button(tab, "Use this").nth(1).waitFor();
      return tab.getByRole("dialog");
    },
  },
  // The only one that doesn't have the usual look.
  light: { height: 945, look: { theme: "light", colour: "#7fb9ff" } },
  editor: {
    go: async (tab) => {
      await button(tab, "Skins").click();
      await button(tab, "Paint").click();
    },
  },
};

/** Stands in for the app, in the page. */
function pretend({ answers, looks, waiting, worldLooks, look }) {
  let count = 0;
  if (look) localStorage.setItem("look", JSON.stringify(look));
  /** The middle of one of the drawn landscapes, as small as the game makes it. */
  async function drawWorld(look) {
    const image = new Image();
    image.src = `/docs/img/covers/${look}.svg`;
    await image.decode();
    const canvas = document.createElement("canvas");
    canvas.width = canvas.height = 64;
    canvas.getContext("2d").drawImage(image, 210, 10, 120, 120, 0, 0, 64, 64);
    const blob = await new Promise((resolve) => canvas.toBlob(resolve));
    return blob.arrayBuffer();
  }
  localStorage.setItem("last-pack", "valley");
  localStorage.setItem("tour seen", "1");
  window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener() {} };
  window.__TAURI_INTERNALS__ = {
    metadata: { currentWindow: { label: "main" }, currentWebview: { label: "main", windowLabel: "main" } },
    transformCallback: () => ++count,
    unregisterCallback() {},
    async invoke(command, args) {
      if (command.startsWith("plugin:")) return 1;
      if (command === "pack_cover") return { look: looks[args.id], seed: 3 };
      if (command === "world_icon") return drawWorld(worldLooks[args.world]);
      if (command === "waiting_updates") {
        return { modpack: args.id === "sky" ? "2.0" : null, files: waiting[args.id] ?? 0 };
      }
      if (command === "search_content" && answers.search_by_kind) {
        const hits = answers.search_by_kind[args.kind] ?? [];
        return { hits, offset: 0, total_hits: hits.length };
      }
      if (command === "find_move_ports") return answers.move_ports[args.missing];
      if (command === "server_status") return answers.server_status[args.address];
      if (!(command in answers)) console.error(`no answer for ${command}`);
      return answers[command] ?? null;
    },
  };
}

/** The picture that shows when someone shares a link. It has its own page. */
async function takeSocial() {
  const tab = await browser.newPage({ viewport: { width: 1280, height: 640 } });
  await tab.goto("http://localhost:1430/scripts/pictures/social.html", { waitUntil: "networkidle" });
  await tab.evaluate(() => document.fonts.ready);
  await tab.screenshot({ path: fileURLToPath(new URL("social.png", out)) });
  console.log("social.png");
  await tab.close();
}

/**
 * The clip at the top of the website: an update, a crash, and the way back. It is the app's own
 * interface with example packs, like the pictures. The mod that breaks is made up, so that no
 * real one is blamed. Needs ffmpeg.
 */
function breaks({ lantern }) {
  const app = window.__TAURI_INTERNALS__;
  const answer = app.invoke;
  const copy = (value) => JSON.parse(JSON.stringify(value));
  let pack, before, backup, crash;
  let running = [];
  const wait = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
  app.invoke = async (command, args) => {
    if (command === "list_packs") {
      const all = copy(await answer(command, args));
      pack ??= all.packs[0];
      all.packs[0] = pack;
      return all;
    }
    if (command === "playing") return running;
    if (command === "play") return void setTimeout(() => (running = ["valley"]), 900);
    if (command === "last_crash") return crash ?? null;
    if (command === "list_backups") return backup ? [backup] : [];
    if (command === "last_run") return null;
    if (command === "apply_updates") {
      await wait(900);
      before = pack;
      const to = (await answer("check_updates")).updates;
      const changes = to.map(({ title, from, to }) => ({ title, from, to }));
      backup = { id: "3", created: Math.floor(Date.now() / 1000), reason: `Before updating ${to.length} mods`, name: null, worlds: ["Riverside", "Sky garden"], minecraft: "1.21.1", changes };
      pack = { ...pack, files: pack.files.map((f) => ({ ...f, version_number: to.find((u) => u.title === f.title)?.to ?? f.version_number })) };
      return { pack, backup };
    }
    if (command === "restore_backup") {
      await wait(900);
      pack = { ...before };
      crash = null;
      return pack;
    }
    return answer(command, args);
  };
  // The game stops, as it does when a mod breaks it.
  window.crashNow = () => {
    running = [];
    crash = {
      at: Date.now(),
      reached_menu: false,
      cause: { kind: "mods", mods: [{ path: lantern, title: "Lantern Lights", updated: true }] },
      details: "java.lang.NullPointerException: Cannot invoke \"LightLevel.get()\" because \"level\" is null\n\tat com.example.lanternlights.LanternRenderer.render(LanternRenderer.java:42)",
      undo: backup,
    };
  };

  // A pointer and captions, which a screen recording would not have by itself.
  addEventListener("DOMContentLoaded", () => {
    const style = document.createElement("style");
    style.textContent = `
      #pointer { position: fixed; inset: 0 auto auto 0; margin: 0; padding: 0; border: 0; background: none; overflow: visible; width: 26px; translate: 640px 560px; transition: translate .7s cubic-bezier(.3,.7,.2,1), scale .12s; pointer-events: none; z-index: 99; filter: drop-shadow(0 2px 3px #0008); }
      #pointer svg { display: block; }
      #caption { position: fixed; left: 50%; translate: -50% 0; z-index: 98; padding: 12px 26px; border-radius: 999px; background: #fff; color: #10201f; font: 650 22px/1.3 "Rubik Variable", Rubik, sans-serif; white-space: nowrap; box-shadow: 0 10px 34px #000a; pointer-events: none; margin: 0; border: 0; inset: auto auto 96px 50%; overflow: visible; }
      #caption.new { animation: caption .35s ease-out; }
      @keyframes caption { from { opacity: 0; transform: translateY(16px); } }`;
    document.head.append(style);
    document.body.insertAdjacentHTML("beforeend", `<div id="pointer" popover="manual"><svg viewBox="0 0 20 28"><path d="M2 2v21l5-5 3.5 8 4-1.8-3.500-7.700H18Z" fill="#fff" stroke="#111" stroke-width="1.6" stroke-linejoin="round"/></svg></div><p id="caption" popover="manual"></p>`);
  });
  // Captions sit above dialogs too, so they are a popover that is opened again each time.
  window.say = (text) => {
    const caption = document.getElementById("caption");
    caption.textContent = text;
    raise(caption);
    caption.classList.remove("new");
    void caption.offsetWidth;
    caption.classList.add("new");
  };
  /** Puts one on top of a dialog that has opened since. */
  const raise = (element) => {
    if (element.matches(":popover-open")) element.hidePopover();
    element.showPopover();
    void element.getBoundingClientRect();
  };
  window.point = (x, y) => {
    if (document.querySelector("dialog[open]")) raise(document.getElementById("caption"));
    const pointer = document.getElementById("pointer");
    raise(pointer);
    pointer.style.translate = `${x}px ${y}px`;
  };
}

async function takeClip() {
  const size = { width: 1120, height: 760 };
  const tab = await browser.newPage({ viewport: size, deviceScaleFactor: 1.5 });
  tab.setDefaultTimeout(8000);
  const problems = [];
  tab.on("pageerror", (error) => problems.push(error.message));
  tab.on("console", (message) => message.text().startsWith("no answer") && problems.push(message.text()));

  const picture = `data:image/svg+xml,${encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><rect width="64" height="64" rx="12" fill="#2b3a55"/><path d="M26 10h12v6H26zM20 18h24l-4 6H24zM24 26h16v22H24zM20 50h24v5H20z" fill="#cfd6e4"/><path d="M28 29h8v16h-8z" fill="#ffc94d"/></svg>')}`;
  const lantern = { title: "Lantern Lights", icon_url: picture, path: "mods/lantern-lights.jar", version_number: "1.4.0", project_id: "lantern", version_id: "lantern", size: 1024 * 1024, automatic: false, dependencies: [] };
  const updates = [
    { ...update("sodium", "0.6.13", "safe") },
    { title: lantern.title, icon_url: picture, key: "lantern", from: "1.4.0", to: "1.5.0", risk: "safe", reasons: [], also_adds: [], newer: null },
    update("lithium", "0.15.4", "safe"),
    update("jade", "15.11.1", "safe"),
  ];
  const own = [{ ...packs[0], files: [...packs[0].files, lantern] }, ...packs.slice(1)];
  await tab.addInitScript(pretend, {
    answers: { ...answers, list_packs: { packs: own, unreadable: [] }, waiting_updates: null, check_updates: { updates, held_back: [], already_broken: [], unchecked: [] }, can_close_launcher: false },
    looks,
    waiting,
    worldLooks,
  });
  await tab.addInitScript(breaks, { lantern: lantern.path });
  await tab.goto("http://localhost:1430", { waitUntil: "networkidle" });
  await button(tab, "Open pack").click();
  await tab.getByRole("button", { name: "Updates", exact: true }).click();
  await button(tab, /^Update 4/).waitFor();
  await tab.evaluate(() => document.fonts.ready);
  await tab.mouse.move(2, 2);
  await tab.waitForTimeout(1500);

  const frames = [];
  const recorder = await tab.context().newCDPSession(tab);
  recorder.on("Page.screencastFrame", ({ data, metadata, sessionId }) => {
    frames.push({ data, at: metadata.timestamp });
    recorder.send("Page.screencastFrameAck", { sessionId }).catch(() => {});
  });
  const pause = (ms) => tab.waitForTimeout(ms);
  const say = (text) => tab.evaluate((t) => window.say(t), text);
  const press = async (target) => {
    await target.waitFor();
    await pause(150);
    const box = await target.boundingBox();
    const [x, y] = [box.x + box.width / 2, box.y + box.height / 2];
    await tab.evaluate(([x, y]) => window.point(x, y), [x, y]);
    await pause(850);
    await tab.mouse.click(x, y);
  };
  const play = tab.getByRole("button", { name: "Play", exact: true });

  await say("Update your modpack");
  await tab.evaluate(() => window.point(640, 560));
  await recorder.send("Page.startScreencast", { format: "jpeg", quality: 92, everyNthFrame: 1 });
  await pause(600);
  await press(button(tab, /^Update 4/));
  await tab.getByText("If it crashes, you can undo it here").waitFor();
  await pause(900);
  await say("Press Play…");
  await press(play);
  await tab.getByRole("status").filter({ hasText: /^Playing$/ }).waitFor();
  await pause(900);
  await say("…and now it crashes");
  await tab.evaluate(() => window.crashNow());
  await tab.getByRole("region", { name: "Crash" }).waitFor();
  await pause(1100);
  await say("Packyard names the most likely mod");
  await pause(2200);
  await say("One button undoes the update");
  await press(button(tab, "Undo last update"));
  await pause(500);
  await press(tab.getByRole("button", { name: "Go back", exact: true }));
  await tab.getByText("is back to how it was").waitFor();
  await pause(1100);
  await say("And it starts again");
  await press(play);
  await tab.getByRole("status").filter({ hasText: /^Playing$/ }).waitFor();
  await pause(1800);
  const end = Date.now() / 1000;
  await recorder.send("Page.stopScreencast");
  await tab.close();
  if (problems.length) throw new Error(problems.join("\n"));

  const work = await mkdtemp(join(tmpdir(), "packyard-clip-"));
  const list = [];
  for (const [i, frame] of frames.entries()) {
    await writeFile(join(work, `${i}.jpg`), frame.data, "base64");
    const seconds = (frames[i + 1]?.at ?? end) - frame.at;
    list.push(`file '${i}.jpg'`, `duration ${Math.max(seconds, 0.001).toFixed(3)}`);
  }
  list.push(`file '${frames.length - 1}.jpg'`);
  await writeFile(join(work, "list.txt"), list.join("\n"));
  const ffmpeg = (...args) => promisify(execFile)("ffmpeg", ["-y", "-loglevel", "error", ...args]);
  const video = fileURLToPath(new URL("update-undo.mp4", out));
  await ffmpeg("-f", "concat", "-i", join(work, "list.txt"), "-vf", "fps=30,scale=1400:-2:flags=lanczos,format=yuv420p", "-c:v", "libx264", "-crf", "24", "-preset", "veryslow", "-movflags", "+faststart", "-an", "-t", (end - frames[0].at).toFixed(3), video);
  // What shows before it plays, and instead of it for who wants no animations.
  const poster = fileURLToPath(new URL("update-undo.webp", out));
  await ffmpeg("-ss", "9.5", "-i", video, "-frames:v", "1", "-quality", "88", poster);
  await rm(work, { recursive: true });
  console.log(`update-undo.mp4, ${(end - frames[0].at).toFixed(1)} s, ${frames.length} frames`);
}

const wanted = process.argv.slice(2);
const unknown = wanted.filter((name) => name !== "social" && name !== "clip" && !(name in pictures));
if (unknown.length) {
  throw new Error(`There is no ${unknown.join(", ")}. There is: ${Object.keys(pictures).join(", ")}, social, clip`);
}

const vite = await createServer({ root: fileURLToPath(root), server: { port: 1430 }, logLevel: "error" });
await vite.listen();
const path = process.env.BROWSER_PATH;
const browser = await chromium.launch(path ? { executablePath: path } : { channel: "msedge" });
let failed = false;

async function take(name) {
  const { width = 1180, height = 760, go, look, answers: more } = pictures[name];
  const tab = await browser.newPage({ viewport: { width, height }, deviceScaleFactor: 2 });
  tab.setDefaultTimeout(8000);
  const complain = (text) => {
    failed = true;
    console.error(`${name}: ${text}`);
  };
  tab.on("pageerror", (error) => complain(error.message));
  tab.on("console", (message) => {
    if (message.text().startsWith("no answer")) complain(message.text());
  });
  await tab.addInitScript(pretend, { answers: { ...answers, ...more }, looks, waiting, worldLooks, look });
  await tab.goto("http://localhost:1430");
  const part = await go?.(tab);
  await tab.waitForLoadState("networkidle");
  await tab.mouse.move(2, 2);
  await tab.waitForTimeout(1000); // for the 3D player and the fonts
  // A part of a page gets the room around it that it has in the app.
  const png = await (part ?? tab).screenshot({
    style: `.update-section, .mod-settings, .contents, .servers, .setting, [aria-label="Jump back in"] { padding: 28px; }
      [aria-label="Jump back in"] .heading { margin-top: 0; }
      .update-section, .mod-panel, .crash, dialog { border-radius: 0 !important; }
      .crash { border: 0 !important; }`,
  });
  const webp = await tab.evaluate(async (data) => {
    const image = new Image();
    image.src = `data:image/png;base64,${data}`;
    await image.decode();
    const scale = Math.min(1, 2000 / image.width);
    const canvas = document.createElement("canvas");
    canvas.width = image.width * scale;
    canvas.height = image.height * scale;
    const context = canvas.getContext("2d");
    context.imageSmoothingQuality = "high";
    context.drawImage(image, 0, 0, canvas.width, canvas.height);
    return { size: `${canvas.width} by ${canvas.height}`, data: canvas.toDataURL("image/webp", 0.88).split(",")[1] };
  }, png.toString("base64"));
  await writeFile(new URL(`${name}.webp`, out), webp.data, "base64");
  console.log(`${name}.webp, ${webp.size}`);
  await tab.close();
}

try {
  await mkdir(out, { recursive: true });
  // Goes on after a problem, so that one run shows all of them.
  const results = await Promise.allSettled((wanted.length ? wanted : [...Object.keys(pictures), "social"]).map((name) =>
      name === "social" ? takeSocial() : name === "clip" ? takeClip() : take(name),
    ),
  );
  for (const { reason } of results) {
    if (!reason) continue;
    failed = true;
    console.error(reason.message);
  }
} finally {
  await browser.close();
  await vite.close();
}
if (failed) process.exit(1);
