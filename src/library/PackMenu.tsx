import { useId, useState } from "react";
import type { ExpectPack, Notice } from "../App";
import type { Pack } from "../api";
import { ChangeDialog, type VersionChange, VersionChoices } from "../ChangeVersion";
import { downloads } from "../downloads/downloads";
import { Glyph } from "../icons";
import { Dialog, Problem } from "../ui";
import * as api from "./api";
import { DeletePack } from "./DeletePack";

interface Props {
  pack: Pack;
  info: api.PackInfo | undefined;
  /** Every group there is. */
  groups: string[];
  /** There are other packs to put this one above. */
  canPin: boolean;
  onPinned: () => void;
  onCopied: (pack: Pack) => void;
  onGrouped: () => void;
  onDeleted: () => void;
  onError: (error: unknown) => void;
  onChange: (pack: Pack) => void;
  onNotice: (notice: Notice) => void;
  expectPack: ExpectPack;
}

type Task = "copy" | "group" | "delete" | VersionChange;

/** What can be done with a pack without opening it. */
export function PackMenu(props: Props) {
  const { pack } = props;
  const menu = useId();
  const [task, setTask] = useState<Task | null>(null);
  const close = () => setTask(null);
  const choice = (next: Task) => ({
    popoverTarget: menu,
    popoverTargetAction: "hide" as const,
    onClick: () => setTask(next),
  });
  return (
    <>
      <button className="pack-more" aria-label={`More for ${pack.name}`} popoverTarget={menu}>
        <Glyph name="more" />
      </button>
      <div className="pack-menu" id={menu} popover="auto">
        {props.canPin && (
          <button
            popoverTarget={menu}
            popoverTargetAction="hide"
            onClick={() =>
              void api
                .pinPack(pack.id, !props.info?.pinned)
                .then(props.onPinned, props.onError)
            }
          >
            <Glyph name="pin" />
            {props.info?.pinned ? "Unpin" : "Pin to the top"}
          </button>
        )}
        <VersionChoices pack={pack} menu={menu} onPick={setTask} />
        <button {...choice("copy")}>
          <Glyph name="copy" />
          Make a copy
        </button>
        <button {...choice("group")}>
          <Glyph name="folder" />
          Move to a group
        </button>
        <button className="delete" {...choice("delete")}>
          <Glyph name="bin" />
          Delete
        </button>
      </div>
      {(task === "minecraft" || task === "loader") && (
        <ChangeDialog {...props} only={task} onClose={close} />
      )}
      {task === "copy" && <CopyPack {...props} onClose={close} />}
      {task === "group" && <ChooseGroup {...props} onClose={close} />}
      {task === "delete" && <DeletePack {...props} onClose={close} />}
    </>
  );
}

function CopyPack({ pack, info, onCopied, onClose }: Props & { onClose: () => void }) {
  const [name, setName] = useState(`${pack.name} copy`);
  const [worlds, setWorlds] = useState(false);
  const count = info?.worlds ?? 0;

  function copy() {
    onClose();
    downloads.run({
      label: `Copying ${pack.name}`,
      pack,
      work: (onStep) => api.copyPack(pack.id, name, worlds, onStep),
      done: onCopied,
    });
  }

  return (
    <Dialog title={`Copy ${pack.name}`} onClose={onClose}>
      <form
        onSubmit={(e) => {
          e.preventDefault();
          copy();
        }}
      >
        <label>
          Name of the copy
          <input
            value={name}
            maxLength={80}
            onChange={(e) => setName(e.target.value)}
            autoFocus
          />
        </label>
        {count > 0 && (
          <label className="copy-worlds">
            <input
              type="checkbox"
              checked={worlds}
                onChange={(e) => setWorlds(e.target.checked)}
            />
            Also copy {count === 1 ? "its world" : `its ${count} worlds`}
          </label>
        )}
        <div className="buttons">
          <button type="button" onClick={onClose}>
            Cancel
          </button>
          <button className="primary" disabled={!name.trim()}>
            Make the copy
          </button>
        </div>
      </form>
    </Dialog>
  );
}

function ChooseGroup({ pack, info, groups, onGrouped, onClose }: Props & { onClose: () => void }) {
  const [name, setName] = useState("");
  const [error, setError] = useState("");
  const now = info?.group ?? null;

  async function move(group: string | null) {
    try {
      await api.setGroup(pack.id, group);
      onClose();
      onGrouped();
    } catch (e) {
      setError(String(e));
    }
  }

  return (
    <Dialog title={`Move ${pack.name} to a group`} onClose={onClose}>
      <form
        onSubmit={(e) => {
          e.preventDefault();
          void move(name);
        }}
      >
        {groups.length > 0 && (
          <div className="chips" role="group" aria-label="Groups">
            {groups.map((group) => (
              <button
                key={group}
                type="button"
                aria-pressed={group === now}
                onClick={() => void move(group)}
              >
                {group}
              </button>
            ))}
            {now && (
              <button type="button" onClick={() => void move(null)}>
                No group
              </button>
            )}
          </div>
        )}
        <label>
          New group
          <input
            value={name}
            maxLength={40}
            placeholder="With friends"
            onChange={(e) => setName(e.target.value)}
            autoFocus
          />
        </label>
        {error && (
          <p className="error" role="alert">
            <Problem text={error} />
          </p>
        )}
        <div className="buttons">
          <button type="button" onClick={onClose}>
            Cancel
          </button>
          <button className="primary" disabled={!name.trim()}>
            Make the group
          </button>
        </div>
      </form>
    </Dialog>
  );
}
