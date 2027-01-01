import { useState } from "react";
import type { Pack } from "../api";
import { kindOf, matches } from "../contentApi";
import { Dialog, Icon, Problem } from "../ui";
import * as api from "./api";
import { arrange } from "./arrange";

/** Makes a group of mods, or changes one. */
export function EditGroup(props: {
  pack: Pack;
  /** Nothing for a new one. */
  group: api.ModGroup | null;
  /** The paths already chosen for a new one. */
  initial?: string[];
  groups: api.ModGroup[];
  onSaved: () => void;
  onClose: () => void;
}) {
  const { pack, group } = props;
  const [name, setName] = useState(group?.name ?? "");
  const [chosen, setChosen] = useState(new Set(group?.paths ?? props.initial));
  const [text, setText] = useState("");
  /** Ticks that aren't saved yet. */
  const [ticked, setTicked] = useState(false);
  const [error, setError] = useState("");
  const mods = arrange(
    pack.files.filter((f) => kindOf(f) === "mod"),
    null,
    { text: "", filter: "all", sort: "name" },
  );
  const otherGroup = (path: string) =>
    props.groups.find((g) => g.name !== group?.name && g.paths.includes(path));

  function flip(path: string) {
    const next = new Set(chosen);
    if (!next.delete(path)) next.add(path);
    setChosen(next);
    setTicked(true);
  }

  async function save(paths: string[]) {
    try {
      await api.saveModGroup(pack.id, group?.name ?? null, name.trim() || (group?.name ?? ""), paths);
      props.onSaved();
      props.onClose();
    } catch (e) {
      setError(String(e));
    }
  }

  return (
    <Dialog title={group ? `Change ${group.name}` : "Make a group"} onClose={props.onClose}>
      <form
        onSubmit={(e) => {
          e.preventDefault();
          void save([...chosen]);
        }}
      >
        <label>
          Name
          <input
            value={name}
            maxLength={40}
            placeholder="Building"
            onChange={(e) => setName(e.target.value)}
            autoFocus
          />
        </label>
        <fieldset className="choose-mods">
          <legend>Mods in this group ({chosen.size})</legend>
          <input
            type="search"
            aria-label="Search mods"
            placeholder="Search"
            value={text}
            onChange={(e) => setText(e.target.value)}
            onKeyDown={(e) => {
              // Searching isn't saving yet.
              if (e.key === "Enter") e.preventDefault();
            }}
          />
          <div>
            {mods
              .filter((file) => matches(file, text))
              .map((file) => {
                const other = otherGroup(file.path);
                return (
                  <label key={file.path}>
                    <input
                      type="checkbox"
                      checked={chosen.has(file.path)}
                      onChange={() => flip(file.path)}
                    />
                    <Icon url={file.icon_url} title={file.title} />
                    <span>
                      {file.title}
                      {other && <small> now in {other.name}</small>}
                    </span>
                  </label>
                );
              })}
          </div>
        </fieldset>
        {error && (
          <p className="error" role="alert">
            <Problem text={error} />
          </p>
        )}
        <div className="buttons" data-keep={ticked || undefined}>
          {group && (
            <button type="button" className="quiet" onClick={() => void save([])}>
              Ungroup
            </button>
          )}
          <button type="button" onClick={props.onClose}>
            Cancel
          </button>
          <button className="primary" disabled={!name.trim() || chosen.size === 0}>
            {group ? "Save" : "Make the group"}
          </button>
        </div>
      </form>
    </Dialog>
  );
}
