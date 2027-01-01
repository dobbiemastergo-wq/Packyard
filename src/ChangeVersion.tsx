import { useEffect, useRef, useState } from "react";
import type { ExpectPack, Notice } from "./App";
import { type Loader, loaderNames, type Pack } from "./api";
import { useLoaders } from "./useLoaders";
import { VersionFields } from "./VersionFields";
import { downloads, useJob, waitingFor } from "./downloads/downloads";
import { Glyph } from "./icons";
import { useLoaderVersion } from "./LoaderVersion";
import * as api from "./moveApi";
import { packEdition, type PackVersion } from "./whole/api";
import { WholeDialog } from "./whole/WholeDialog";
import { Dialog, Icon, Problem, Progress, Status } from "./ui";
import { PortWarning } from "./StandInQuestion";
import "./changeVersion.css";

const mods = (n: number) => (n === 1 ? "1 mod" : `${n} mods`);
const name = (target: api.Target) =>
  `${loaderNames[target.loader]} ${target.minecraft}`;
/** Also says which loader version, when nothing else changes. */
const changed = (pack: Pack, report: api.MoveReport) =>
  report.minecraft === pack.minecraft && report.loader === pack.loader
    ? `${name(report)} with loader ${report.loader_version}`
    : name(report);

const KEY = "change version";
const count = new Intl.NumberFormat("en", {
  notation: "compact",
  maximumFractionDigits: 1,
});
const CHECKING = "Checking the mods";

interface Props {
  pack: Pack;
  onChange: (pack: Pack) => void;
  expectPack: ExpectPack;
  onNotice: (notice: Notice) => void;
}

/** The button beside a pack's version, and everything it opens. */
export function ChangeVersion(props: Props) {
  const [open, setOpen] = useState(false);
  return (
    <>
      <button className="change-version" onClick={() => setOpen(true)}>
        Change version
      </button>
      {open && <ChangeDialog {...props} onClose={() => setOpen(false)} />}
    </>
  );
}

/** The entry of a pack's ⋯ menu that opens a `ChangeDialog`. */
export function VersionChoice({
  menu,
  onPick,
}: {
  menu: string;
  onPick: () => void;
}) {
  return (
    <button popoverTarget={menu} popoverTargetAction="hide" onClick={onPick}>
      <Glyph name="swap" />
      Change version
    </button>
  );
}

export function ChangeDialog(props: Props & { onClose: () => void }) {
  const { pack, onClose } = props;
  const [minecraft, setMinecraft] = useState(pack.minecraft);
  const [picked, setPicked] = useState<Loader>(pack.loader);
  const { loader, exists, checking: looking } = useLoaders(minecraft, picked);
  const unchanged = minecraft === pack.minecraft && loader === pack.loader;
  // Starts on the recommended one, like when a pack is made.
  const [loaderVersion, setLoaderVersion] = useLoaderVersion(minecraft, loader);
  const [report, setReport] = useState<api.MoveReport | null>(null);
  const job = useJob(KEY, pack.id);
  const [error, setError] = useState("");
  /** The modpack's own version for the picked Minecraft, once one was found. */
  const [edition, setEdition] = useState<PackVersion | null>(null);
  const [useEdition, setUseEdition] = useState(false);
  const [finding, setFinding] = useState(false);
  const open = useRef(true);
  useEffect(() => {
    open.current = true;
    return () => {
      open.current = false;
    };
  }, []);
  /** Community versions that were chosen: by the project they replace. */
  const [standIns, setStandIns] = useState<Record<string, string>>({});

  // The answer is only of use in this window.
  const checking = useRef(0);
  useEffect(() => () => downloads.cancel(checking.current), []);

  function check(
    target: api.Target & { loaderVersion?: string },
    chosen: Record<string, string>,
  ) {
    setError("");
    setStandIns(chosen);
    checking.current = downloads.run({
      label: CHECKING,
      pack,
      check: true,
      hide: "after",
      key: KEY,
      work: (onStep) => api.checkMove(pack.id, target, chosen, onStep),
      done: setReport,
      failed: (e) => setError(String(e)),
    });
  }

  /** A modpack's own version for that Minecraft is offered before moving mods. */
  async function next() {
    const target = {
      minecraft,
      loader,
      loaderVersion: loaderVersion || undefined,
    };
    if (minecraft !== pack.minecraft) {
      setError("");
      setFinding(true);
      // Without an answer the mods can still be moved one by one.
      const found = await packEdition(pack.id, minecraft, loader).catch(
        () => null,
      );
      if (!open.current) return;
      setFinding(false);
      if (found) return setEdition(found);
    }
    check(target, {});
  }

  function change(target: api.MoveReport, fixes: boolean) {
    downloads.run({
      label: `Changing to ${changed(pack, target)}`,
      pack,
      work: (onStep) => api.movePack(pack.id, target, fixes, onStep),
      done: (moved) => {
        props.onChange(moved.pack);
        props.onNotice({
          text: `${pack.name} is now on ${changed(pack, target)}. You can undo it under Updates.`,
          stay: true,
        });
      },
    });
    onClose();
  }

  function copy(
    target: api.Target,
    title: string,
    worlds: boolean,
    fixes: boolean,
  ) {
    const arrived = props.expectPack();
    downloads.run({
      label: `Making ${title}`,
      pack,
      work: (onStep) =>
        api.moveCopy(pack.id, target, title, worlds, fixes, onStep),
      done: (made) =>
        arrived(made, {
          text: `${made.name} was made. ${pack.name} is still the same.`,
        }),
    });
    onClose();
  }

  const same =
    unchanged &&
    (loader === "vanilla" || loaderVersion === pack.loader_version);
  if (edition && useEdition) {
    return (
      <WholeDialog
        pack={pack}
        task={{
          kind: "modrinth",
          version: edition.id,
          test: !edition.is_release,
          change: true,
        }}
        onClose={onClose}
        onDone={(changedPack, notice) => {
          props.onChange(changedPack);
          props.onNotice(notice);
        }}
      />
    );
  }
  return (
    <Dialog
      title={
        report ? `${pack.name} on ${changed(pack, report)}` : "Change version"
      }
      onClose={onClose}
    >
      {error && (
        <p className="error" role="alert">
          <Problem text={error} />
        </p>
      )}
      {job ? (
        <>
          <Progress label={waitingFor(job) ?? CHECKING} step={job.step} />
          <div className="buttons" data-keep>
            <button onClick={onClose}>Cancel</button>
          </div>
        </>
      ) : report ? (
        <Report
          pack={pack}
          report={report}
          chosen={Object.keys(standIns).length > 0}
          onBack={() => setReport(null)}
          onPort={(missing, port) =>
            check(
              { ...report, loaderVersion: report.loader_version },
              { ...standIns, [missing]: port },
            )
          }
          onChange={change}
          onCopy={copy}
        />
      ) : edition ? (
        <div className="edition">
          <p>
            {pack.name} has its own version for Minecraft {minecraft}:{" "}
            <b>{edition.number}</b>. Its mods and settings were put together for
            it, so this is the safest choice.
          </p>
          <div className="buttons">
            <button className="quiet" onClick={() => setEdition(null)}>
              Back
            </button>
            <button
              onClick={() => {
                setEdition(null);
                check(
                  {
                    minecraft,
                    loader,
                    loaderVersion: loaderVersion || undefined,
                  },
                  {},
                );
              }}
            >
              Keep my current mods
            </button>
            <button className="primary" onClick={() => setUseEdition(true)}>
              Use {edition.number}
            </button>
          </div>
        </div>
      ) : (
        <form
          onSubmit={(event) => {
            event.preventDefault();
            void next();
          }}
        >
          <VersionFields
            minecraft={minecraft}
            current={pack}
            autoFocus
            loader={loader}
            exists={exists}
            loaderVersion={loaderVersion}
            onMinecraft={setMinecraft}
            onLoader={setPicked}
            onLoaderVersion={setLoaderVersion}
            onError={(e) => setError(String(e))}
          />
          <p>You first see which mods work on it. Nothing changes yet.</p>
          <div className="buttons">
            <button type="button" onClick={onClose}>
              Cancel
            </button>
            <button className="primary" disabled={same || looking || finding}>
              {looking
                ? "Checking loaders…"
                : finding
                  ? "Looking…"
                  : "Check mods"}
            </button>
          </div>
        </form>
      )}
    </Dialog>
  );
}

function Report(props: {
  pack: Pack;
  report: api.MoveReport;
  /** Whether community versions were picked, which closing would forget. */
  chosen: boolean;
  onBack: () => void;
  onPort: (missing: string, port: string) => void;
  onChange: (target: api.MoveReport, fixes: boolean) => void;
  onCopy: (
    target: api.Target,
    name: string,
    worlds: boolean,
    fixes: boolean,
  ) => void;
}) {
  const { pack, report } = props;
  const hasWorlds = report.worlds.length > 0;
  const [title, setTitle] = useState(
    `${pack.name} ${report.minecraft}`.slice(0, 80),
  );
  const [worlds, setWorlds] = useState(hasWorlds && !report.older);
  const [step, setStep] = useState<"look" | "copy" | "change">("look");

  const test = useTestStart(pack, report);
  const [fixes, setFixes] = useState(true);
  // Only what is on the screen is done.
  const shown = fixes && !!test.found;

  const of = (fate: api.MovedMod["fate"]) =>
    report.mods.filter((m) => m.fate === fate);
  const [out, look, works] = [of("left_out"), of("needs_a_look"), of("works")];
  const total = out.length + look.length + works.length;
  // Also for mods that only others need: a community version does that job too.
  const ports = usePorts(pack, report);
  const staying = total - out.length;
  // Not every world has something of these mods in it, but Packyard can't tell.
  const lost =
    hasWorlds && out.length > 0
      ? "Blocks and items from mods that are left out disappear from worlds."
      : "";
  const older = report.older && hasWorlds;

  if (step === "copy") {
    return (
      <form
        onSubmit={(e) => {
          e.preventDefault();
          props.onCopy(report, title, worlds, shown);
        }}
      >
        <label>
          Name of the copy
          <input
            value={title}
            onChange={(e) => setTitle(e.target.value)}
            maxLength={80}
            autoFocus
          />
        </label>
        {hasWorlds && (
          <label className="with-worlds">
            <input
              type="checkbox"
              checked={worlds}
              onChange={(e) => setWorlds(e.target.checked)}
            />
            <span>Copy the worlds too</span>
          </label>
        )}
        {worlds && older && (
          <p className="world-warning">
            Minecraft {report.minecraft} is older, so the copied worlds can
            break or not open.
          </p>
        )}
        {worlds && lost && <p>{lost}</p>}
        <p>{pack.name} and its worlds stay as they are.</p>
        <div className="buttons">
          <button type="button" onClick={() => setStep("look")}>
            Back
          </button>
          <button className="primary" disabled={!title.trim()}>
            Make the copy
          </button>
        </div>
      </form>
    );
  }

  if (step === "change") {
    return (
      <>
        {older && (
          <p className="world-warning">
            Minecraft {report.minecraft} is older than {pack.minecraft}. Your
            worlds can break or not open in it. Making a copy is safer.
          </p>
        )}
        {lost && <p>{lost}</p>}
        <p>
          Packyard backs up the pack{hasWorlds && " and its worlds"} first, so
          you can go back.
        </p>
        <div className="buttons">
          <button onClick={() => setStep("look")}>Back</button>
          <button
            className={older ? "danger" : "primary"}
            onClick={() => props.onChange(report, shown)}
          >
            Change {pack.name}
          </button>
        </div>
      </>
    );
  }

  return (
    <>
      <p className="verdict" data-keep={props.chosen || undefined}>
        {total === 0
          ? "This pack has no mods to check."
          : out.length === 0
            ? `${total === 1 ? "The mod comes" : `All ${total} mods come`} along.`
            : `${staying} of ${mods(total)} ${staying === 1 ? "comes" : "come"} along.`}
        {report.also_adds.length > 0 &&
          ` They also need ${report.also_adds.join(", ")}.`}
      </p>
      {older && (
        <p className="world-warning">
          Minecraft {report.minecraft} is older than {pack.minecraft}. Worlds
          can break when they move to an older version.
        </p>
      )}
      {report.old_java != null && (
        <p>
          This pack uses its own Java {report.old_java}, which can't run
          Minecraft {report.minecraft}. It switches to the Java that comes with
          Minecraft.
        </p>
      )}
      <div className="fates">
        <Mods mods={out} ports={ports} onPort={props.onPort} />
        <Mods mods={of("not_needed")} ports={ports} onPort={props.onPort} />
        <Mods mods={look} />
        <Mods mods={report.packs.filter((m) => m.fate !== "works")} />
        {works.length > 0 && (
          <details open={out.length + look.length === 0}>
            <summary>{mods(works.length)} without problems</summary>
            <Mods mods={works} />
          </details>
        )}
      </div>
      <TestStart test={test} pack={pack} fixes={fixes} onFixes={setFixes} />
      <div className="buttons">
        <button className="quiet" onClick={props.onBack}>
          Back
        </button>
        <button onClick={() => setStep("change")} disabled={!!test.job}>
          Change this pack
        </button>
        <button
          className="primary"
          onClick={() => setStep("copy")}
          disabled={!!test.job}
        >
          Make a copy
        </button>
      </div>
    </>
  );
}

const TEST = "test start";

/** Starting the game on a copy, which finds what no mod says about itself. */
function useTestStart(pack: Pack, report: api.MoveReport) {
  const [can, setCan] = useState<boolean | null>(null);
  const [said, setSaid] = useState("");
  const [found, setFound] = useState<api.TestReport | null>(null);
  const [error, setError] = useState("");
  const job = useJob(TEST, pack.id);
  const running = useRef(0);
  useEffect(() => {
    api.canTestStart().then(setCan, () => setCan(false));
    return () => downloads.cancel(running.current);
  }, []);

  function start() {
    setError("");
    setSaid("Getting ready");
    setFound(null);
    running.current = downloads.run({
      label: `Test start of ${pack.name}`,
      pack,
      check: true,
      hide: "after",
      key: TEST,
      work: (onStep) => api.testMove(pack.id, report, setSaid, onStep),
      done: setFound,
      failed: (e) => setError(String(e)),
    });
  }

  const cancel = () => downloads.cancel(running.current);
  return { can, said, found, error, job, start, cancel };
}

function TestStart(props: {
  test: ReturnType<typeof useTestStart>;
  pack: Pack;
  fixes: boolean;
  onFixes: (fixes: boolean) => void;
}) {
  const { can, said, found, error, job, start, cancel } = props.test;
  if (can === null) return null;
  if (!can) {
    return (
      <p className="test-start">
        Sign in to Minecraft to also try the change with a test start.
      </p>
    );
  }
  const downloading =
    job?.step && job.step.done < job.step.total ? job.step : null;
  return (
    // A finished test took minutes, so a click beside doesn't throw it away.
    <div className="test-start" data-keep={job || found ? true : undefined}>
      {error && (
        <p className="error" role="alert">
          <Problem text={error} />
        </p>
      )}
      {job ? (
        <>
          <Progress label={waitingFor(job) ?? said} step={downloading} />
          <button className="quiet" onClick={cancel}>
            Stop the test
          </button>
        </>
      ) : found ? (
        <TestResult
          found={found}
          pack={props.pack}
          fixes={props.fixes}
          onFixes={props.onFixes}
        />
      ) : (
        <>
          <p>
            A test start runs the game on a copy, out of sight. It finds clashes
            that no mod tells about, and settings the new versions can't read.
          </p>
          <button onClick={start}>Test start</button>
        </>
      )}
    </div>
  );
}

function TestResult(props: {
  found: api.TestReport;
  pack: Pack;
  fixes: boolean;
  onFixes: (fixes: boolean) => void;
}) {
  const { found, pack } = props;
  if (found.outcome === "starts") {
    return (
      <p className="verdict">
        <Status kind="safe" text="Test passed" /> The game got to the main menu.
      </p>
    );
  }
  if (found.outcome === "starts_with_changes") {
    return (
      <div className="test-found">
        <p className="verdict">
          <Status kind="careful" text="Needs changes" /> The game crashed at
          first. With these changes it gets to the main menu.
        </p>
        <ul>
          {found.off.map((title) => (
            <li key={title}>
              Switch off <b>{title}</b>
            </li>
          ))}
          {found.settings.map((file) => (
            <li key={file}>
              Start over with <b>{file}</b>
            </li>
          ))}
        </ul>
        <label className="with-worlds">
          <input
            type="checkbox"
            checked={props.fixes}
            onChange={(e) => props.onFixes(e.target.checked)}
          />
          <span>Make these changes too</span>
        </label>
      </div>
    );
  }
  const unclear = found.outcome === "unclear";
  const starts =
    found.tried === 1 ? "1 test start" : `${found.tried} test starts`;
  const stay = `Your pack hasn't changed, and it can stay on ${loaderNames[pack.loader]} ${pack.minecraft}.`;
  return (
    <div className="test-found failed">
      <p className="verdict">
        <Status kind="bad" text={unclear ? "Unclear" : "Still crashes"} />{" "}
        {unclear
          ? "The game didn't finish loading, so there is no telling whether it works."
          : `The game still crashes. Packyard did ${starts} and found no change that helps.`}
      </p>
      {found.broke.length > 0 ? (
        <>
          <p>
            {stay} To get further, switch off the mods below on the pack's page,
            or pick other versions of them, and check again.
          </p>
          <p>These mods showed up in the crashes:</p>
          <ul>
            {found.broke.map((mod) => (
              <li key={mod.title}>
                <b>{mod.title}</b>
                <span className="reason">{mod.reason}</span>
              </li>
            ))}
          </ul>
        </>
      ) : (
        <p>
          {!unclear && "The crash doesn't name a mod. "}
          {stay}
        </p>
      )}
      {found.details && (
        <details open={found.broke.length === 0}>
          <summary>What the game said</summary>
          <pre>{found.details}</pre>
        </details>
      )}
    </div>
  );
}

const verdicts = {
  works: { kind: "safe", text: "Works" },
  needs_a_look: { kind: "careful", text: "Needs a look" },
  left_out: { kind: "bad", text: "Left out" },
  not_needed: { kind: "safe", text: "Not needed" },
} as const;

/** Looks for community versions of the mods that have none, one mod at a time. */
function usePorts(pack: Pack, report: api.MoveReport) {
  /** By project. One that isn't in here yet is still being looked for. */
  const [found, setFound] = useState<Record<string, api.Port[]>>({});
  useEffect(() => {
    let wanted = true;
    async function look() {
      for (const { missing } of report.mods) {
        if (!wanted) return;
        if (!missing) continue;
        // Without an answer there is nothing to offer, and the rest still works.
        const ports = await api
          .findPorts(pack.id, report, missing)
          .catch(() => []);
        if (wanted) setFound((before) => ({ ...before, [missing]: ports }));
      }
    }
    setFound({});
    void look();
    return () => {
      wanted = false;
    };
  }, [report]);
  return found;
}

function Mods(props: {
  mods: api.MovedMod[];
  ports?: Record<string, api.Port[]>;
  onPort?: (missing: string, port: string) => void;
}) {
  const { mods, ports, onPort } = props;
  if (mods.length === 0) return null;
  return (
    <ul>
      {mods.map((m, i) => (
        <li key={i}>
          <Icon url={m.icon_url} title={m.title} />
          <div className="what">
            <strong>{m.title}</strong>
            {m.to !== null && (
              <span>
                {m.from === m.to
                  ? "Same file"
                  : m.from
                    ? `${m.from} to ${m.to}`
                    : m.to}
              </span>
            )}
            {m.reasons.map((reason) => (
              <span className="reason" key={reason}>
                {reason}
              </span>
            ))}
          </div>
          <Status {...verdicts[m.fate]} />
          {m.missing && ports && (
            <div className="ports">
              {!ports[m.missing] && (
                <span>Looking for a community version…</span>
              )}
              {!!ports[m.missing]?.length && (
                <PortWarning original={m.title} ports={ports[m.missing]!} />
              )}
              {ports[m.missing]?.map((port) => (
                <div key={port.id}>
                  <Icon url={port.icon_url} title={port.title} />
                  <div className="what">
                    <strong>{port.title}</strong>
                    <span>
                      Community version by {port.author} ·{" "}
                      {count.format(port.downloads)} downloads
                    </span>
                  </div>
                  <button onClick={() => onPort?.(m.missing!, port.id)}>
                    Use this
                  </button>
                </div>
              ))}
            </div>
          )}
        </li>
      ))}
    </ul>
  );
}
