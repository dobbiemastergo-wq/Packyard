import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Dialog, Problem, Status } from "../ui";
import * as api from "./api";
import { type SectionProps, useFresh } from "./HistoryPage";
import { read } from "./lines";
import { logTitle, when } from "./words";

const AT_FIRST = 6;
/** More lines than this at once make the window slow. */
const LINES = 2000;

const titles = { log: "", crash: "Crash report", java: "Java crash report" };

export function Logs({ pack, onError }: SectionProps) {
  const load = useCallback(() => api.listLogs(pack.id), [pack.id]);
  const [logs] = useFresh(load, onError, `logs ${pack.id}`);
  const [all, setAll] = useState(false);
  const [open, setOpen] = useState<api.LogFile | null>(null);
  if (!logs) return null;

  const title = (log: api.LogFile) => titles[log.kind] || logTitle(log.name);
  return (
    <section className="history-section">
      <h2>Logs and crash reports</h2>
      {logs.length === 0 && (
        <p className="none">After you play, this shows what the game wrote down.</p>
      )}
      <ul className="list">
        {(all ? logs : logs.slice(0, AT_FIRST)).map((log) => (
          <li key={log.name} className="log">
            <div className="what">
              <strong>{title(log)}</strong>
              <span>{log.name.endsWith(".gz") ? log.name : when(log.changed)}</span>
            </div>
            {log.kind !== "log" && <Status kind="bad" text="Crashed" />}
            <button
              aria-label={`Read ${title(log)}${log.kind === "log" ? "" : ` of ${when(log.changed)}`}`}
              onClick={() => setOpen(log)}
            >
              Read
            </button>
          </li>
        ))}
      </ul>
      {!all && logs.length > AT_FIRST && (
        <button className="more" onClick={() => setAll(true)}>
          Show all {logs.length}
        </button>
      )}
      {open && (
        <LogDialog
          packId={pack.id}
          log={open}
          title={title(open)}
          onClose={() => setOpen(null)}
        />
      )}
    </section>
  );
}

function LogDialog(props: {
  packId: string;
  log: api.LogFile;
  title: string;
  onClose: () => void;
}) {
  const { packId, log } = props;
  const [found, setFound] = useState<api.LogText | null>(null);
  const [error, setError] = useState("");
  const [copied, setCopied] = useState(false);
  const [problems, setProblems] = useState(false);
  const [wanted, setWanted] = useState("");
  const [link, setLink] = useState<"ask" | "uploading" | { url: string } | null>(null);
  const box = useRef<HTMLPreElement>(null);

  useEffect(() => {
    api.readLog(packId, log.name).then(setFound, (e) => setError(String(e)));
  }, [packId, log.name]);

  const lines = useMemo(() => (found ? read(found.text) : []), [found]);
  const matching = useMemo(() => {
    const text = wanted.trim().toLowerCase();
    return lines.filter(
      (l) => (!problems || l.level !== "normal") && l.text.toLowerCase().includes(text),
    );
  }, [lines, problems, wanted]);
  // A crash report starts with what went wrong. A log ends with it.
  const isLog = log.kind === "log";
  const shown = isLog ? matching.slice(-LINES) : matching.slice(0, LINES);

  useEffect(() => {
    if (isLog && box.current) box.current.scrollTop = box.current.scrollHeight;
  }, [isLog, found, problems, wanted]);

  async function upload() {
    setLink("uploading");
    setError("");
    try {
      const url = await api.shareLog(packId, log.name);
      setLink({ url });
      await navigator.clipboard.writeText(url).catch(() => {});
    } catch (e) {
      setLink(null);
      setError(String(e));
    }
  }

  async function copy(text: string) {
    try {
      await navigator.clipboard.writeText(text);
      setCopied(true);
    } catch {
      setError("Couldn't copy it. Select the text and press Ctrl+C.");
    }
  }

  return (
    <div className="wide-dialog">
      <Dialog title={props.title} onClose={props.onClose}>
        {error && (
          <p className="error">
            <Problem text={error} />
          </p>
        )}
        {found?.crashed && (
          <div className="log-cause">
            <strong>
              {found.suspects.length
                ? `The game crashed. The most likely cause is ${found.suspects[0]}.`
                : "The game crashed. It doesn't point at a mod."}
            </strong>
            {found.suspects.length > 1 && (
              <p>It could also be {found.suspects.slice(1).join(" or ")}.</p>
            )}
            {found.details && <pre>{found.details}</pre>}
          </div>
        )}
        {found && (
          <>
            <div className="log-tools">
              <input
                type="search"
                aria-label="Search in this log"
                placeholder="Search"
                value={wanted}
                onChange={(e) => setWanted(e.target.value)}
              />
              {isLog && (
                <button aria-pressed={problems} onClick={() => setProblems(!problems)}>
                  Only problems
                </button>
              )}
            </div>
            <pre className="log-text" ref={box} tabIndex={0} aria-label="Log">
              {(found.cut || shown.length < matching.length) && (
                <span className="skipped">This log is long, so only a part is shown.{"\n"}</span>
              )}
              {shown.map((line, i) => (
                <span key={i} className={line.level}>
                  {line.text}
                  {"\n"}
                </span>
              ))}
              {matching.length === 0 && "Nothing found"}
            </pre>
            <p>
              Your Windows name, sign-in tokens and server addresses are taken out, so you can share
              this. Chat messages and your player name are still in it.
            </p>
          </>
        )}
        {(link === "ask" || link === "uploading") && (
          <div className="log-link" role="group" aria-label="Make a link">
            <span>This puts the log on mclo.gs, where anyone with the link can read it.</span>
            <button data-keep={link === "uploading" || undefined} disabled={link === "uploading"} onClick={() => void upload()}>
              {link === "uploading" ? "Uploading…" : "Upload"}
            </button>
          </div>
        )}
        {typeof link === "object" && link && (
          <p className="log-link" role="status">
            The link is copied: <code>{link.url}</code>
          </p>
        )}
        <div className="buttons">
          <button disabled={!found || link !== null} onClick={() => setLink("ask")}>
            Get a link
          </button>
          <button disabled={!found} onClick={() => found && void copy(found.text)}>
            {copied ? "Copied" : "Copy to share"}
          </button>
          <button className="primary" onClick={props.onClose}>
            Close
          </button>
        </div>
      </Dialog>
    </div>
  );
}
