import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import type { Pack } from "../api";
import { useFresh } from "../history/HistoryPage";
import { Glyph } from "../icons";
import { TextSetting } from "../settings/controls";
import { Dialog, Icon, Problem } from "../ui";
import { useQueue } from "../useQueue";
import * as api from "./api";
import { type Found, readable, search, sections, titleOf } from "./find";
import "./modSettings.css";

/** More than this at once makes the window slow. */
const SHOWN = 100;

type Page = Awaited<ReturnType<typeof api.modSettings>>;

const nameOf = (file: api.SettingsFile, setting: api.ModSetting) =>
  [file.path, ...setting.name].join("\n");

/** The settings with what the player just chose, which is still being saved. */
function withChosen(page: Page | null, chosen: ReadonlyMap<string, api.Value>) {
  if (!page || chosen.size === 0) return page;
  const files = page.files.map((file) => ({
    ...file,
    settings: file.settings.map((setting) => {
      const to = chosen.get(nameOf(file, setting));
      return to ? ({ ...setting, value: to.value } as api.ModSetting) : setting;
    }),
  }));
  return { ...page, files };
}

/** Finds and changes what is in the config folder of a pack. */
export function ModSettings(props: { pack: Pack; onError: (error: unknown) => void }) {
  const { pack, onError } = props;
  const load = useCallback(() => api.modSettings(pack.id), [pack.id]);
  const [read, refresh] = useFresh(load, onError);
  const [saved, setPage] = useState(read);
  useEffect(() => setPage(read), [read]);
  const [text, setText] = useState("");
  const [open, setOpen] = useState<string | null>(null);
  const [writing, setWriting] = useState<string | null>(null);
  const failed = useRef(false);
  const settle = async () => {
    // Shows what is really saved after a problem.
    if (failed.current) await refresh();
    failed.current = false;
  };
  const [chosen, choose] = useQueue<api.Value>(settle, (error) => {
    failed.current = true;
    onError(error);
  });
  const page = useMemo(() => withChosen(saved, chosen), [saved, chosen]);
  const found = useMemo(() => search(page?.files ?? [], text), [page, text]);

  function take({ undo, path, ...now }: api.Changed) {
    const old = newest.current;
    if (!old) return;
    const files = old.files.map((f) => (f.path === path ? { ...f, ...now } : f));
    newest.current = { undo, files };
    setPage(newest.current);
  }

  // The next change can start before the page shows what the last one did.
  const newest = useRef(saved);
  useLayoutEffect(() => {
    newest.current = saved;
  }, [saved]);

  if (!page) return <p className="none">Looking for settings…</p>;
  if (!page.files.length) {
    return (
      <div className="empty">
        <h2>No mod settings yet</h2>
        <p>Most mods make their settings when the game starts. Play this pack once, then look here.</p>
      </div>
    );
  }

  const change = (file: api.SettingsFile, setting: api.ModSetting, to: api.Value) =>
    choose([[nameOf(file, setting), to]], async () => {
      const now = newest.current?.files.find((f) => f.path === file.path);
      const before = now?.settings.find((s) => nameOf(file, s) === nameOf(file, setting));
      take(await api.changeSetting(pack.id, file.path, before ?? setting, to));
    });
  const undo = () =>
    choose([], async () => {
      // Pressed once more than there are changes.
      if (newest.current?.undo) take(await api.undoSettings(pack.id));
    });
  const undone = page.undo && page.files.find((f) => f.path === page.undo?.path);
  const undoText =
    page.undo &&
    `Undo the change to ${page.undo.name ? readable(page.undo.name.at(-1)!) : "the text"} in ${
      undone ? titleOf(undone) : page.undo.path
    }`;
  let room = SHOWN;

  return (
    <div className="mod-settings">
      <div className="search-row">
        <div className="search">
          <Glyph name="search" />
          <input
            type="search"
            aria-label="Search in mod settings"
            placeholder="Search for a mod or a setting"
            value={text}
            onChange={(e) => setText(e.target.value)}
          />
        </div>
        <button
          disabled={!page.undo}
          title={undoText ?? undefined}
          onClick={undo}
        >
          <Glyph name="undo" />
          Undo
        </button>
      </div>
      <p className="mod-settings-help">
        Changes count from the next time you start the game.
      </p>
      {!found.length && <p className="none">No mod setting matches “{text.trim()}”.</p>}
      <ul className="settings-files">
        {found.map(({ file, settings }: Found) => {
          const isOpen = open === file.path;
          const all = isOpen ? file.settings : settings.slice(0, Math.max(room, 0));
          if (!isOpen) room -= all.length;
          return (
            <li key={file.path}>
              <div className="settings-file">
                <Icon url={file.icon_url} title={titleOf(file)} />
                <div className="what">
                  <strong>{titleOf(file)}</strong>
                  <span>{file.path}</span>
                </div>
                <button
                  className="quiet"
                  aria-label={`Edit ${file.path} as text`}
                  onClick={() => setWriting(file.path)}
                >
                  Edit as text
                </button>
                {file.settings.length > 0 && (
                  <button
                    aria-expanded={isOpen}
                    aria-label={`${isOpen ? "Hide" : "Show"} the settings in ${file.path}`}
                    onClick={() => setOpen(isOpen ? null : file.path)}
                  >
                    {isOpen
                      ? "Hide"
                      : file.settings.length === 1
                        ? "1 setting"
                        : `${file.settings.length} settings`}
                  </button>
                )}
              </div>
              {sections(all).map(([title, list]) => (
                <section key={title} aria-label={title || titleOf(file)}>
                  {title && <h3>{title}</h3>}
                  {list.map((setting) => (
                    <Row
                      key={setting.name.join("\n")}
                      setting={setting}
                      onChange={(to) => change(file, setting, to)}
                    />
                  ))}
                </section>
              ))}
              {isOpen && file.more && (
                <p className="settings-more">
                  There is more in this file, such as lists. Use Edit as text for that.
                </p>
              )}
            </li>
          );
        })}
      </ul>
      {room <= 0 && <p className="none">There are more. Add a word to find the right one.</p>}
      {writing && (
        <EditText
          pack={pack}
          path={writing}
          onSaved={take}
          onClose={() => setWriting(null)}
        />
      )}
    </div>
  );
}

function Row(props: {
  setting: api.ModSetting;
  onChange: (to: api.Value) => void;
}) {
  const { setting, onChange } = props;
  const label = readable(setting.name.at(-1)!);
  const { min, max } = setting;
  const range =
    min !== null && max !== null
      ? `${min} to ${max}`
      : min !== null
        ? `${min} or more`
        : max !== null
          ? `${max} or less`
          : "";
  const hints = [range, setting.default !== null && `Normally ${setting.default}`];
  return (
    <div className="mod-setting">
      <div className="mod-setting-text">
        <strong title={setting.name.join(" › ")}>{label}</strong>
        {setting.about && <p>{setting.about}</p>}
        {hints.some(Boolean) && <p>{hints.filter(Boolean).join(" · ")}</p>}
      </div>
      {setting.kind === "switch" ? (
        <input
          type="checkbox"
          role="switch"
          aria-label={label}
          checked={setting.value}
          onChange={(e) => onChange({ kind: "switch", value: e.target.checked })}
        />
      ) : setting.options.length ? (
        <select
          aria-label={label}
          value={setting.options.find((o) => o.toLowerCase() === setting.value.toLowerCase())}
          onChange={(e) => onChange({ kind: "text", value: e.target.value })}
        >
          {setting.options.map((option) => (
            <option key={option}>{option}</option>
          ))}
        </select>
      ) : (
        <TextSetting
          label={label}
          value={setting.value}
          placeholder="Empty"
          number={setting.kind === "number"}
          onChange={(value) => onChange({ kind: setting.kind, value } as api.Value)}
        />
      )}
    </div>
  );
}

function EditText(props: {
  pack: Pack;
  path: string;
  onSaved: (changed: api.Changed) => void;
  onClose: () => void;
}) {
  const { pack, path } = props;
  const [before, setBefore] = useState<string | null>(null);
  const [text, setText] = useState("");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    api.settingsText(pack.id, path).then(
      (found) => {
        // What a text box makes of it.
        const now = found.replaceAll("\r\n", "\n");
        setBefore(now);
        setText(now);
      },
      (e) => setError(String(e)),
    );
  }, [pack.id, path]);

  async function save() {
    if (before === null) return;
    setBusy(true);
    setError("");
    try {
      props.onSaved(await api.saveText(pack.id, path, before, text));
      props.onClose();
    } catch (e) {
      setError(String(e));
      setBusy(false);
    }
  }

  return (
    <div className="wide-dialog">
      {/* Escape doesn't throw away what was typed. */}
      <Dialog title={path} onClose={() => (text === (before ?? "") ? props.onClose() : undefined)}>
        <textarea
          className="settings-text"
          aria-label="Text of the file"
          spellCheck={false}
          disabled={before === null}
          value={text}
          onChange={(e) => setText(e.target.value)}
        />
        {error && (
          <p className="error" role="alert">
            <Problem text={error} />
          </p>
        )}
        <div className="buttons">
          <button onClick={props.onClose}>Cancel</button>
          <button
            className="primary"
            disabled={busy || before === null || text === before}
            onClick={() => void save()}
          >
            Save
          </button>
        </div>
      </Dialog>
    </div>
  );
}
