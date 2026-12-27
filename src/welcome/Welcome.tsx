import { useEffect, useState } from "react";
import { loaderNames } from "../api";
import { runWith } from "../downloads/newPacks";
import type { ExpectPack } from "../App";
import { type AppPack, bringOver, otherApps, otherPacks } from "../packsApi";
import "./welcome.css";

const KEY = "welcomed";
const keyOf = (pack: AppPack) => `${pack.app}/${pack.folder}`;

/**
 * The packs to offer when Packyard is opened for the first time: it has none of
 * its own yet, and other launchers do. `looking` until that is known.
 */
export function useWelcome(packs: number | null) {
  const [seen, setSeen] = useState(() => localStorage.getItem(KEY) !== null);
  const [found, setFound] = useState<AppPack[] | null>(null);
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
    if (fresh) otherPacks().then(setFound, () => setFound([]));
  }, [fresh]);

  return {
    looking: fresh && found === null,
    offered: fresh && found?.length ? found : null,
    done,
  };
}

export function Welcome(props: { packs: AppPack[]; expectPack: ExpectPack; onDone: () => void }) {
  const [chosen, setChosen] = useState<ReadonlySet<string>>(new Set());
  // Packyard can't copy a pack with a loader that it doesn't know.
  const usable = props.packs.filter((pack) => pack.loader);
  const all = chosen.size === usable.length;

  function toggle(key: string) {
    const next = new Set(chosen);
    if (!next.delete(key)) next.add(key);
    setChosen(next);
  }

  function importChosen() {
    const run = runWith(props.expectPack);
    for (const pack of usable.filter((p) => chosen.has(keyOf(p)))) {
      run({
        label: `Copying ${pack.name}`,
        key: keyOf(pack),
        work: (onStep) => bringOver(pack, onStep),
      });
    }
    props.onDone();
  }

  return (
    <div className="welcome">
      <h1>Bring your packs along</h1>
      <p className="about">
        Pick what to import from your other launchers, worlds and settings included. Nothing changes
        over there.
      </p>
      <button
        className="quiet"
        disabled={usable.length === 0}
        onClick={() => setChosen(new Set(all ? [] : usable.map(keyOf)))}
      >
        {all && usable.length > 0 ? "Select none" : "Select all"}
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
      <div className="buttons">
        <span>You can also do this later, under Find packs.</span>
        <button onClick={props.onDone}>Start fresh</button>
        <button className="primary" disabled={chosen.size === 0} onClick={importChosen}>
          {chosen.size === 0
            ? "Import"
            : `Import ${chosen.size} ${chosen.size === 1 ? "pack" : "packs"}`}
        </button>
      </div>
    </div>
  );
}
