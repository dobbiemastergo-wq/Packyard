import { useState } from "react";
import type { Notice } from "../App";
import type { Pack } from "../api";
import { downloads } from "../downloads/downloads";
import { bringWorld, type LauncherWorld } from "../history/api";
import { size, when } from "../history/words";
import { Dialog } from "../ui";

/** What to know about a world before choosing it. */
export const aboutWorld = (world: LauncherWorld) =>
  [
    world.minecraft && `Minecraft ${world.minecraft}`,
    size(world.size),
    world.last_played !== null && `Played ${when(world.last_played)}`,
  ]
    .filter(Boolean)
    .join(" · ");

/** Copies worlds of normal Minecraft to a pack. */
export function FromLauncher(props: {
  pack: Pack;
  worlds: LauncherWorld[];
  onAdded: () => void;
  onNotice: (notice: Notice) => void;
  onClose: () => void;
}) {
  const { pack, worlds } = props;
  const [chosen, setChosen] = useState<ReadonlySet<string>>(new Set());
  const picked = worlds.filter((world) => chosen.has(world.folder));
  const newer = picked.filter((world) => world.newer);

  function toggle(folder: string) {
    const next = new Set(chosen);
    if (!next.delete(folder)) next.add(folder);
    setChosen(next);
  }

  function start() {
    for (const world of picked) {
      downloads.run({
        label: `Copying ${world.name}`,
        pack,
        work: (onStep) => bringWorld(pack.id, world.folder, onStep),
        done: () => {
          props.onAdded();
          props.onNotice({ text: `${world.name} was copied to ${pack.name}` });
        },
      });
    }
    props.onClose();
  }

  return (
    <div className="from-launcher">
      <Dialog title="Worlds from normal Minecraft" onClose={props.onClose}>
        <p>This makes a copy in {pack.name}. The originals stay as they are.</p>
        <div className="checks">
          {worlds.map((world) => (
            <label className="check" key={world.folder}>
              <input
                type="checkbox"
                checked={chosen.has(world.folder)}
                onChange={() => toggle(world.folder)}
              />
              <span className="what">
                <strong>{world.name}</strong>
                <span>{aboutWorld(world)}</span>
              </span>
            </label>
          ))}
        </div>
        {newer.length > 0 && (
          <p className="careful">
            {newer.map((world) => world.name).join(", ")}{" "}
            {newer.length === 1 ? "was" : "were"} last played in a newer Minecraft than this
            pack&apos;s {pack.minecraft}. Opening the copy here can damage it.
          </p>
        )}
        <div className="buttons" data-keep={chosen.size > 0 || undefined}>
          <button onClick={props.onClose}>Cancel</button>
          <button className="primary" disabled={picked.length === 0} onClick={start}>
            {picked.length === 0
              ? "Copy"
              : `Copy ${picked.length} ${picked.length === 1 ? "world" : "worlds"}`}
          </button>
        </div>
      </Dialog>
    </div>
  );
}
