import { useCallback, useEffect, useState } from "react";
import { listPacks, type Pack } from "../api";
import { Dialog, Problem, Status } from "../ui";
import { Check, Setting } from "./controls";
import * as api from "./gameSettingsApi";
import { useSaved } from "./useSaved";

function usePacks(onError: (error: unknown) => void) {
  const [packs, setPacks] = useState<Pack[]>([]);
  useEffect(() => {
    listPacks().then((list) => setPacks(list.packs), onError);
  }, [onError]);
  return packs;
}

/** Whose options and keybinds new packs start with. */
export function NewPacks({ onError }: { onError: (error: unknown) => void }) {
  const packs = usePacks(onError);
  const [settings, setSettings] = useSaved(
    api.newPackSettings,
    api.saveNewPackSettings,
    onError,
  );
  if (!settings) return null;

  const { from } = settings;
  const chosen = typeof from === "string" ? from : from.pack;
  const choose = (value: string) =>
    setSettings({
      ...settings,
      from:
        value === "latest" || value === "minecraft" || value === "nothing"
          ? value
          : { pack: value },
    });

  return (
    <Setting
      title="Options for new packs"
      text="Your options and keybinds, unless a pack brings its own."
    >
      <select
        aria-label="Take options from"
        value={chosen}
        onChange={(e) => choose(e.target.value)}
      >
        <option value="latest">From the pack you played last</option>
        <option value="minecraft">From Minecraft without a pack</option>
        {typeof from === "object" && !packs.some((pack) => pack.id === from.pack) && (
          <option value={from.pack}>From a pack that is gone</option>
        )}
        {packs.map((pack) => (
          <option key={pack.id} value={pack.id}>
            From {pack.name}
          </option>
        ))}
        <option value="nothing">Minecraft's standard options</option>
      </select>
      {from !== "nothing" && (
        <Check
          label="Also the server list"
          checked={settings.servers}
          onChange={(servers) => setSettings({ ...settings, servers })}
        />
      )}
    </Setting>
  );
}

function CopyDialog(props: { pack: Pack; others: Pack[]; onClose: () => void }) {
  const { pack, others } = props;
  const [chosen, setChosen] = useState<string[]>([]);
  const [servers, setServers] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [copies, setCopies] = useState<api.SettingsCopy[] | null>(null);
  const all = chosen.length === others.length;

  async function copy() {
    setBusy(true);
    setError("");
    try {
      setCopies(await api.copyGameSettings(pack.id, chosen, servers));
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }

  if (copies) {
    return (
      <Dialog title="Options and keybinds" onClose={props.onClose}>
        <ul className="copies">
          {copies.map((copy, i) => (
            <li key={i}>
              <strong>{copy.name}</strong>
              {copy.error ? (
                <Status kind="bad" text={copy.error} />
              ) : copy.keys ? (
                <Status kind="safe" text="Copied" />
              ) : (
                <Status
                  kind="careful"
                  text="Copied without keybinds, because this Minecraft version stores them differently"
                />
              )}
            </li>
          ))}
        </ul>
        <p>You can undo this in the settings of each pack.</p>
        <div className="buttons">
          <button className="primary" onClick={props.onClose}>
            Done
          </button>
        </div>
      </Dialog>
    );
  }

  return (
    <Dialog title={`Copy options from ${pack.name}`} onClose={props.onClose}>
      <p>Choose the packs that get these Minecraft options and keybinds.</p>
      <div className="checks">
        {others.length > 1 && (
          <Check
            label="All packs"
            checked={all}
            onChange={(checked) => setChosen(checked ? others.map((other) => other.id) : [])}
          />
        )}
        {others.map((other) => (
          <Check
            key={other.id}
            label={other.name}
            checked={chosen.includes(other.id)}
            onChange={(checked) =>
              setChosen(checked ? [...chosen, other.id] : chosen.filter((id) => id !== other.id))
            }
          />
        ))}
      </div>
      <Check label="Also add the servers to their lists" checked={servers} onChange={setServers} />
      {error && (
        <p className="error" role="alert">
          <Problem text={error} />
        </p>
      )}
      <div className="buttons" data-keep={busy || undefined}>
        <button onClick={props.onClose}>Cancel</button>
        <button
          className="primary"
          disabled={busy || chosen.length === 0}
          onClick={() => void copy()}
        >
          {busy ? "Copying…" : "Copy"}
        </button>
      </div>
    </Dialog>
  );
}

/** Copies this pack's options to others, or undoes what was copied to this one. */
export function ShareOptions(props: { pack: Pack; onError: (error: unknown) => void }) {
  const { pack, onError } = props;
  const others = usePacks(onError).filter((other) => other.id !== pack.id);
  const [copying, setCopying] = useState(false);
  const [undoable, setUndoable] = useState(false);

  const check = useCallback(
    () => api.canUndoGameSettings(pack.id).then(setUndoable, onError),
    [pack.id, onError],
  );
  useEffect(() => void check(), [check]);

  async function undo() {
    try {
      await api.undoGameSettings(pack.id);
    } catch (error) {
      onError(error);
    }
    await check();
  }

  return (
    <Setting
      title="Options and keybinds"
      text={
        undoable
          ? "Options from another pack were copied to this one."
          : "For your other packs."
      }
    >
      <div className="buttons">
        <button disabled={others.length === 0} onClick={() => setCopying(true)}>
          Copy to other packs
        </button>
        {undoable && (
          <button className="quiet" onClick={() => void undo()}>
            Put the old options back
          </button>
        )}
      </div>
      {copying && <CopyDialog pack={pack} others={others} onClose={() => setCopying(false)} />}
    </Setting>
  );
}
