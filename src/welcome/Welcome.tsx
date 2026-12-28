import { useEffect, useState } from "react";
import { loaderNames } from "../api";
import { runWith } from "../downloads/newPacks";
import type { ExpectPack } from "../App";
import { launcherWorlds, type LauncherWorld, packOfWorlds } from "../history/api";
import { type AppPack, bringOver, otherApps, otherPacks } from "../packsApi";
import { aboutWorld } from "../worlds/FromLauncher";
import "./welcome.css";

const KEY = "welcomed";
const keyOf = (pack: AppPack) => `${pack.app}/${pack.folder}`;

interface Offered {
  packs: AppPack[];
  worlds: LauncherWorld[];
}

/**
 * What to offer when Packyard is opened for the first time: it has no packs of its
 * own yet, and other launchers do, or there are worlds of normal Minecraft.
 * `looking` until that is known.
 */
export function useWelcome(packs: number | null) {
  const [seen, setSeen] = useState(() => localStorage.getItem(KEY) !== null);
  const [found, setFound] = useState<Offered | null>(null);
  const done = () => {
    localStorage.setItem(KEY, "1");
    setSeen(true);
  };
  const fresh = !seen && packs === 0;

  useEffect(() => {
    // Whoever has a pack already isn't new here.
    if (!seen && packs) done();
  }, [seen, packs]);

  useEffect(() => {
    // Find packs says what is wrong if the other launchers can't be read.
    if (!fresh) return;
    void Promise.all([otherPacks().catch(() => []), launcherWorlds(null).catch(() => [])]).then(
      ([packs, worlds]) => setFound({ packs, worlds }),
    );
  }, [fresh]);

  return {
    looking: fresh && found === null,
    offered: fresh && found && found.packs.length + found.worlds.length > 0 ? found : null,
    done,
  };
}

const worldKey = (world: LauncherWorld) => `world/${world.folder}`;
const count = (n: number, what: string) => `${n} ${what}${n === 1 ? "" : "s"}`;

export function Welcome(props: Offered & { expectPack: ExpectPack; onDone: () => void }) {
  const [chosen, setChosen] = useState<ReadonlySet<string>>(new Set());
  // Packyard can't copy a pack with a loader that it doesn't know.
  const usable = props.packs.filter((pack) => pack.loader);
  const packs = usable.filter((pack) => chosen.has(keyOf(pack)));
  const worlds = props.worlds.filter((world) => chosen.has(worldKey(world)));
  const keys = [...usable.map(keyOf), ...props.worlds.map(worldKey)];
  const all = chosen.size === keys.length;

  function toggle(key: string) {
    const next = new Set(chosen);
    if (!next.delete(key)) next.add(key);
    setChosen(next);
  }

  function importChosen() {
    const run = runWith(props.expectPack);
    for (const pack of packs) {
      run({
        label: `Copying ${pack.name}`,
        key: keyOf(pack),
        work: (onStep) => bringOver(pack, onStep),
      });
    }
    if (worlds.length) {
      const folders = worlds.map((world) => world.folder);
      run({
        label: `Copying ${count(worlds.length, "world")}`,
        key: "launcher worlds",
        work: (onStep) => packOfWorlds(folders, onStep),
      });
    }
    props.onDone();
  }

  return (
    <div className="welcome">
      <h1>{props.packs.length > 0 ? "Bring your packs along" : "Bring your worlds along"}</h1>
      <p className="about">
        {props.packs.length > 0
          ? "Pick what to import from your other launchers, worlds and settings included. Nothing changes over there."
          : "Pick the worlds to copy from normal Minecraft. Nothing changes over there."}
      </p>
      <button
        className="quiet"
        disabled={keys.length === 0}
        onClick={() => setChosen(new Set(all ? [] : keys))}
      >
        {all && keys.length > 0 ? "Select none" : "Select all"}
      </button>
      {[...new Set(props.packs.map((pack) => pack.app))].map((app) => (
        <fieldset key={app}>
          <legend>{otherApps[app]}</legend>
          {props.packs
            .filter((pack) => pack.app === app)
            .map((pack) => (
              <label className="check" key={pack.folder}>
                <input
                  type="checkbox"
                  disabled={!pack.loader}
                  checked={chosen.has(keyOf(pack))}
                  onChange={() => toggle(keyOf(pack))}
                />
                <span className="name">{pack.name}</span>
                <span className="what">
                  {pack.loader ? loaderNames[pack.loader] : "Unknown mod loader,"} {pack.minecraft}
                  {/* Packs can share a name, but never a folder. */}
                  {pack.folder !== pack.name && ` · folder ${pack.folder}`}
                </span>
              </label>
            ))}
        </fieldset>
      ))}
      {props.worlds.length > 0 && (
        <fieldset>
          <legend>Worlds from normal Minecraft</legend>
          <p>
            These go together in a new pack without mods.
            {new Set(props.worlds.map((world) => world.minecraft)).size > 1 &&
              " The pack gets the newest Minecraft among them, so older worlds are updated there when you play them. The originals stay as they are."}
          </p>
          {props.worlds.map((world) => (
            <label className="check" key={world.folder}>
              <input
                type="checkbox"
                checked={chosen.has(worldKey(world))}
                onChange={() => toggle(worldKey(world))}
              />
              <span className="name">{world.name}</span>
              <span className="what">{aboutWorld(world)}</span>
            </label>
          ))}
        </fieldset>
      )}
      <div className="buttons">
        <span>
          {props.packs.length > 0
            ? "You can also do this later, under Find packs."
            : "You can also do this later, in a pack under Worlds and logs."}
        </span>
        <button onClick={props.onDone}>Start fresh</button>
        <button className="primary" disabled={chosen.size === 0} onClick={importChosen}>
          {chosen.size === 0
            ? "Import"
            : `Import ${[
                packs.length > 0 && count(packs.length, "pack"),
                worlds.length > 0 && count(worlds.length, "world"),
              ]
                .filter(Boolean)
                .join(" and ")}`}
        </button>
      </div>
    </div>
  );
}
