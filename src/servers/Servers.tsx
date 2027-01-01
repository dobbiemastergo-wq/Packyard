import { useCallback, useEffect, useState } from "react";
import type { Notice } from "../App";
import type { Pack } from "../api";
import { useFresh } from "../history/HistoryPage";
import { Glyph } from "../icons";
import { useStraightTo } from "../PlayButton";
import { Dialog, Icon, Problem } from "../ui";
import { ago } from "./ago";
import * as api from "./api";
import { type GameFont, useGameFont } from "./gameFont";
import { GameText, widthOf } from "./GameText";
import { lines, runs } from "./motd";
import "./servers.css";
import { whoIsOn } from "./words";

export interface Messages {
  onNotice: (notice: Notice) => void;
  onError: (error: unknown) => void;
}

/** What each server said last, so that going back to a page doesn't start empty. */
const heard = new Map<string, api.ServerStatus | null>();
const AGAIN = 30_000;

/** Undefined while the server hasn't answered yet, and null if it doesn't. */
function useStatus(address: string) {
  const [status, setStatus] = useState(() => heard.get(address));
  useEffect(() => {
    let current = true;
    const answered = (answer: api.ServerStatus | null) => {
      heard.set(address, answer);
      if (current) setStatus(answer);
    };
    const ask = () => api.serverStatus(address).then(answered, () => answered(null));
    setStatus(heard.get(address));
    void ask();
    window.addEventListener("focus", ask);
    const timer = window.setInterval(() => document.hidden || void ask(), AGAIN);
    return () => {
      current = false;
      window.removeEventListener("focus", ask);
      window.clearInterval(timer);
    };
  }, [address]);
  return status;
}

const amount = new Intl.NumberFormat("en");

/** As many bars as the game shows for this many milliseconds. */
const bars = (ping: number) =>
  ping < 150 ? 5 : ping < 300 ? 4 : ping < 600 ? 3 : ping < 1000 ? 2 : 1;

function Signal(props: { font: GameFont | null; status: api.ServerStatus | null | undefined }) {
  const { font, status } = props;
  const strength = status ? bars(status.ping) : 0;
  const name = status === null ? "unreachable" : `ping_${strength}`;
  const label =
    status === undefined ? "Asking…" : status === null ? "No connection" : `${amount.format(status.ping)} ms`;
  const picture = status === undefined ? undefined : font?.bars[name];
  return (
    <span className="signal" role="img" aria-label={label} title={label}>
      {picture ? (
        <img src={picture} alt="" />
      ) : (
        [1, 2, 3, 4, 5].map((bar) => <i key={bar} className={bar <= strength ? "lit" : undefined} />)
      )}
    </span>
  );
}

export function ServerRow(
  props: {
    pack: Pack;
    server: api.Server;
    about: string;
    onEdit?: () => void;
  } & Messages,
) {
  const { pack, server } = props;
  const status = useStatus(server.address);
  const font = useGameFont();
  const icon = status?.icon ?? server.icon;
  const { busy, change, start, question } = useStraightTo(pack, props);
  const width = font ? widthOf(font) : () => 6;
  const motd =
    status === undefined
      ? [[{ text: "Pinging…", color: "#808080" }]]
      : status === null
        ? [[{ text: "Can't connect to server", color: "#aa0000" }]]
        : lines(runs(status.description), width);
  const online = status && status.players !== null ? status.players : null;
  const max = status?.max_players ?? null;
  const count =
    online === null ? null : max === null ? amount.format(online) : `${amount.format(online)}/${amount.format(max)}`;
  const who = status ? whoIsOn(status) : "";

  return (
    <li className="server-entry">
      <Icon url={icon && `data:image/png;base64,${icon}`} title={server.name} />
      <div className="what">
        <div className="top">
          <strong title={server.address}>
            <GameText font={font} rows={[[{ text: server.name }]]} color="#ffffff" />
          </strong>
          {count && (
            <span className="players" title={who || undefined}>
              <GameText
                font={font}
                rows={[[{ text: count }]]}
                color="#aaaaaa"
                label={`${amount.format(online!)}${max === null ? "" : ` of ${amount.format(max)}`} online`}
              />
            </span>
          )}
          <Signal font={font} status={status} />
        </div>
        <div className="motd" key={status === undefined ? "asking" : status ? "on" : "off"}>
          <GameText font={font} rows={motd} color="#808080" />
        </div>
        <span className="about">
          {[props.about, status?.version].filter(Boolean).join(" · ")}
        </span>
      </div>
      {props.onEdit && (
        <button aria-label={`Edit ${server.name}`} onClick={props.onEdit}>
          Edit
        </button>
      )}
      <button
        className="go"
        aria-label={`Play on ${server.name}`}
        disabled={busy || change !== undefined}
        title={change?.task.label ?? (busy ? "Getting ready…" : "Play")}
        onClick={() => start((onStep) => api.joinServer(pack.id, server, onStep))}
      >
        <Glyph name="play" />
        {busy ? "Getting ready…" : "Play"}
      </button>
      {question}
    </li>
  );
}

function PackServer(props: { pack: Pack; server: api.Server; onEdit: () => void } & Messages) {
  const { server } = props;
  const played = server.last_played === null ? "not played recently" : ago(server.last_played);
  const address = server.name === server.address ? "" : `${server.address} · `;
  return <ServerRow {...props} about={`${address}${played}`} />;
}

/** Every server in one pack. */
export function PackServers({ pack, ...messages }: { pack: Pack } & Messages) {
  const load = useCallback(() => api.listServers(pack.id), [pack.id]);
  const [servers, refresh] = useFresh(load, messages.onError, `servers ${pack.id}`);
  const [editing, setEditing] = useState<api.Server | "new" | null>(null);
  if (!servers) return null;
  const add = (
    <button onClick={() => setEditing("new")}>
      <Glyph name="plus" />
      Add a server
    </button>
  );
  return (
    <>
      {servers.length ? (
        <div className="servers">
          <div className="server-tools">{add}</div>
          <ul className="list">
            {servers.map((server) => (
              <PackServer
                key={server.address}
                pack={pack}
                server={server}
                onEdit={() => setEditing(server)}
                {...messages}
              />
            ))}
          </ul>
        </div>
      ) : (
        <div className="empty">
          <h2>No servers yet</h2>
          <p>Add one here, or join it in Minecraft. Then you can go straight to it.</p>
          {add}
        </div>
      )}
      {editing && (
        <EditServer
          pack={pack}
          server={editing === "new" ? null : editing}
          onSaved={(text) => {
            setEditing(null);
            messages.onNotice({ text });
            void refresh();
          }}
          onClose={() => setEditing(null)}
        />
      )}
    </>
  );
}

function EditServer(props: {
  pack: Pack;
  /** Null for a new one. */
  server: api.Server | null;
  onSaved: (text: string) => void;
  onClose: () => void;
}) {
  const { pack, server } = props;
  const [name, setName] = useState(server?.name ?? "");
  const [address, setAddress] = useState(server?.address ?? "");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const called = name.trim() || address.trim();

  async function work(job: () => Promise<void>, text: string) {
    setBusy(true);
    setError("");
    try {
      await job();
      props.onSaved(text);
    } catch (e) {
      setError(String(e));
      setBusy(false);
    }
  }
  const save = () =>
    work(
      () => api.saveServer(pack.id, server?.address ?? null, name, address),
      server ? `${called} was saved` : `${called} was added`,
    );

  return (
    <Dialog title={server ? `Edit ${server.name}` : "Add a server"} onClose={props.onClose}>
      <form
        id="server"
        onSubmit={(e) => {
          e.preventDefault();
          void save();
        }}
      >
        <label>
          Address
          <input
            value={address}
            placeholder="play.example.com"
            spellCheck={false}
            required
            autoFocus={!server}
            onChange={(e) => setAddress(e.target.value)}
          />
        </label>
        <label>
          Name
          <input
            value={name}
            maxLength={100}
            autoFocus={server !== null}
            onChange={(e) => setName(e.target.value)}
          />
        </label>
      </form>
      {error && (
        <p className="error" role="alert">
          <Problem text={error} />
        </p>
      )}
      <div className="buttons" data-keep={busy || undefined}>
        {server && (
          <button
            className="quiet"
            disabled={busy}
            onClick={() =>
              void work(
                () => api.removeServer(pack.id, server.address),
                `${server.name} was removed`,
              )
            }
          >
            Remove server
          </button>
        )}
        <button disabled={busy} onClick={props.onClose}>
          Cancel
        </button>
        <button className="primary" form="server" disabled={busy || !address.trim()}>
          {server ? "Save" : "Add"}
        </button>
      </div>
    </Dialog>
  );
}
