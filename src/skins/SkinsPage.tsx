import { useCallback, useEffect, useRef, useState } from "react";
import type { Notice } from "../App";
import { Landscape } from "../covers/Landscape";
import { looks } from "../covers/looks";
import { Glyph } from "../icons";
import { Confirm } from "../ui";
import * as api from "./api";
import { ArmChoice } from "./ArmChoice";
import { Editor } from "./Editor";
import { NewSkin } from "./NewSkin";
import { withArms } from "./pixels";
import { PlayerSkin } from "./PlayerSkin";
import { ReadyMade } from "./ReadyDialog";
import { decode, encode, importImage } from "./png";
import { forgetStills, SkinPicture, SkinView, usePixels } from "./SkinView";
import { Capes } from "./Capes";
import { UseSkin } from "./UseSkin";
import { addWorn } from "./keepWorn";
import { useWear, type Wear } from "./useWear";
import { useWorn } from "./useWorn";
import "./skins.css";

type Open = "new" | "ready" | "player" | "use" | "delete" | null;

const byName = (a: api.Skin, b: api.Skin) => a.name.localeCompare(b.name);

export default function SkinsPage(props: {
  onNotice: (notice: Notice) => void;
  onError: (error: unknown) => void;
}) {
  const { onNotice, onError } = props;
  const [skins, setSkins] = useState<api.Skin[] | null>(null);
  const [chosenId, setChosenId] = useState<string | null>(null);
  const [editing, setEditing] = useState(false);
  const [open, setOpen] = useState<Open>(null);
  const files = useRef<HTMLInputElement>(null);

  useEffect(() => {
    api.listSkins().then(
      (list) => {
        setSkins(list.skins);
        // A skin that is added by itself must not change which one is shown.
        setChosenId(list.skins[0]?.id ?? null);
        if (list.unreadable.length) {
          onError(
            `${list.unreadable.length} skin(s) couldn't be read and aren't shown. Their files are still on your PC.`,
          );
        }
      },
      (error) => {
        setSkins([]);
        onError(error);
      },
    );
  }, [onError]);
  useEffect(() => forgetStills, []);

  const put = useCallback((skin: api.Skin) => {
    setSkins((all) => [...(all ?? []).filter((s) => s.id !== skin.id), skin].sort(byName));
  }, []);

  const wear = useWear({ ...props, onKept: put });
  const { account } = wear;
  const worn = useWorn(account, skins);
  const ready = skins !== null;
  useEffect(() => {
    if (!account || !ready) return;
    // Without internet it is added another time.
    addWorn(account).then((skin) => skin && put(skin), () => {});
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [account?.id, ready, put]);

  const chosen = skins?.find((s) => s.id === chosenId) ?? skins?.[0];

  /** Saves a skin, shows it, and reports a problem instead of failing. */
  async function save(id: string | null, name: string, arms: api.Arms, png: string) {
    try {
      const skin = await api.saveSkin(id, name, arms, png);
      put(skin);
      setChosenId(skin.id);
      return true;
    } catch (error) {
      onError(error);
      return false;
    }
  }

  async function importFiles(list: File[]) {
    for (const file of list) {
      try {
        const { pixels, arms } = await importImage(file);
        await save(null, file.name.replace(/\.png$/i, ""), arms, encode(pixels));
      } catch (error) {
        onError(`${file.name}: ${error instanceof Error ? error.message : String(error)}`);
      }
    }
  }

  async function changeArms(skin: api.Skin, arms: api.Arms) {
    if (arms === skin.arms) return;
    try {
      await save(skin.id, skin.name, arms, encode(withArms(await decode(skin), arms)));
    } catch (error) {
      onError(error);
    }
  }

  async function remove(skin: api.Skin) {
    setOpen(null);
    try {
      await api.deleteSkin(skin.id);
      setSkins((all) => all?.filter((s) => s.id !== skin.id) ?? null);
      onNotice({ text: `${skin.name} was moved to the Recycle Bin` });
    } catch (error) {
      onError(error);
    }
  }

  async function saveFile(skin: api.Skin) {
    try {
      const name = await api.exportSkin(skin.id);
      if (name) onNotice({ text: `Saved as ${name}` });
    } catch (error) {
      onError(error);
    }
  }

  if (!skins) return null;
  if (editing && chosen) {
    return (
      <Editor
        key={chosen.id}
        skin={chosen}
        wear={wear}
        onSaved={put}
        onBack={() => setEditing(false)}
        onError={onError}
      />
    );
  }

  const buttons = (
    <div className="buttons">
      <button onClick={() => files.current?.click()}>
        <Glyph name="import" />
        Import a skin
      </button>
      <button onClick={() => setOpen("ready")}>
        <Glyph name="player" />
        Ready-made
      </button>
      <button onClick={() => setOpen("player")}>
        <Glyph name="player" />
        Copy a player
      </button>
      <button className="primary" onClick={() => setOpen("new")}>
        <Glyph name="plus" />
        New skin
      </button>
    </div>
  );

  const capes = wear.account && (
    <Capes key={wear.account.id} account={wear.account} onError={onError} />
  );

  return (
    <>
      <div className="heading">
        <h1>Your skins</h1>
        {skins.length > 0 && buttons}
      </div>
      <input
        ref={files}
        type="file"
        accept="image/png"
        multiple
        hidden
        onChange={(e) => {
          void importFiles([...(e.target.files ?? [])]);
          e.target.value = ""; // so that the same file can be chosen again
        }}
      />
      {chosen ? (
        <div className="skins">
          <div>
            {capes}
            <div className="skin-grid">
              {skins.map((skin) => (
                <button
                  key={skin.id}
                  className="card"
                  aria-pressed={skin === chosen}
                  onClick={() => setChosenId(skin.id)}
                >
                  <SkinPicture skin={skin} onError={onError} />
                  <strong>{skin.name}</strong>
                  {worn.includes(skin.id) && (
                    <span className="wearing">
                      <Glyph name="check" />
                      Wearing
                    </span>
                  )}
                </button>
              ))}
            </div>
          </div>
          <Details
            key={chosen.id}
            skin={chosen}
            wear={wear}
            worn={worn.includes(chosen.id)}
            onError={onError}
            onSaveFile={() => void saveFile(chosen)}
            onRename={(name) => save(chosen.id, name, chosen.arms, chosen.png)}
            onArms={(arms) => void changeArms(chosen, arms)}
            onEdit={() => {
              setChosenId(chosen.id);
              setEditing(true);
            }}
            onUse={() => setOpen("use")}
            onDuplicate={() => void save(null, `${chosen.name} copy`, chosen.arms, chosen.png)}
            onDelete={() => setOpen("delete")}
          />
        </div>
      ) : (
        <>
          {capes}
          <div className="empty">
            <h2>No skins yet</h2>
            <p>Make your own, pick a ready-made one, copy a player's, or import a file (.png).</p>
            {buttons}
          </div>
        </>
      )}
      {open === "new" && (
        <NewSkin
          onClose={() => setOpen(null)}
          onCreate={async (name, arms, pixels) => {
            if (await save(null, name, arms, encode(pixels))) setEditing(true);
            setOpen(null);
          }}
        />
      )}
      {open === "ready" && (
        <ReadyMade
          onClose={() => setOpen(null)}
          onError={onError}
          onAdd={async (skin) => {
            if (await save(null, skin.name, skin.arms, skin.png)) setOpen(null);
          }}
        />
      )}
      {open === "player" && (
        <PlayerSkin
          onClose={() => setOpen(null)}
          onFound={async (worn) => {
            const pixels = await decode(worn);
            if (await save(null, worn.name, worn.arms, encode(pixels))) setOpen(null);
            else throw new Error("The skin couldn't be saved");
          }}
        />
      )}
      {open === "use" && chosen && <UseSkin skin={chosen} onClose={() => setOpen(null)} />}
      {open === "delete" && chosen && (
        <Confirm
          title={`Delete ${chosen.name}?`}
          text="The skin goes to the Recycle Bin. If you are wearing it in Minecraft, that doesn't change."
          action="Delete"
          onConfirm={() => void remove(chosen)}
          onClose={() => setOpen(null)}
        />
      )}
    </>
  );
}

function Details(props: {
  skin: api.Skin;
  wear: Wear;
  worn: boolean;
  onError: (error: unknown) => void;
  onSaveFile: () => void;
  onRename: (name: string) => Promise<boolean>;
  onArms: (arms: api.Arms) => void;
  onEdit: () => void;
  onUse: () => void;
  onDuplicate: () => void;
  onDelete: () => void;
}) {
  const { skin, wear } = props;
  const [name, setName] = useState(skin.name);
  const read = usePixels(skin, props.onError);

  async function rename() {
    if (name.trim() === skin.name) return setName(skin.name);
    if (!name.trim() || !(await props.onRename(name))) setName(skin.name);
  }

  return (
    <section className="skin-details" aria-label={skin.name}>
      <div className="skin-scene">
        <Landscape look={looks[0]} seed="skins" />
        {read && <SkinView pixels={read.pixels} arms={read.arms} />}
      </div>
      <input
        className="skin-name"
        aria-label="Name"
        value={name}
        maxLength={80}
        onChange={(e) => setName(e.target.value)}
        onBlur={() => void rename()}
        onKeyDown={(e) => {
          if (e.key === "Enter") e.currentTarget.blur();
        }}
      />
      <div className="skin-row">
        <span>Arms</span>
        <ArmChoice arms={skin.arms} onChange={props.onArms} />
      </div>
      <div className="buttons">
        {wear.account ? (
          <button
            className="primary"
            disabled={wear.busy || props.worn}
            onClick={() => void wear.put(skin.name, skin.png, skin.arms)}
          >
            {wear.busy ? "Putting it on…" : props.worn ? "Wearing it" : "Wear it"}
          </button>
        ) : (
          <button className="primary" onClick={props.onUse}>
            Use in Minecraft
          </button>
        )}
        <button onClick={props.onEdit}>
          <Glyph name="draw" />
          Paint
        </button>
      </div>
      <div className="buttons">
        {wear.account && (
          <button className="quiet" onClick={props.onSaveFile}>
            Save file
          </button>
        )}
        <button className="quiet" onClick={props.onDuplicate}>
          Duplicate
        </button>
        <button className="quiet" onClick={props.onDelete}>
          Delete
        </button>
      </div>
    </section>
  );
}
