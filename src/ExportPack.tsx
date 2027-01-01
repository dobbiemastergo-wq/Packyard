import { useEffect, useState } from "react";
import { createPortal } from "react-dom";
import type { Notice } from "./App";
import type { Pack } from "./api";
import { Glyph } from "./icons";
import { ServerReady } from "./ServerReady";
import { makeServer, type ServerPack } from "./serverPackApi";
import { exportExtras, exportPack, type Extra, type Format } from "./packFilesApi";
import { Dialog } from "./ui";
import "./packFiles.css";

const choices: { format: Format; name: string; hint: string }[] = [
  { format: "modrinth", name: "Modrinth pack", hint: "Best for sharing. It keeps all mods." },
  {
    format: "curseforge",
    name: "CurseForge pack",
    hint: "Leaves out mods whose licence doesn't let others share them.",
  },
  { format: "zip", name: "Zip file", hint: "All files, also for use without Packyard." },
];

const known: Record<string, string> = {
  "options.txt": "Game settings and keys",
  "optionsof.txt": "OptiFine settings",
  "optionsshaders.txt": "OptiFine shader settings",
  saves: "Your worlds",
  screenshots: "Your screenshots",
  "servers.dat": "Your server list",
};

const shorten = (names: string[]) =>
  names.length > 6
    ? `${names.slice(0, 5).join(", ")} and ${names.length - 5} more`
    : names.join(", ");

export function ExportPack(props: {
  pack: Pack;
  /** The menu that has the button. */
  menu: string;
  onNotice: (notice: Notice) => void;
  onError: (error: unknown) => void;
}) {
  const { pack } = props;
  const [choosing, setChoosing] = useState(false);
  const [busy, setBusy] = useState(false);
  const [host, setHost] = useState(false);
  const [server, setServer] = useState<{ made: ServerPack; host: boolean } | null>(null);
  const [extras, setExtras] = useState<Extra[] | null>(null);
  /** Ticks that were changed, which closing would forget. */
  const [ticks, setTicks] = useState(false);
  const { onError } = props;

  useEffect(() => {
    if (!choosing) return;
    let current = true;
    setExtras(null);
    setHost(false);
    setTicks(false);
    exportExtras(pack.id).then(
      (found) => current && setExtras(found),
      (error) => current && onError(error),
    );
    return () => {
      current = false;
    };
  }, [choosing, pack.id, onError]);

  function flip(name: string) {
    setTicks(true);
    setExtras(
      (all) =>
        all && all.map((e) => (e.name === name ? { ...e, included: !e.included } : e)),
    );
  }

  const ticked = () => extras && extras.filter((e) => e.included).map((e) => e.name);

  async function save(format: Format) {
    setChoosing(false);
    setBusy(true);
    // The menu with the button is closed by now.
    props.onNotice({ text: `Exporting ${pack.name}…` });
    try {
      const leftOut = await exportPack(pack.id, format, ticked());
      if (leftOut?.length) {
        props.onNotice({
          text:
            `${pack.name} was exported without ${shorten(leftOut)}.` +
            (format === "zip"
              ? " The pack doesn't have those files itself."
              : " Friends who use Packyard still get the ones that are on Modrinth."),
          stay: true,
        });
      } else if (leftOut) {
        props.onNotice({ text: `${pack.name} was exported` });
      }
    } catch (error) {
      props.onError(error);
    } finally {
      setBusy(false);
    }
  }

  async function saveServer() {
    setChoosing(false);
    setBusy(true);
    props.onNotice({ text: `Making a server pack of ${pack.name}…` });
    try {
      const made = await makeServer(pack.id, ticked(), host);
      if (made) setServer({ made, host });
    } catch (error) {
      props.onError(error);
    } finally {
      setBusy(false);
    }
  }

  return (
    <>
      <button popoverTarget={props.menu} popoverTargetAction="hide" onClick={() => setChoosing(true)} disabled={busy}>
        <Glyph name="export" />
        {busy ? "Exporting…" : "Export"}
      </button>
      {/* Not inside the menu, which hides what is in it when it closes. */}
      {createPortal(
        <>
          {choosing && (
            <Dialog title={`Export ${pack.name}`} onClose={() => setChoosing(false)}>
              {extras && extras.length > 0 && (
                <fieldset className="extras">
                  <legend>What else goes in, besides mods and their settings</legend>
                  <div>
                    {extras.map((e) => (
                      <label key={e.name}>
                        <input type="checkbox" checked={e.included} onChange={() => flip(e.name)} />
                        {known[e.name.toLowerCase()] ?? e.name}
                      </label>
                    ))}
                  </div>
                  <p>Anything you leave unticked stays out. So do logs and temporary files.</p>
                </fieldset>
              )}
              <div className="formats">
                {choices.map((c) => (
                  <button key={c.format} aria-label={c.name} onClick={() => void save(c.format)}>
                    <strong>{c.name}</strong>
                    <span>{c.hint}</span>
                  </button>
                ))}
                <button aria-label="Server pack" onClick={() => void saveServer()}>
                  <strong>Server pack</strong>
                  <span>Only what a server needs, for any host or server software.</span>
                </button>
              </div>
              <label className="host">
                <input
                  type="checkbox"
                  checked={host}
                  onChange={() => {
                    setHost(!host);
                    setTicks(true);
                  }}
                />
                Make the server pack ready to host on this PC
              </label>
              <div className="buttons" data-keep={ticks || undefined}>
                <button onClick={() => setChoosing(false)}>Cancel</button>
              </div>
            </Dialog>
          )}
          {server && (
            <ServerReady
              pack={pack}
              host={server.host}
              server={server.made}
              onClose={() => setServer(null)}
              onError={props.onError}
            />
          )}
        </>,
        document.body,
      )}
    </>
  );
}
