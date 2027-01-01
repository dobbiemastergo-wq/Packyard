import { useEffect, useState } from "react";
import { listPacks, type Pack } from "../api";
import { Dialog } from "../ui";
import { createWorld, type View } from "./api";

/** Whether Packyard can make a world for this version: 1.18.2 and newer. */
export function canMakeWorlds(minecraft: string): boolean {
  const [first, second, patch = 0] = minecraft.split(".").map(Number);
  return first > 1 || (first === 1 && (second > 18 || (second === 18 && patch >= 2)));
}

/** Puts a new world with the map's seed in a pack. */
export function NewWorld(props: { view: View; onClose: () => void; onError: (error: unknown) => void }) {
  const { minecraft, seed, large } = props.view;
  const [packs, setPacks] = useState<Pack[]>();
  const [pack, setPack] = useState("");
  const [name, setName] = useState("New world");
  const [creative, setCreative] = useState(false);
  const [busy, setBusy] = useState(false);
  const [made, setMade] = useState(false);

  useEffect(() => {
    listPacks().then(({ packs }) => {
      const fit = packs.filter((p) => p.minecraft === minecraft);
      setPacks(fit);
      setPack(fit[0]?.id ?? "");
    }, props.onError);
  }, []);

  async function make() {
    setBusy(true);
    try {
      await createWorld(pack, name, seed, large, creative);
      setMade(true);
    } catch (error) {
      props.onError(error);
    } finally {
      setBusy(false);
    }
  }

  return (
    <Dialog title="New world with this seed" onClose={props.onClose}>
      {made ? (
        <p role="status">
          {name} is in the pack. Play the pack and open it under Singleplayer.
        </p>
      ) : packs && !packs.length ? (
        <p>You need a pack for Minecraft {minecraft} first.</p>
      ) : (
        <form
          className="new-world"
          onSubmit={(e) => {
            e.preventDefault();
            void make();
          }}
        >
          <label>
            Name
            <input value={name} onChange={(e) => setName(e.target.value)} />
          </label>
          <label>
            Pack
            <select value={pack} onChange={(e) => setPack(e.target.value)}>
              {packs?.map((p) => (
                <option key={p.id} value={p.id}>
                  {p.name}
                </option>
              ))}
            </select>
          </label>
          <label className="check">
            <input type="checkbox" checked={creative} onChange={(e) => setCreative(e.target.checked)} />
            Creative, with cheats
          </label>
        </form>
      )}
      <div className="buttons" data-keep={busy || undefined}>
        <button onClick={props.onClose}>{made ? "Done" : "Cancel"}</button>
        {!made && !!packs?.length && (
          <button className="primary" disabled={busy || !pack || !name.trim()} onClick={() => void make()}>
            Make world
          </button>
        )}
      </div>
    </Dialog>
  );
}
