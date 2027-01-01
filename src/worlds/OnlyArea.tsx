import { useEffect, useState } from "react";
import type { Pack } from "../api";
import type { World, WorldBackup } from "../history/api";
import { when } from "../history/words";
import { Dialog, Problem, Progress } from "../ui";
import { type Area, type AreaChoices, areaChoices } from "./api";

/** In chunks to every side of the middle one, which is 16 blocks wide itself. */
const reaches = [1, 3, 7, 15];
const blocks = (reach: number) => (2 * reach + 1) * 16;
const FARTHEST = 30_000_000;

/** A whole number of blocks, or null if the text isn't one. */
export function place(text: string): number | null {
  if (!/^\s*-?\d+([.,]\d+)?\s*$/.test(text)) return null;
  const number = Math.floor(Number(text.replace(",", ".")));
  return Math.abs(number) <= FARTHEST ? number : null;
}

/** Asks which area of a world has to be what it was in a backup. */
export function OnlyArea(props: {
  pack: Pack;
  world: World;
  backup: WorldBackup;
  onConfirm: (area: Area) => void;
  onClose: () => void;
}) {
  const { pack, world, backup } = props;
  const [choices, setChoices] = useState<AreaChoices | null>(null);
  const [dimension, setDimension] = useState("");
  const [x, setX] = useState("");
  const [z, setZ] = useState("");
  const [reach, setReach] = useState(3);
  const [error, setError] = useState("");
  /** Another place or size than it started with, which closing would forget. */
  const [changed, setChanged] = useState(false);

  useEffect(() => {
    let current = true;
    areaChoices(pack.id, world.folder, backup.id).then(
      (found) => {
        if (!current) return;
        const { dimensions, standing } = found;
        const here = dimensions.find((d) => d.id === standing?.dimension);
        setChoices(found);
        setDimension((here ?? dimensions[0])?.id ?? "");
        if (!here || !standing) return;
        setX(String(standing.x));
        setZ(String(standing.z));
      },
      (e) => current && setError(String(e)),
    );
    return () => {
      current = false;
    };
  }, [pack.id, world.folder, backup.id]);

  const middle = { x: place(x), z: place(z) };
  const area =
    dimension && middle.x !== null && middle.z !== null
      ? { dimension, x: middle.x, z: middle.z, reach }
      : null;

  return (
    <Dialog title="Bring back only an area?" onClose={props.onClose}>
      {!choices && !error && <Progress label="Looking in the backup" step={null} />}
      {choices?.dimensions.length === 0 && <p>There is no land in this backup.</p>}
      {choices && choices.dimensions.length > 0 && (
        <form
          onSubmit={(e) => {
            e.preventDefault();
            if (area) props.onConfirm(area);
          }}
        >
          <p>
            Everything there becomes what it was on {when(backup.created)}: blocks, chests and
            animals. What was built there later is gone. The rest of {world.name} stays as it is.
          </p>
          <div className="area-place">
            <label>
              Dimension
              <select
                value={dimension}
                onChange={(e) => {
                  setDimension(e.target.value);
                  setChanged(true);
                }}
              >
                {choices.dimensions.map(({ id, name }) => (
                  <option key={id} value={id}>
                    {name}
                  </option>
                ))}
              </select>
            </label>
            <label>
              Size
              <select
                value={reach}
                onChange={(e) => {
                  setReach(Number(e.target.value));
                  setChanged(true);
                }}
              >
                {reaches.map((r) => (
                  <option key={r} value={r}>
                    {blocks(r)} by {blocks(r)} blocks
                  </option>
                ))}
              </select>
            </label>
            <label>
              Middle, X
              <input value={x} inputMode="numeric" onChange={(e) => setX(e.target.value)} />
            </label>
            <label>
              Middle, Z
              <input value={z} inputMode="numeric" onChange={(e) => setZ(e.target.value)} />
            </label>
          </div>
          <p>
            {choices.standing && "This starts at where you are in the world. "}
            In the game, F3 shows X and Z. A backup of the world is made first.
          </p>
        </form>
      )}
      {error && (
        <p className="error" role="alert">
          <Problem text={error} />
        </p>
      )}
      <div className="buttons" data-keep={changed || undefined}>
        <button onClick={props.onClose}>Cancel</button>
        <button
          className="primary"
          disabled={!area}
          onClick={() => area && props.onConfirm(area)}
        >
          Bring it back
        </button>
      </div>
    </Dialog>
  );
}
