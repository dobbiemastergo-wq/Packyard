import { useCallback, useEffect, useState } from "react";
import { listPacks, type Pack } from "../api";
import { Dialog, Problem, Status } from "../ui";
import { Check, Setting } from "./controls";
import * as api from "./sharingApi";

/** Asks whose options all packs get, because the others' are replaced. */
function StartDialog(props: {
  packs: Pack[];
  onShare: (from: string) => Promise<void>;
  onClose: () => void;
}) {
  const [from, setFrom] = useState(props.packs[0]?.id ?? "");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");

  async function share() {
    setBusy(true);
    setError("");
    try {
      await props.onShare(from);
    } catch (e) {
      setError(String(e));
      setBusy(false);
    }
  }

  return (
    <Dialog title="Share options and keybinds" onClose={props.onClose}>
      <p>Which pack has them the way you like? The other packs get its options.</p>
      <select className="start-from" aria-label="Start with the options of" value={from} onChange={(e) => setFrom(e.target.value)}>
        {props.packs.map((pack) => (
          <option key={pack.id} value={pack.id}>
            {pack.name}
          </option>
        ))}
      </select>
      <p>Each pack can get its own back, in its settings.</p>
      {error && (
        <p className="error" role="alert">
          <Problem text={error} />
        </p>
      )}
      <div className="buttons">
        <button onClick={props.onClose}>Cancel</button>
        <button className="primary" disabled={busy || !from} onClick={() => void share()}>
          {busy ? "Sharing…" : "Share"}
        </button>
      </div>
    </Dialog>
  );
}

/** What every pack that takes part has the same. */
export function SharedSettings({ onError }: { onError: (error: unknown) => void }) {
  const [packs, setPacks] = useState<Pack[]>([]);
  const [choices, setChoices] = useState<api.SharingChoices | null>(null);
  const [skipped, setSkipped] = useState<string[]>([]);
  const [starting, setStarting] = useState(false);
  const [busy, setBusy] = useState(false);

  const load = useCallback(
    () => api.sharingChoices().then(setChoices, onError),
    [onError],
  );
  useEffect(() => {
    void load();
    listPacks().then((list) => setPacks(list.packs), onError);
  }, [load, onError]);
  if (!choices) return null;

  async function save(next: api.SharingChoices, from?: string) {
    setBusy(true);
    const report = await api.chooseSharing(next, from).finally(() => setBusy(false));
    setChoices(next);
    setSkipped(report.skipped);
  }
  const change = (next: api.SharingChoices) =>
    void save(next).catch((error) => {
      onError(error);
      void load();
    });
  const on = choices.options || choices.mods;

  return (
    <Setting
      title="Same in every pack"
      text="What you change in one pack, the others get before you play them."
    >
      <Check
        label="Options and keybinds"
        checked={choices.options}
        onChange={(options) => {
          if (busy) return;
          if (options && packs.length > 0) setStarting(true);
          else change({ ...choices, options });
        }}
      />
      <Check
        label="Mod settings, the ones you change from now on"
        checked={choices.mods}
        onChange={(mods) => !busy && change({ ...choices, mods })}
      />
      {on && packs.length > 0 && (
        <fieldset className="sharing">
          <legend>Packs that take part</legend>
          {packs.map((pack) => (
            <Check
              key={pack.id}
              label={pack.name}
              checked={!choices.excluded.includes(pack.id)}
              onChange={(included) =>
                !busy &&
                change({
                  ...choices,
                  excluded: included
                    ? choices.excluded.filter((id) => id !== pack.id)
                    : [...choices.excluded, pack.id],
                })
              }
            />
          ))}
        </fieldset>
      )}
      {skipped.length > 0 && (
        <Status kind="careful" text={`Not changed yet: ${skipped.join(", ")}`} />
      )}
      {starting && (
        <StartDialog
          packs={packs}
          onClose={() => setStarting(false)}
          onShare={async (from) => {
            await save({ ...choices, options: true }, from);
            setStarting(false);
          }}
        />
      )}
    </Setting>
  );
}

/** Whether this pack takes part, and the way back to what it had. */
export function PackShared(props: { pack: Pack; onError: (error: unknown) => void }) {
  const { pack, onError } = props;
  const [state, setState] = useState<api.PackSharing | null>(null);
  const [busy, setBusy] = useState(false);

  const load = useCallback(
    () => api.packSharing(pack.id).then(setState, onError),
    [pack.id, onError],
  );
  useEffect(() => void load(), [load]);
  if (!state || (!state.on && !state.replaced)) return null;

  async function run(work: () => Promise<unknown>) {
    setBusy(true);
    try {
      await work();
    } catch (error) {
      onError(error);
    }
    await load();
    setBusy(false);
  }
  const include = (included: boolean) =>
    run(async () => {
      const choices = await api.sharingChoices();
      const others = choices.excluded.filter((id) => id !== pack.id);
      await api.chooseSharing({ ...choices, excluded: included ? others : [...others, pack.id] });
    });

  return (
    <Setting
      title="Same in every pack"
      text={state.replaced ? "Some of this pack's own settings were replaced." : undefined}
    >
      {state.on && (
        <Check
          label="This pack takes part"
          checked={state.included}
          onChange={(included) => !busy && void include(included)}
        />
      )}
      {state.replaced && (
        <div className="buttons">
          <button
            disabled={busy}
            onClick={() => void run(() => api.putBackOwnSettings(pack.id))}
          >
            Put this pack's own back
          </button>
        </div>
      )}
    </Setting>
  );
}
