import { useEffect, useState } from "react";
import type { Notice } from "../App";
import { listPacks, type Pack } from "../api";
import { downloads } from "../downloads/downloads";
import * as api from "../history/api";
import { when } from "../history/words";
import { ShortcutButton } from "../settings/desktop";
import { Dialog, Problem } from "../ui";
import { AboutWorld } from "./AboutWorld";
import {
  changeWorldSettings,
  type DataPack,
  restoreArea,
  restoreInventory,
  saveWorldZip,
} from "./api";
import { DataPacks, RemoveDataPack } from "./DataPacks";
import { MakeSmaller } from "./MakeSmaller";
import { OnlyArea } from "./OnlyArea";
import { OnlyInventory } from "./OnlyInventory";

type Step =
  | { kind: "choose" }
  | { kind: "restore"; backup: api.WorldBackup }
  | { kind: "inventory"; backup: api.WorldBackup }
  | { kind: "area"; backup: api.WorldBackup }
  | { kind: "smaller" }
  | { kind: "delete_backup"; backup: api.WorldBackup }
  | { kind: "remove_data_pack"; dataPack: DataPack }
  | { kind: "copy" }
  | { kind: "delete" };

/** What Packyard itself can unpack at most, in bytes. */
const MAX_MAP = 4 * 1024 ** 3;

const tabs = { about: "About", data_packs: "Data packs", backups: "Backups" };

/** Everything about one world, and what to do with it. */
export function WorldDialog(props: {
  pack: Pack;
  world: api.World;
  /** Closes this, and shows what is going on in the page. */
  work: (label: string, job: () => Promise<string>) => Promise<void>;
  /** Looks at the worlds again. */
  onRefresh: () => void;
  onNotice: (notice: Notice) => void;
  onClose: () => void;
}) {
  const { pack, world, work, onClose } = props;
  // Of a world that is gone, only the backups are left.
  const [tab, setTab] = useState<keyof typeof tabs>(world.here ? "about" : "backups");
  const [error, setError] = useState("");
  const [step, setStep] = useState<Step>({ kind: "choose" });
  const back = () => setStep({ kind: "choose" });

  function sendAsZip() {
    downloads.run({
      label: `Saving ${world.name} as a zip`,
      pack,
      hide: "until step",
      work: (onStep) => saveWorldZip(pack.id, world.folder, world.name, onStep),
      done: (saved) => {
        if (!saved) return;
        const how =
          world.size < MAX_MAP
            ? "A friend with Packyard can drag it onto a pack."
            : "It is too large to drag onto a pack, so your friend has to unzip it into the saves folder.";
        props.onNotice({
          text: `${world.name} was saved as a zip. ${how} They need the same mods.`,
          stay: true,
        });
      },
    });
    onClose();
  }

  if (step.kind === "restore") {
    const date = when(step.backup.created);
    return (
      <Question
        title={world.here ? `Go back to ${date}?` : `Bring ${world.name} back?`}
        text={
          world.here
            ? `${world.name} becomes what it was then. The world as it is now is kept as a backup, so you can undo this.`
            : `It comes back as it was on ${date}.`
        }
        action={world.here ? "Go back" : "Bring back"}
        onClose={back}
        onConfirm={() =>
          void work(world.here ? "Going back" : "Bringing it back", async () => {
            await api.restoreWorld(pack.id, world.folder, step.backup.id);
            return `${world.name} is back to how it was on ${date}`;
          })
        }
      />
    );
  }
  if (step.kind === "inventory") {
    const { backup } = step;
    return (
      <OnlyInventory
        pack={pack}
        world={world}
        backup={backup}
        onClose={back}
        onConfirm={() =>
          void work("Getting your inventory back", async () => {
            await restoreInventory(pack.id, world.folder, backup.id);
            return `You carry what you had on ${when(backup.created)}. The rest of ${world.name} is the same.`;
          })
        }
      />
    );
  }
  if (step.kind === "area") {
    const { backup } = step;
    return (
      <OnlyArea
        pack={pack}
        world={world}
        backup={backup}
        onClose={back}
        onConfirm={(area) =>
          void work("Bringing the area back", async () => {
            const all = await restoreArea(pack.id, world.folder, backup.id, area);
            const text = `The area around ${area.x}, ${area.z} is back to how it was on ${when(backup.created)}.`;
            return all ? text : `${text} Parts that weren't in the backup are as they were.`;
          })
        }
      />
    );
  }
  if (step.kind === "smaller") {
    return (
      <MakeSmaller
        pack={pack}
        world={world}
        onSmaller={props.onRefresh}
        onNotice={props.onNotice}
        onBack={back}
        onClose={onClose}
      />
    );
  }
  if (step.kind === "delete_backup") {
    return (
      <Question
        title="Delete this backup?"
        text={`The backup of ${world.name} from ${when(step.backup.created)} moves to the Recycle Bin.`}
        action="Delete backup"
        danger
        onClose={back}
        onConfirm={() =>
          void work("Deleting the backup", async () => {
            await api.deleteWorldBackup(pack.id, step.backup.id);
            return "The backup was moved to the Recycle Bin";
          })
        }
      />
    );
  }
  if (step.kind === "delete") {
    return (
      <Question
        title={`Delete ${world.name}?`}
        text="The world moves to the Recycle Bin, so you can still get it back. Its backups stay."
        action="Delete world"
        danger
        onClose={back}
        onConfirm={() =>
          void work(`Deleting ${world.name}`, async () => {
            await api.deleteWorld(pack.id, world.folder);
            return `${world.name} was moved to the Recycle Bin`;
          })
        }
      />
    );
  }
  if (step.kind === "remove_data_pack") {
    return (
      <RemoveDataPack
        pack={pack}
        world={world}
        dataPack={step.dataPack}
        onRemoved={props.onRefresh}
        onClose={back}
      />
    );
  }
  if (step.kind === "copy") {
    return (
      <CopyWorld
        pack={pack}
        world={world}
        onClose={back}
        onCopy={(to) =>
          void work(`Copying ${world.name}`, async () => {
            await api.copyWorld(pack.id, world.folder, to.id);
            return `${world.name} was copied to ${to.name}`;
          })
        }
      />
    );
  }
  return (
    <div className="world-dialog">
      <Dialog title={world.name} onClose={onClose}>
        {world.here && (
          <div className="tabs page-tabs">
            {Object.entries(tabs).map(([key, title]) => (
              <button
                key={key}
                aria-pressed={key === tab}
                onClick={() => setTab(key as keyof typeof tabs)}
              >
                {title}
              </button>
            ))}
          </div>
        )}
        <div className="world-part">
          {tab === "about" ? (
            <AboutWorld
              pack={pack}
              world={world}
              onSave={(changes) =>
                void work(`Changing ${world.name}`, async () => {
                  await changeWorldSettings(pack.id, world.folder, changes);
                  return `${changes.name?.trim() ?? world.name} was changed`;
                })
              }
            />
          ) : tab === "data_packs" ? (
            <DataPacks
              pack={pack}
              world={world}
              onRemove={(dataPack) => setStep({ kind: "remove_data_pack", dataPack })}
              onNotice={props.onNotice}
            />
          ) : (
            <Backups
              world={world}
              onBackUp={() =>
                void work(`Backing up ${world.name}`, async () => {
                  await api.backUpWorld(pack.id, world.folder);
                  return `${world.name} was backed up`;
                })
              }
              onRestore={(backup) => setStep({ kind: "restore", backup })}
              onInventory={(backup) => setStep({ kind: "inventory", backup })}
              onArea={(backup) => setStep({ kind: "area", backup })}
              onDelete={(backup) => setStep({ kind: "delete_backup", backup })}
            />
          )}
        </div>
        {error && (
          <p className="error" role="alert">
            <Problem text={error} />
          </p>
        )}
        <div className="buttons">
          {world.here && (
            <>
              <button className="quiet" onClick={() => setStep({ kind: "delete" })}>
                Delete world
              </button>
              <button onClick={() => setStep({ kind: "smaller" })}>Make smaller</button>
              <button onClick={() => setStep({ kind: "copy" })}>Copy to a pack</button>
              <button onClick={sendAsZip}>Save as zip</button>
              {world.can_play && (
                <ShortcutButton
                  id={pack.id}
                  world={world.folder}
                  onError={(e) => setError(String(e))}
                />
              )}
            </>
          )}
          <button onClick={onClose}>Close</button>
        </div>
      </Dialog>
    </div>
  );
}

function Backups(props: {
  world: api.World;
  onBackUp: () => void;
  onRestore: (backup: api.WorldBackup) => void;
  onInventory: (backup: api.WorldBackup) => void;
  onArea: (backup: api.WorldBackup) => void;
  onDelete: (backup: api.WorldBackup) => void;
}) {
  const { world } = props;
  return (
    <>
      {world.here && (
        <button onClick={props.onBackUp}>Back up now</button>
      )}
      {world.backups.length === 0 && <p>This world has no backups yet.</p>}
      <ul className="world-backups">
        {world.backups.map((backup) => (
          <li key={backup.id}>
            <div className="what">
              <strong>{when(backup.created)}</strong>
              <span>
                {backup.reason}
                {backup.of_pack && " · with the whole pack"}
              </span>
            </div>
            {!backup.of_pack && (
              <button
                className="quiet"
                aria-label={`Delete the backup of ${when(backup.created)}`}
                onClick={() => props.onDelete(backup)}
              >
                Delete
              </button>
            )}
            {world.here && (
              <>
                <button
                  aria-label={`Only the inventory of ${when(backup.created)}`}
                  onClick={() => props.onInventory(backup)}
                >
                  Only inventory
                </button>
                <button
                  aria-label={`Only an area of ${when(backup.created)}`}
                  onClick={() => props.onArea(backup)}
                >
                  Only an area
                </button>
              </>
            )}
            <button
              aria-label={`${world.here ? "Go back" : "Bring back"} to ${when(backup.created)}`}
              onClick={() => props.onRestore(backup)}
            >
              {world.here ? "Go back" : "Bring back"}
            </button>
          </li>
        ))}
      </ul>
    </>
  );
}

function Question(props: {
  title: string;
  text: string;
  action: string;
  danger?: boolean;
  onConfirm: () => void;
  onClose: () => void;
}) {
  return (
    <Dialog title={props.title} onClose={props.onClose}>
      <p>{props.text}</p>
      <div className="buttons">
        <button onClick={props.onClose}>Cancel</button>
        <button className={props.danger ? "danger" : "primary"} onClick={props.onConfirm}>
          {props.action}
        </button>
      </div>
    </Dialog>
  );
}

function CopyWorld(props: {
  pack: Pack;
  world: api.World;
  onCopy: (to: Pack) => void;
  onClose: () => void;
}) {
  const { pack, world } = props;
  const [packs, setPacks] = useState<Pack[] | null>(null);
  const [chosen, setChosen] = useState("");
  const [error, setError] = useState("");

  useEffect(() => {
    listPacks().then(
      (list) => {
        const others = list.packs.filter((p) => p.id !== pack.id);
        setPacks(others);
        setChosen(others[0]?.id ?? "");
      },
      (e) => setError(String(e)),
    );
  }, [pack.id]);

  const to = packs?.find((p) => p.id === chosen);
  const from = world.minecraft ?? pack.minecraft;
  return (
    <Dialog title={`Copy ${world.name}`} onClose={props.onClose}>
      {packs?.length === 0 ? (
        <p>You have no other pack to copy it to.</p>
      ) : (
        <form
          onSubmit={(e) => {
            e.preventDefault();
            if (to) props.onCopy(to);
          }}
        >
          <label>
            To this pack
            <select value={chosen} onChange={(e) => setChosen(e.target.value)}>
              {packs?.map((p) => (
                <option key={p.id} value={p.id}>
                  {p.name} ({p.minecraft})
                </option>
              ))}
            </select>
          </label>
          <p>
            The world here stays as it is. In the copy, blocks and items from mods that the other
            pack doesn't have will disappear.
          </p>
          {to && to.minecraft !== from && (
            <p className="careful">
              This world is from Minecraft {from} and that pack uses {to.minecraft}. A newer
              Minecraft usually converts it, but an older one can break the copy.
            </p>
          )}
        </form>
      )}
      {error && (
        <p className="error">
          <Problem text={error} />
        </p>
      )}
      <div className="buttons">
        <button onClick={props.onClose}>Cancel</button>
        <button className="primary" disabled={!to} onClick={() => to && props.onCopy(to)}>
          Copy world
        </button>
      </div>
    </Dialog>
  );
}
