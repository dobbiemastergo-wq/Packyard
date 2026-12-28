import { useEffect, useRef, useState } from "react";
import * as packs from "../api";
import { ChooseLandscape } from "../covers/ChooseLandscape";
import { chosenLook } from "../Cover";
import { RepairSetting, type useRepair } from "../repair/Repair";
import { Chosen, Status } from "../ui";
import * as api from "./api";
import { Memory, Setting, TextSetting, WindowSize } from "./controls";
import { ShareOptions } from "./GameSettings";
import { PackShared } from "./SharedSettings";
import { ShortcutSetting } from "./desktop";
import { changeCover, changePicture, removePicture, useArt } from "./pictures";
import "./settings.css";
import { type PackGroup, packGroups } from "./settingsList";
import { useSaved } from "./useSaved";

function NameAndPicture(props: {
  pack: packs.Pack;
  onChange: (pack: packs.Pack) => void;
  onError: (error: unknown) => void;
}) {
  const { pack } = props;
  const art = useArt(pack.id);
  const { look, seed } = chosenLook(pack.id, art);
  const [choosing, setChoosing] = useState(false);
  const file = useRef<HTMLInputElement>(null);
  const [tries, setTries] = useState(0);

  async function rename(name: string) {
    try {
      props.onChange(await api.renamePack(pack.id, name));
    } catch (error) {
      props.onError(error);
      setTries(tries + 1); // Shows the old name again.
    }
  }

  return (
    <>
      <Setting title="Name">
        <TextSetting
          key={tries}
          label="Pack name"
          value={pack.name}
          maxLength={80}
          onChange={(name) => void rename(name)}
        />
      </Setting>
      <Setting title="Picture">
        <div className="buttons">
          <button onClick={() => setChoosing(true)}>Choose a landscape</button>
          <button onClick={() => file.current?.click()}>
            {art?.picture ? "Change picture" : "Choose a picture"}
          </button>
          {art && !art.picture && (
            <button onClick={() => void changeCover(pack.id, look, seed + 1).catch(props.onError)}>
              Shuffle the hills
            </button>
          )}
          {(art?.picture || art?.cover) && (
            <button
              className="quiet"
              onClick={() => void removePicture(pack.id).catch(props.onError)}
            >
              {art.picture ? "Remove picture" : "Back to automatic"}
            </button>
          )}
        </div>
        {choosing && (
          <ChooseLandscape
            id={pack.id}
            chosen={art?.picture ? null : look}
            onChoose={(next) => {
              setChoosing(false);
              void changeCover(pack.id, next, 0).catch(props.onError);
            }}
            onClose={() => setChoosing(false)}
          />
        )}
        <input
          ref={file}
          type="file"
          accept="image/*"
          hidden
          aria-label="Picture file"
          onChange={(e) => {
            const chosen = e.target.files?.[0];
            e.target.value = ""; // So that the same file can be chosen again.
            if (chosen) void changePicture(pack.id, chosen).catch(props.onError);
          }}
        />
      </Setting>
    </>
  );
}

function JavaChoice(props: {
  value: string | undefined;
  needed: number;
  minecraft: string;
  onChange: (java: string | undefined) => void;
  onError: (error: unknown) => void;
}) {
  const { value, needed, onError } = props;
  const [javas, setJavas] = useState<api.Java[] | null>(null);
  useEffect(() => {
    api.listJavas().then(setJavas, onError);
  }, [onError]);
  const chosen = javas?.find((java) => java.path === value);

  async function choose() {
    try {
      const java = await api.chooseJava();
      if (!java) return;
      setJavas((all) => [...(all ?? []).filter((j) => j.path !== java.path), java]);
      props.onChange(java.path);
    } catch (error) {
      onError(error);
    }
  }

  return (
    <>
      <div className="java">
        <select
          aria-label="Java"
          value={value ?? ""}
          onChange={(e) => props.onChange(e.target.value || undefined)}
        >
          <Chosen />
          <option value="">Automatic</option>
          {value && !chosen && <option value={value}>{value}</option>}
          {javas?.map((java) => (
            <option key={java.path} value={java.path}>
              Java {java.version || "(unknown version)"}: {java.path}
            </option>
          ))}
        </select>
        <button onClick={() => void choose()}>Browse</button>
      </div>
      {chosen && chosen.major > 0 && chosen.major < needed && (
        <Status
          kind="bad"
          text={`Too old. Minecraft ${props.minecraft} needs Java ${needed} or newer.`}
        />
      )}
    </>
  );
}

export function PackSettings(props: {
  pack: packs.Pack;
  group: PackGroup;
  onGroup: (group: PackGroup) => void;
  repair: ReturnType<typeof useRepair>;
  /** Asks before it removes the file. */
  onRemove: (file: packs.PackFile) => void;
  /** Asks before it deletes the pack. */
  onDelete: () => void;
  onChange: (pack: packs.Pack) => void;
  onError: (error: unknown) => void;
}) {
  const { pack, group, onError } = props;
  const [page, setPage] = useSaved(
    () => api.packSettings(pack.id),
    (next) => api.savePackSettings(pack.id, next.own),
    onError,
  );
  if (!page) return null;

  const { own } = page;
  const all = { ...page.defaults, ...own };
  const set = (change: api.PackSettings) => setPage({ ...page, own: { ...own, ...change } });
  /** Only offered for settings that this pack has itself. */
  const reset = (name: keyof api.Defaults) => {
    if (!(name in own)) return;
    return () => {
      const { [name]: _, ...others } = own;
      setPage({ ...page, own: others });
    };
  };
  const mods = page.mods === 1 ? "1 mod" : `${page.mods} mods`;

  return (
    <div className="settings-page">
      <nav className="tabs" aria-label="Pack settings">
        {(Object.keys(packGroups) as PackGroup[]).map((id) => (
          <button key={id} aria-pressed={group === id} onClick={() => props.onGroup(id)}>
            {packGroups[id]}
          </button>
        ))}
      </nav>
      <div className="settings" key={group}>
        {group === "general" && (
          <>
              <NameAndPicture pack={pack} onChange={props.onChange} onError={onError} />
              <ShortcutSetting id={pack.id} onError={onError} />
              <Setting title="Delete pack" text="Moves it to the Recycle Bin, worlds too.">
                <div className="buttons">
                  <button className="danger" onClick={props.onDelete}>
                    Delete this pack
                  </button>
                </div>
              </Setting>
          </>
        )}
        {group === "minecraft" && (
          <>
              <Setting
                title="RAM"
                text="More than a pack needs doesn't make it faster."
                onReset={reset("memory")}
              >
                <Memory
                  value={all.memory}
                  advice={page.memory}
                  suggested={page.suggested}
                  needed={page.needed}
                  automaticText={`${page.suggested} GB, which suits ${mods} on this PC.`}
                  onChange={(memory) => set({ memory })}
                />
              </Setting>
              <Setting
                title="Window size"
                onReset={reset("window")}
              >
                <WindowSize value={all.window} onChange={(window) => set({ window })} />
              </Setting>
              <Setting title="Java" text="Automatic is right for nearly every pack.">
                <JavaChoice
                  value={own.java}
                  needed={page.java_needed}
                  minecraft={pack.minecraft}
                  onChange={(java) => set({ java })}
                  onError={onError}
                />
              </Setting>
              <Setting
                title="Extra Java options"
                text="Only if a mod or a guide asks for them."
                onReset={reset("java_args")}
              >
                <TextSetting
                  label="Extra Java options"
                  value={all.java_args}
                  placeholder="None"
                  onChange={(java_args) => set({ java_args })}
                />
              </Setting>
          </>
        )}
        {group === "files" && (
          <>
              <PackShared pack={pack} onError={onError} />
              <ShareOptions pack={pack} onError={onError} />
              <RepairSetting pack={pack} repair={props.repair} onRemove={props.onRemove} />
          </>
        )}
      </div>
    </div>
  );
}
