import { useCallback, useEffect, useReducer, useState } from "react";
import { knownWaiting } from "./library/useWaiting";
import type { Notice } from "./App";
import type { Pack } from "./api";
import { GAME_ENDED } from "./crash/Crash";
import { downloads, useJobs } from "./downloads/downloads";
import { changing, isActive, type Job, type Task } from "./downloads/queue";
import { listWorlds } from "./history/api";
import { Glyph } from "./icons";
import { deleteBackups } from "./storage/api";
import * as api from "./updateApi";
import { Confirm, Dialog, Icon, Progress, Status } from "./ui";
import "./updates.css";

const verdicts = {
  safe: { kind: "safe", text: "Safe" },
  needs_a_look: { kind: "careful", text: "Needs a look" },
  would_break: { kind: "bad", text: "Would break" },
} as const;

const count = (n: number, one: string, many = `${one}s`) => `${n} ${n === 1 ? one : many}`;

const when = (backup: api.Backup) => date(backup.created);

const date = (seconds: number) =>
  new Date(seconds * 1000).toLocaleString("en-GB", {
    day: "numeric",
    month: "long",
    hour: "2-digit",
    minute: "2-digit",
  });

const CHECKING = "Checking for updates";

/** The last report about each pack, so that it's still there after a look elsewhere. */
const reports = new Map<
  string,
  { pack: Pack; report: api.UpdateReport; chosen: ReadonlySet<string> }
>();

const isSame = (a: Pack, b: Pack) => a === b || JSON.stringify(a) === JSON.stringify(b);

type Updating = ReturnType<typeof useUpdates>;

/** Everything about updates and backups that has to survive switching tabs. */
export function useUpdates(props: {
  pack: Pack;
  onChange: (pack: Pack) => void;
  onNotice: (notice: Notice) => void;
  onError: (error: unknown) => void;
}) {
  const { pack, onChange, onNotice, onError } = props;
  const jobs = useJobs();
  const [, redraw] = useReducer((n: number) => n + 1, 0);
  const [run, setRun] = useState<api.LastRun | null>(null);
  const [backups, setBackups] = useState<api.Backup[]>([]);
  const [goingBack, setGoingBack] = useState<api.Backup | null>(null);
  const [working, setWorking] = useState<api.Working | null>(null);
  const [goingToWorking, setGoingToWorking] = useState(false);

  const refresh = useCallback(async () => {
    try {
      setRun(await api.lastRun(pack.id));
      setBackups(await api.listBackups(pack.id));
      // Last, because keeping a copy of the last game can take a moment.
      setWorking(await api.lastWorking(pack.id));
    } catch (error) {
      onError(error);
    }
  }, [pack.id, onError]);

  // Other parts of the page make backups too, when they change the pack. And the
  // game runs outside the app, so look again when the player comes back.
  useEffect(() => {
    void refresh();
    const onFocus = () => void refresh();
    window.addEventListener("focus", onFocus);
    window.addEventListener(GAME_ENDED, onFocus);
    return () => {
      window.removeEventListener("focus", onFocus);
      window.removeEventListener(GAME_ENDED, onFocus);
    };
  }, [refresh, pack]);

  const found = reports.get(pack.id);
  const isCheck = (j: Job) => isActive(j) && j.task.label === CHECKING && j.packId === pack.id;
  // While the pack is being changed, there is nothing useful to check.
  const job = changing(jobs, pack.id) ?? jobs.find(isCheck);

  const updated = ({ pack: after }: { pack: Pack }) => {
    onChange(after);
    onNotice({
      text: "Updated. Press Play to see if it starts. If it crashes, you can undo it here.",
      stay: true,
    });
    return refresh();
  };

  function work<T>(label: string, task: Pick<Task<T>, "work" | "done" | "check">) {
    downloads.run({ label, pack, ...task });
  }

  return {
    // A report about an older state of the pack is worthless.
    report: found && isSame(found.pack, pack) ? found.report : null,
    chosen: found?.chosen ?? new Set<string>(),
    busy: job && { label: job.task.label, step: job.step },
    run,
    backups,
    refresh,
    goingBack,
    setGoingBack,
    working,
    goingToWorking,
    setGoingToWorking,
    goToWorking: () => {
      setGoingToWorking(false);
      work("Going back to when it worked", {
        work: (onStep) => api.restoreWorking(pack.id, onStep),
        done: (restored) => {
          onChange(restored);
          onNotice({ text: `${pack.name} is back to how it was when it last worked` });
          return refresh();
        },
      });
    },
    toggle: (key: string) => {
      if (!found) return;
      const next = new Set(found.chosen);
      if (!next.delete(key)) next.add(key);
      reports.set(pack.id, { ...found, chosen: next });
      redraw();
    },
    check: () =>
      work(CHECKING, {
        check: true,
        work: (onStep) => api.checkUpdates(pack.id, onStep),
        done: (report) => {
          const safe = report.updates.filter((u) => u.risk === "safe").map((u) => u.key);
          reports.set(pack.id, { pack, report, chosen: new Set(safe) });
        },
      }),
    apply: () => {
      const keys = [...(found?.chosen ?? [])];
      work(`Updating ${pack.name}`, {
        work: (onStep) => api.applyUpdates(pack.id, keys, onStep),
        done: updated,
      });
    },
    applyHeldBack: (group: number) =>
      work(`Updating ${pack.name}`, {
        work: (onStep) => api.applyHeldBack(pack.id, group, onStep),
        done: updated,
      }),
    backUp: () =>
      work(`Backing up ${pack.name}`, {
        work: (onStep) => api.backUp(pack.id, onStep),
        done: () => {
          onNotice({ text: "The backup was made" });
          return refresh();
        },
      }),
    rename: (backup: api.Backup, name: string) =>
      api.nameBackup(pack.id, backup.id, name).then(refresh, onError),
    remove: (backup: api.Backup) =>
      work("Deleting a backup", {
        work: () => deleteBackups(pack.id, [backup.id]),
        done: () => {
          onNotice({ text: "The backup was moved to the Recycle Bin" });
          return refresh();
        },
      }),
    goBack: (backup: api.Backup, worlds: boolean) => {
      setGoingBack(null);
      work(`Going back to ${when(backup)}`, {
        work: (onStep) => api.restoreBackup(pack.id, backup.id, worlds, onStep),
        done: (restored) => {
          onChange(restored);
          onNotice({ text: `${pack.name} is back to how it was on ${when(backup)}` });
          return refresh();
        },
      });
    },
  };
}

export function GoBack({ pack, updates }: { pack: Pack; updates: Updating }) {
  const backup = updates.goingBack;
  if (updates.goingToWorking && updates.working) {
    return <WorkingDialog pack={pack} working={updates.working} updates={updates} />;
  }
  return backup && <GoBackDialog key={backup.id} pack={pack} backup={backup} updates={updates} />;
}

function WorkingDialog(props: { pack: Pack; working: api.Working; updates: Updating }) {
  const { pack, working, updates } = props;
  const close = () => updates.setGoingToWorking(false);
  return (
    <Dialog title="Go back to when it worked?" onClose={close}>
      <p>
        The mods and their settings go back to how they were on {date(working.at)}, the last time
        the game didn't crash. The pack as it is now is backed up first. Your worlds stay as they
        are.
      </p>
      {working.minecraft !== pack.minecraft && (
        <p>
          The pack goes back to Minecraft {working.minecraft}. Worlds you played in{" "}
          {pack.minecraft} can break in it.
        </p>
      )}
      <div className="buttons">
        <button onClick={close}>Cancel</button>
        <button className="primary" onClick={() => updates.goToWorking()}>
          Go back
        </button>
      </div>
    </Dialog>
  );
}

function GoBackDialog(props: { pack: Pack; backup: api.Backup; updates: Updating }) {
  const { pack, backup, updates } = props;
  // Worlds that were opened in another Minecraft version may not open in this one.
  const other = backup.minecraft !== null && backup.minecraft !== pack.minecraft;
  const [worlds, setWorlds] = useState(other);
  const close = () => updates.setGoingBack(null);
  return (
    <Dialog title={`Go back to ${when(backup)}?`} onClose={close}>
      <p>
        The mods and their settings go back to how they were. The pack as it is now is backed up
        first.
      </p>
      {other && (
        <p>
          The pack goes back to Minecraft {backup.minecraft}.
          {backup.worlds.length > 0 &&
            ` Worlds you played in ${pack.minecraft} can break in it, so it's safest to put them back too.`}
        </p>
      )}
      {backup.worlds.length > 0 && (
        <label className="worlds">
          <input type="checkbox" checked={worlds} onChange={(e) => setWorlds(e.target.checked)} />
          <span>
            Also put {count(backup.worlds.length, "world")} back. Anything you did in{" "}
            {backup.worlds.join(", ")} since then is undone too.
          </span>
        </label>
      )}
      <div className="buttons">
        <button onClick={close}>Cancel</button>
        <button className="primary" onClick={() => updates.goBack(backup, worlds)}>
          Go back
        </button>
      </div>
    </Dialog>
  );
}

export function Updates({ pack, updates }: { pack: Pack; updates: Updating }) {
  const { report, busy, chosen } = updates;
  // The library said there is an update, so show which without being asked.
  useEffect(() => {
    if (!report && !busy && knownWaiting(pack)?.files) updates.check();
  }, [pack.id]);
  return (
    <>
      <section className="update-section">
        {busy ? (
          <Progress label={busy.label} step={busy.step} />
        ) : report ? (
          <Report report={report} updates={updates} />
        ) : (
          <div className="empty">
            <h2>See what an update would do first</h2>
            <p>
              Packyard checks what every new version needs and what it clashes with. Nothing in your
              pack changes until you say so.
            </p>
            <button
              className="primary"
              disabled={pack.files.length === 0}
              onClick={() => updates.check()}
            >
              Check for updates
            </button>
          </div>
        )}
      </section>
      {report && !busy && chosen.size > 0 && (
        <p className="none">Packyard backs up the pack and its worlds before it updates.</p>
      )}
      <Backups pack={pack} updates={updates} />
    </>
  );
}

const names = (all: string[]) =>
  all.length < 2 ? all.join("") : `${all.slice(0, -1).join(", ")} and ${all.at(-1)}`;

const them = (all: unknown[]) => (all.length === 1 ? "it" : "them");

/** What another choice gives that the first one doesn't. */
const extra = (updates: api.Update[], first: api.Update[]) =>
  updates.filter((u) => !first.some((f) => f.key === u.key)).map((u) => u.title);

/** A mod that keeps others from being updated, with everything that waits for it. */
function HeldBack(props: { held: api.HeldBack; onApply: (group?: number) => void }) {
  const { held, onApply } = props;
  const { off, instead, updates } = held;
  const by = names(held.by);
  return (
    <section className="held-back">
      <Icon url={held.icon_url} title={held.by[0] ?? ""} />
      <div>
        <h3>
          {by} {held.by.length === 1 ? "holds" : "hold"} back {count(updates.length, "update")}
        </h3>
        {held.reasons.map((reason) => (
          <p key={reason}>{reason}</p>
        ))}
        <p>
          You can wait for a new version of {by}, or play without {names(off)} for now. Then these
          can be updated:
        </p>
        <ul className="plain">
          {updates.map((u) => (
            <li key={u.key}>
              <strong>{u.title}</strong> {u.from ? `${u.from} to ${u.to}` : u.to}
              {u.also_adds.length > 0 && ` · also adds ${u.also_adds.join(", ")}`}
            </li>
          ))}
        </ul>
        {held.can_switch_off && (
          <button onClick={() => onApply()}>
            Switch {names(off)} off and update {them(updates)}
          </button>
        )}
        {instead.map((other) => {
          const more = extra(other.updates, updates);
          const less = extra(updates, other.updates).filter((title) => !other.off.includes(title));
          return (
            <div className="instead" key={other.group}>
              <p>
                Or keep {names(off)} and play without {names(other.off)}. That gives you{" "}
                {count(other.updates.length, "update")}
                {more.length > 0 && `, including ${names(more)}`}
                {less.length > 0 && `, but not ${names(less)}`}.
              </p>
              <button onClick={() => onApply(other.group)}>
                Switch {names(other.off)} off instead
              </button>
            </div>
          );
        })}
      </div>
    </section>
  );
}

function headline({ updates, held_back }: api.UpdateReport) {
  const of = (risk: api.Update["risk"]) => updates.filter((u) => u.risk === risk).length;
  const parts = [
    of("safe") && `${count(of("safe"), "update")} ${of("safe") === 1 ? "is" : "are"} safe`,
    of("needs_a_look") &&
      `${of("needs_a_look")} ${of("needs_a_look") === 1 ? "needs" : "need"} a look`,
    of("would_break") && `${of("would_break")} would break your pack`,
  ].filter(Boolean);
  if (parts.length === 0 && held_back.length > 0) return "Nothing to update for now";
  if (parts.length === 0) return "Everything is up to date";
  const text = parts.join(", ");
  return of("safe") ? text : text.replace(/^\d+/, (n) => count(Number(n), "update"));
}

function Report({ report, updates }: { report: api.UpdateReport; updates: Updating }) {
  const { chosen } = updates;
  // What needs attention comes first.
  const order = ["would_break", "needs_a_look", "safe"];
  const sorted = [...report.updates].sort((a, b) => order.indexOf(a.risk) - order.indexOf(b.risk));
  return (
    <>
      <div className="update-heading">
        <div>
          <h2>{headline(report)}</h2>
          <p>
            By the mods' own rules. Some mods clash without saying so.
          </p>
        </div>
        {sorted.some((u) => u.risk !== "would_break") ? (
          <button
            className="primary big"
            disabled={chosen.size === 0}
            onClick={() => updates.apply()}
          >
            Update {chosen.size} selected
          </button>
        ) : (
          <button onClick={() => updates.check()}>Check again</button>
        )}
      </div>
      {sorted.length > 0 && (
        <ul className="list update-list">
          {sorted.map((u) => (
            <li key={u.key}>
              <input
                type="checkbox"
                aria-label={`Update ${u.title}`}
                checked={chosen.has(u.key)}
                disabled={u.risk === "would_break"}
                onChange={() => updates.toggle(u.key)}
              />
              <Icon url={u.icon_url} title={u.title} />
              <div className="what">
                <strong>{u.title}</strong>
                <span>
                  {u.from ? `${u.from} to ${u.to}` : u.to}
                  {u.also_adds.length > 0 && ` · also adds ${u.also_adds.join(", ")}`}
                </span>
                {u.newer && (
                  <span className="reason">
                    This is the newest version that works. {u.newer.version} would break your pack:{" "}
                    {u.newer.reason}
                  </span>
                )}
                {u.reasons.map((reason) => (
                  <span className="reason" key={reason}>
                    {reason}
                  </span>
                ))}
              </div>
              <Status {...verdicts[u.risk]} />
            </li>
          ))}
        </ul>
      )}
      {report.held_back.map((held, i) => (
        <HeldBack
          key={held.by.join()}
          held={held}
          onApply={(group = i) => updates.applyHeldBack(group)}
        />
      ))}
      {report.already_broken.length > 0 && (
        <details>
          <summary>{count(report.already_broken.length, "problem")} the pack already has</summary>
          <ul className="plain">
            {report.already_broken.map((text) => (
              <li key={text}>{text}</li>
            ))}
          </ul>
        </details>
      )}
      {report.unchecked.length > 0 && (
        <details>
          <summary>{count(report.unchecked.length, "file")} Packyard won't update</summary>
          <ul className="plain">
            {report.unchecked.map((m) => (
              <li key={m.title}>
                {m.title}: {m.reason}
              </li>
            ))}
          </ul>
        </details>
      )}
    </>
  );
}

const outcomes: Record<api.LastRun["state"], string> = {
  not_played: "You haven't played since.",
  playing: "The game is running now.",
  fine: "The game started fine after it.",
  crashed: "The game crashed after it.",
  unclear: "It isn't clear whether the game started.",
};

function NameBackup(props: { backup: api.Backup; updates: Updating; onClose: () => void }) {
  const { backup, updates, onClose } = props;
  const [name, setName] = useState(backup.name ?? "");
  return (
    <Dialog title="Name this backup" onClose={onClose}>
      <form
        onSubmit={(e) => {
          e.preventDefault();
          onClose();
          void updates.rename(backup, name);
        }}
      >
        <label>
          Name
          <input
            value={name}
            maxLength={60}
            placeholder="Before the dragon"
            onChange={(e) => setName(e.target.value)}
            autoFocus
          />
        </label>
        <p>A backup with a name stays until you delete it.</p>
        <div className="buttons">
          <button type="button" onClick={onClose}>
            Cancel
          </button>
          <button className="primary" disabled={!name.trim() && !backup.name}>
            {name.trim() || !backup.name ? "Save name" : "Remove name"}
          </button>
        </div>
      </form>
    </Dialog>
  );
}

function DeleteBackup(props: {
  pack: Pack;
  backup: api.Backup;
  updates: Updating;
  onClose: () => void;
}) {
  const { pack, backup, updates } = props;
  /** Worlds that no other backup of the pack has, and the pack itself neither. */
  const [lost, setLost] = useState<string[] | null>(null);
  useEffect(() => {
    const others = updates.backups.filter((b) => b.id !== backup.id).flatMap((b) => b.worlds);
    const find = (here: string[]) => {
      const kept = new Set([...others, ...here].map((w) => w.toLowerCase()));
      setLost(backup.worlds.filter((w) => !kept.has(w.toLowerCase())));
    };
    // If the worlds can't be read, all of them could be lost.
    listWorlds(pack.id).then(
      (all) => find(all.filter((w) => w.here).map((w) => w.folder)),
      () => find([]),
    );
  }, [pack.id, backup, updates.backups]);
  if (!lost) return null;
  return (
    <Confirm
      title={`Delete ${backup.name ?? `the backup of ${when(backup)}`}?`}
      text={
        "It moves to the Recycle Bin. You can't go back to a deleted backup in Packyard." +
        (lost.length ? ` Careful: ${names(lost)} ${lost.length === 1 ? "isn't" : "aren't"} in the pack any more.` : "")
      }
      action="Delete backup"
      onConfirm={() => {
        props.onClose();
        updates.remove(backup);
      }}
      onClose={props.onClose}
    />
  );
}

function Backups({ pack, updates }: { pack: Pack; updates: Updating }) {
  const { backups, run, busy } = updates;
  const [naming, setNaming] = useState<api.Backup | null>(null);
  const [deleting, setDeleting] = useState<api.Backup | null>(null);
  return (
    <section className="update-section">
      <div className="heading">
        <h2>Backups</h2>
        <button disabled={busy !== undefined} onClick={() => updates.backUp()}>
          Back up now
        </button>
      </div>
      <p>
        Each one has the mods, settings and worlds. Your own backups stay, and so do those
        with a name. Settings, General says how many automatic ones are kept.
      </p>
      {updates.working && (
        <p className="worked">
          <button disabled={busy !== undefined} onClick={() => updates.setGoingToWorking(true)}>
            Go back to when it worked
          </button>
          <span>Mods and settings from {date(updates.working.at)}. Worlds stay as they are.</span>
        </p>
      )}
      {backups.length > 0 && (
        <ul className="list update-list">
          {backups.map((b) => (
            <li key={b.id}>
              <div className="what">
                <strong>{b.name ?? b.reason}</strong>
                <span>
                  {b.name && `${b.reason} · `}
                  {when(b)} · {count(b.worlds.length, "world")}
                </span>
                {run?.backup.id === b.id && <span className="reason">{outcomes[run.state]}</span>}
              </div>
              <button
                aria-label={`Go back to ${when(b)}`}
                disabled={busy !== undefined}
                onClick={() => updates.setGoingBack(b)}
              >
                Go back
              </button>
              <div className="backup-tools">
                <button
                  className="quiet"
                  aria-label={`Name the backup of ${when(b)}`}
                  title="Name"
                  onClick={() => setNaming(b)}
                >
                  <Glyph name="draw" />
                </button>
                <button
                  className="quiet"
                  aria-label={`Delete the backup of ${when(b)}`}
                  title="Delete"
                  disabled={busy !== undefined}
                  onClick={() => setDeleting(b)}
                >
                  <Glyph name="bin" />
                </button>
              </div>
            </li>
          ))}
        </ul>
      )}
      {naming && (
        <NameBackup backup={naming} updates={updates} onClose={() => setNaming(null)} />
      )}
      {deleting && (
        <DeleteBackup
          pack={pack}
          backup={deleting}
          updates={updates}
          onClose={() => setDeleting(null)}
        />
      )}
    </section>
  );
}
