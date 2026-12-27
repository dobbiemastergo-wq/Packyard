import { useEffect, useState } from "react";
import type { Pack } from "../api";
import type { World, WorldBackup } from "../history/api";
import { when } from "../history/words";
import { Dialog, Problem, Progress } from "../ui";
import { type Carried, carriedInBackup } from "./api";

/** Shows what the player carried in a backup, before they get it back. */
export function OnlyInventory(props: {
  pack: Pack;
  world: World;
  backup: WorldBackup;
  onConfirm: () => void;
  onClose: () => void;
}) {
  const { pack, world, backup } = props;
  const [carried, setCarried] = useState<Carried[] | null>(null);
  const [error, setError] = useState("");

  useEffect(() => {
    carriedInBackup(pack.id, world.folder, backup.id).then(setCarried, (e) => setError(String(e)));
  }, [pack.id, world.folder, backup.id]);

  return (
    <Dialog title="Get only your inventory back?" onClose={props.onClose}>
      {!carried && !error && <Progress label="Looking in the backup" step={null} />}
      {carried?.length === 0 && (
        <p>You carried nothing on {when(backup.created)}, so there is nothing to get back.</p>
      )}
      {carried && carried.length > 0 && (
        <>
          <p>
            This replaces what you carry in {world.name} now with what you had on{" "}
            {when(backup.created)}. The rest of the world stays as it is.
          </p>
          <ul className="carried" aria-label="What you get back">
            {carried.map(({ name, count }) => (
              <li key={name}>
                {name}
                <span>{count}</span>
              </li>
            ))}
          </ul>
          <p>
            Items in extra slots from mods, such as rings, don't change. A backup of the world is
            made first.
          </p>
        </>
      )}
      {error && (
        <p className="error" role="alert">
          <Problem text={error} />
        </p>
      )}
      <div className="buttons">
        <button onClick={props.onClose}>Cancel</button>
        <button className="primary" disabled={!carried?.length} onClick={props.onConfirm}>
          Get it back
        </button>
      </div>
    </Dialog>
  );
}
