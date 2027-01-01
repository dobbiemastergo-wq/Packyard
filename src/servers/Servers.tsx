import { type ReactNode, useCallback, useEffect, useState } from "react";
import type { Notice } from "../App";
import type { Pack } from "../api";
import { useFresh } from "../history/HistoryPage";
import { Glyph } from "../icons";
import { useStraightTo } from "../PlayButton";
import { Dialog, Icon, Problem } from "../ui";
import { ago } from "./ago";
import * as api from "./api";
import "./servers.css";
import { describeStatus, whoIsOn } from "./words";

export interface Messages {
  onNotice: (notice: Notice) => void;
  onError: (error: unknown) => void;
}

export function ServerRow(
  props: {
    pack: Pack;
    server: api.Server;
    about: string;
    icon?: string | null;
    /** More about the server, below the rest. */
    children?: ReactNode;
    onEdit?: () => void;
  } & Messages,
) {
  const { pack, server } = props;
  const icon = props.icon ?? server.icon;
  const { busy, change, start, question } = useStraightTo(pack, props);

  return (
    <li>
      <Icon url={icon && `data:image/png;base64,${icon}`} title={server.name} />
      <div className="what">
        <strong>{server.name}</strong>
        <span>{props.about}</span>
        {props.children}
      </div>
      {props.onEdit && (
        <button aria-label={`Edit ${server.name}`} onClick={props.onEdit}>
          Edit
        </button>
      )}
      <button
        aria-label={`Play on ${server.name}`}
        disabled={busy || change !== undefined}
        title={change?.task.label}
        onClick={() => start((onStep) => api.joinServer(pack.id, server, onStep))}
      >
        <Glyph name="play" />
        {busy ? "Getting ready…" : "Play"}
      </button>
      {question}
    </li>
  );
}

/** Undefined while the server hasn't answered yet, and null if it doesn't. */
function useStatus(address: string) {
  const [status, setStatus] = useState<api.ServerStatus | null>();
  useEffect(() => {
    let current = true;
    const ask = () =>
      api.serverStatus(address).then(
        (answer) => current && setStatus(answer),
        () => current && setStatus(null),
      );
    void ask();
    window.addEventListener("focus", ask);
    return () => {
      current = false;
      window.removeEventListener("focus", ask);
    };
  }, [address]);
  return status;
}

function PackServer(props: { pack: Pack; server: api.Server; onEdit: () => void } & Messages) {
  const { server } = props;
  const status = useStatus(server.address);
  const played = server.last_played === null ? "not played recently" : ago(server.last_played);
  const address = server.name === server.address ? "" : `${server.address} · `;
  const names = status ? whoIsOn(status) : "";
  return (
    <ServerRow {...props} about={`${address}${played}`} icon={status?.icon}>
      <span className={status ? "server-on" : undefined}>
        {status ? describeStatus(status) : status === null ? "Doesn't answer now" : "Asking…"}
      </span>
      {names && <span title={status?.names.join(", ")}>{names}</span>}
    </ServerRow>
  );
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
