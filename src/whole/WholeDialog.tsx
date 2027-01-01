import { useEffect, useRef, useState } from "react";
import type { Notice } from "../App";
import { loaderNames, type Pack } from "../api";
import { downloads, useJob, waitingFor } from "../downloads/downloads";
import "../share.css";
import { Dialog, Icon, Problem, Progress } from "../ui";
import * as api from "./api";

export type Task =
  /** `change` is for a version of the modpack that is picked for its Minecraft. */
  | { kind: "modrinth"; version: string; test: boolean; change?: boolean }
  | { kind: "friend" }
  | { kind: "compare" };

const KEY = "whole pack";
const count = (n: number, one: string, many = `${one}s`) => `${n} ${n === 1 ? one : many}`;

/** Checks first, shows what would happen, and only then changes the pack. */
export function WholeDialog(props: {
  pack: Pack;
  task: Task;
  onClose: () => void;
  /** Called when the pack is changed, also after this window was closed. */
  onDone: (pack: Pack, notice: Notice) => void;
}) {
  const { pack, task } = props;
  const comparing = task.kind === "compare";
  const changing = task.kind === "modrinth" && task.change === true;
  const [code, setCode] = useState("");
  const [report, setReport] = useState<api.Report | null>(null);
  const job = useJob(KEY, pack.id);
  const [error, setError] = useState("");
  const [keepExtra, setKeepExtra] = useState(false);
  const [packSettings, setPackSettings] = useState(changing);

  const label = comparing ? "Comparing the mods" : "Checking the new version";
  // The answer is only of use in this window.
  const checking = useRef(0);
  useEffect(() => () => downloads.cancel(checking.current), []);

  function check(from: api.From) {
    setError("");
    checking.current = downloads.run({
      label,
      pack,
      check: true,
      hide: "after",
      key: KEY,
      work: (onStep) =>
        comparing && from.kind === "code"
          ? api.comparePack(pack.id, from.code, onStep)
          : api.checkWhole(pack.id, from, onStep),
      done: setReport,
      failed: (e) => setError(String(e)),
    });
  }

  function apply() {
    const choices = { keep_extra: keepExtra, pack_settings: packSettings };
    downloads.run({
      label: comparing
        ? "Matching with a friend"
        : `${changing ? "Changing" : "Updating"} ${pack.name}`,
      pack,
      work: (onStep) => api.applyWhole(pack.id, choices, onStep),
      done: (done) => {
        const left = done.left_out.map((m) => m.title).join(", ");
        props.onDone(done.pack, {
          text: `${
            comparing
              ? "Your mods now match"
              : changing
                ? `${pack.name} is now on Minecraft ${done.pack.minecraft}`
                : `${pack.name} was updated`
          }.${
            left && ` Left out: ${left}.`
          } You can undo it under Backups.`,
          stay: true,
        });
      },
    });
    props.onClose();
  }

  // A version from Modrinth needs nothing more from the player.
  useEffect(() => {
    if (task.kind === "modrinth") check({ kind: "modrinth", version: task.version });
  }, []);

  const title = comparing
    ? "Compare with a friend"
    : task.kind === "friend"
      ? "Update from a friend"
      : `${changing ? "Change" : "Update"} ${pack.name}`;
  const same =
    report !== null &&
    report.changes.length + report.left_out.length + report.settings + report.settings_kept === 0 &&
    report.from.minecraft === report.to.minecraft &&
    report.from.loader === report.to.loader &&
    report.from.loader_version === report.to.loader_version;
  // A new version can be the same on this PC, but then the pack should still know it has it.
  const done = same && (comparing || report.from.version === report.to.version);
  const onlyYours = report?.changes.some((c) => c.kind === "removed") ?? false;

  return (
    <Dialog title={title} onClose={props.onClose}>
      {job ? (
        <Progress label={waitingFor(job) ?? label} step={job.step} />
      ) : report ? (
        <div className="whole-report">
          {done ? (
            <p>{comparing ? "You have the same mods." : "You already have all of this."}</p>
          ) : (
            <>
              {task.kind === "modrinth" && task.test && (
                <p className="whole-warning">
                  This is a test version, not a full release. Things can still break.
                </p>
              )}
              <Details report={report} comparing={comparing} />
            </>
          )}
        </div>
      ) : (
        task.kind !== "modrinth" && (
          <div className="share">
            <p>
              {comparing
                ? "Your friend presses Share on their pack and sends you the code."
                : "Paste your friend's new code, or choose the file they sent."}
            </p>
            <textarea
              aria-label="Code"
              placeholder="Paste the code from your friend here"
              rows={5}
              value={code}
              onChange={(e) => setCode(e.target.value)}
              spellCheck={false}
              autoFocus
            />
          </div>
        )
      )}
      {!job && comparing && onlyYours && (
        <label className="whole-choice">
          <input
            type="checkbox"
            checked={keepExtra}
            onChange={(e) => setKeepExtra(e.target.checked)}
          />
          Keep the mods only you have
        </label>
      )}
      {!job && report !== null && report.settings_kept > 0 && (
        <label className="whole-choice">
          <input
            type="checkbox"
            checked={packSettings}
            onChange={(e) => setPackSettings(e.target.checked)}
          />
          Replace {count(report.settings_kept, "settings file")} that changed on your PC with
          the pack's
        </label>
      )}
      {error && (
        <p className="error" role="alert">
          <Problem text={error} />
        </p>
      )}
      <div className="buttons">
        <button onClick={props.onClose}>
          {done ? "Close" : "Cancel"}
        </button>
        {!report && task.kind === "friend" && (
          <button disabled={job !== null} onClick={() => check({ kind: "file" })}>
            Choose a file
          </button>
        )}
        {!report && task.kind !== "modrinth" && (
          <button
            className="primary"
            disabled={!code.trim() || job !== null}
            onClick={() => check({ kind: "code", code })}
          >
            {comparing ? "Compare" : "See what changes"}
          </button>
        )}
        {!report && task.kind === "modrinth" && error && (
          <button className="primary" onClick={() => check({ kind: "modrinth", version: task.version })}>
            Try again
          </button>
        )}
        {report && !done && (
          <button className="primary" disabled={job !== null} onClick={apply}>
            {comparing ? "Match my mods" : changing ? "Change pack" : "Update pack"}
          </button>
        )}
      </div>
    </Dialog>
  );
}

function Details({ report, comparing }: { report: api.Report; comparing: boolean }) {
  const { from, to } = report;
  const of = (...kinds: api.Change["kind"][]) =>
    report.changes.filter((c) => kinds.includes(c.kind));
  const groups = [
    {
      title: comparing ? "Different version" : "Updated",
      changes: of("updated"),
    },
    { title: comparing ? "Only your friend has" : "New", changes: of("added") },
    { title: comparing ? "Only you have" : "Removed", changes: of("removed") },
    {
      title: "Switched on or off",
      changes: of("switchedon", "switchedoff"),
    },
  ].filter((g) => g.changes.length > 0);
  const text = (c: api.Change) => {
    if (c.kind === "switchedon") return "Will be switched on";
    if (c.kind === "switchedoff") return "Will be switched off";
    const [old, now] = [c.from ?? "another version", c.to ?? "another version"];
    if (c.kind === "updated") return comparing ? `You ${old} · friend ${now}` : `${old} to ${now}`;
    return (c.kind === "added" ? c.to : c.from) ?? "";
  };
  const loader = (b: api.Report["from"]) => `${loaderNames[b.loader]} ${b.loader_version}`;
  return (
    <>
      {from.minecraft !== to.minecraft && (
        <p className="whole-warning">
          Minecraft changes from {from.minecraft} to {to.minecraft}. Not every world survives that.
          Your worlds are backed up first.
        </p>
      )}
      {loader(from) !== loader(to) && (
        <p>
          {loader(from)} becomes {loader(to)}.
        </p>
      )}
      {groups.map((group) => (
        <section key={group.title}>
          <h3>
            {group.title} <span>{group.changes.length}</span>
          </h3>
          <ul>
            {group.changes.map((c, i) => (
              <li key={i}>
                <Icon url={c.icon_url} title={c.title} />
                <strong>{c.title}</strong>
                <span>{text(c)}</span>
              </li>
            ))}
          </ul>
        </section>
      ))}
      {report.left_out.length > 0 && (
        <section>
          <h3>
            {comparing ? "Doesn't work with these mods" : "Your mods that don't work with it"}{" "}
            <span>{report.left_out.length}</span>
          </h3>
          <ul>
            {report.left_out.map((m) => (
              <li key={m.title} className="reason">
                <strong>{m.title}</strong>
                <span>{m.reason}</span>
              </li>
            ))}
          </ul>
        </section>
      )}
      {report.warnings.map((w) => (
        <p key={w}>{w}</p>
      ))}
      {report.settings > 0 && <p>{count(report.settings, "settings file")} will change.</p>}
      {!comparing && report.yours.length > 0 && (
        <p>Your own mods stay: {report.yours.join(", ")}.</p>
      )}
      {report.stays_out.length > 0 && (
        <p>You removed these before, so they stay out: {report.stays_out.join(", ")}.</p>
      )}
      {report.unknown.length > 0 && (
        <p>
          These aren't on Modrinth, so a code can't say if your friend has them:{" "}
          {report.unknown.join(", ")}.
        </p>
      )}
      {report.old_java != null && (
        <p>
          This pack uses its own Java {report.old_java}, which can't run Minecraft{" "}
          {report.to.minecraft}. It switches to the Java that comes with Minecraft.
        </p>
      )}
      {report.missing > 0 && (
        <p>{count(report.missing, "file")} in the code can no longer be found on Modrinth.</p>
      )}
    </>
  );
}
