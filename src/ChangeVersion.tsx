import { type FormEvent, useEffect, useRef, useState } from "react";
import type { ExpectPack, Notice } from "./App";
import { type Loader, loaderNames, type Pack } from "./api";
import { loaderChoices } from "./useLoaders";
import { downloads, useJob, waitingFor } from "./downloads/downloads";
import { Glyph } from "./icons";
import { LoaderVersion, useLoaderVersion } from "./LoaderVersion";
import { MinecraftVersion } from "./MinecraftVersion";
import * as api from "./moveApi";
import { Dialog, Icon, Problem, Progress, Status } from "./ui";
import "./changeVersion.css";

const mods = (n: number) => (n === 1 ? "1 mod" : `${n} mods`);
const name = (target: api.Target) => `${loaderNames[target.loader]} ${target.minecraft}`;
/** Also says which loader version, when nothing else changes. */
const changed = (pack: Pack, report: api.MoveReport) =>
  report.minecraft === pack.minecraft && report.loader === pack.loader
    ? `${name(report)} with loader ${report.loader_version}`
    : name(report);

const KEY = "change version";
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

/** What the ⋯ menu of a pack can change: Minecraft, or only the mod loader. */
export type VersionChange = "minecraft" | "loader";

/** The entries of a pack's ⋯ menu that open a `ChangeDialog`. */
export function VersionChoices(props: {
  pack: Pack;
  menu: string;
  onPick: (change: VersionChange) => void;
}) {
  const choice = (change: VersionChange) => ({
    popoverTarget: props.menu,
    popoverTargetAction: "hide" as const,
    onClick: () => props.onPick(change),
  });
  return (
    <>
      <button {...choice("minecraft")}>
        <Glyph name="swap" />
        Change Minecraft version
      </button>
      {props.pack.loader !== "vanilla" && (
        <button {...choice("loader")}>
          <Glyph name="lift" />
          Change {loaderNames[props.pack.loader]} version
        </button>
      )}
    </>
  );
}

/** `only` leaves Minecraft and the kind of loader as they are. */
export function ChangeDialog(
  props: Props & { only?: VersionChange; onClose: () => void },
) {
  const { pack, onClose } = props;
  const onlyLoader = props.only === "loader";
  const [minecraft, setMinecraft] = useState(pack.minecraft);
  const [loader, setLoader] = useState<Loader>(pack.loader);
  const unchanged = minecraft === pack.minecraft && loader === pack.loader;
  const now = unchanged ? pack.loader_version : "";
  const [loaderVersion, setLoaderVersion] = useLoaderVersion(minecraft, loader, now);
  const [report, setReport] = useState<api.MoveReport | null>(null);
  const job = useJob(KEY, pack.id);
  const [error, setError] = useState("");

  // The answer is only of use in this window.
  const checking = useRef(0);
  useEffect(() => () => downloads.cancel(checking.current), []);

  function check(event: FormEvent) {
    event.preventDefault();
    setError("");
    checking.current = downloads.run({
      label: CHECKING,
      pack,
      check: true,
      hide: "after",
      key: KEY,
      work: (onStep) => api.checkMove(
          pack.id,
          { minecraft, loader, loaderVersion: loaderVersion || undefined },
          onStep,
        ),
      done: setReport,
      failed: (e) => setError(String(e)),
    });
  }

  function change(target: api.MoveReport) {
    downloads.run({
      label: `Changing to ${changed(pack, target)}`,
      pack,
      work: (onStep) => api.movePack(pack.id, target, onStep),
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

  function copy(target: api.Target, title: string, worlds: boolean) {
    const arrived = props.expectPack();
    downloads.run({
      label: `Making ${title}`,
      pack,
      work: (onStep) => api.moveCopy(pack.id, target, title, worlds, onStep),
      done: (made) =>
        arrived(made, { text: `${made.name} was made. ${pack.name} is still the same.` }),
    });
    onClose();
  }

  const same = unchanged && (loader === "vanilla" || loaderVersion === pack.loader_version);
  return (
    <Dialog
      title={
        report
          ? `${pack.name} on ${changed(pack, report)}`
          : onlyLoader
            ? `Change ${loaderNames[pack.loader]} version`
            : "Change version"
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
          <div className="buttons">
            <button onClick={onClose}>Cancel</button>
          </div>
        </>
      ) : report ? (
        <Report
          pack={pack}
          report={report}
          onBack={() => setReport(null)}
          onChange={change}
          onCopy={copy}
        />
      ) : (
        <form onSubmit={check}>
          {!onlyLoader && (
            <>
              <MinecraftVersion
                value={minecraft}
                current={pack.minecraft}
                autoFocus
                onChange={setMinecraft}
                onError={(e) => setError(String(e))}
              />
              <fieldset>
                <legend>Mod loader</legend>
                <div className="choices">
                  {loaderChoices.map((c) => (
                    <label key={c.loader} className="choice">
                      <input
                        type="radio"
                        name="loader"
                        checked={loader === c.loader}
                        onChange={() => setLoader(c.loader)}
                      />
                      <strong>{loaderNames[c.loader]}</strong>
                      <span>{c.hint}</span>
                    </label>
                  ))}
                </div>
              </fieldset>
            </>
          )}
          <LoaderVersion
            minecraft={minecraft}
            loader={loader}
            value={loaderVersion}
            current={unchanged ? pack.loader_version : undefined}
            onChange={setLoaderVersion}
          />
          <p>You first see which mods work on it. Nothing changes yet.</p>
          <div className="buttons">
            <button type="button" onClick={onClose}>
              Cancel
            </button>
            <button className="primary" disabled={same}>
              Check mods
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
  onBack: () => void;
  onChange: (target: api.MoveReport) => void;
  onCopy: (target: api.Target, name: string, worlds: boolean) => void;
}) {
  const { pack, report } = props;
  const hasWorlds = report.worlds.length > 0;
  const [title, setTitle] = useState(`${pack.name} ${report.minecraft}`.slice(0, 80));
  const [worlds, setWorlds] = useState(hasWorlds && !report.older);
  const [step, setStep] = useState<"look" | "copy" | "change">("look");

  const of = (fate: api.MovedMod["fate"]) => report.mods.filter((m) => m.fate === fate);
  const [out, look, works] = [of("left_out"), of("needs_a_look"), of("works")];
  const total = out.length + look.length + works.length;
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
          props.onCopy(report, title, worlds);
        }}
      >
        <label>
          Name of the copy
          <input value={title} onChange={(e) => setTitle(e.target.value)} maxLength={80} autoFocus />
        </label>
        {hasWorlds && (
          <label className="with-worlds">
            <input type="checkbox" checked={worlds} onChange={(e) => setWorlds(e.target.checked)} />
            <span>Copy the worlds too</span>
          </label>
        )}
        {worlds && older && (
          <p className="world-warning">
            Minecraft {report.minecraft} is older, so the copied worlds can break or not open.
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
            Minecraft {report.minecraft} is older than {pack.minecraft}. Your worlds can break or not
            open in it. Making a copy is safer.
          </p>
        )}
        {lost && <p>{lost}</p>}
        <p>
          Packyard backs up the pack{hasWorlds && " and its worlds"} first, so you can go back.
        </p>
        <div className="buttons">
          <button onClick={() => setStep("look")}>Back</button>
          <button className={older ? "danger" : "primary"} onClick={() => props.onChange(report)}>
            Change {pack.name}
          </button>
        </div>
      </>
    );
  }

  return (
    <>
      <p className="verdict">
        {total === 0
          ? "This pack has no mods to check."
          : out.length === 0
            ? `${total === 1 ? "The mod comes" : `All ${total} mods come`} along.`
            : `${staying} of ${mods(total)} ${staying === 1 ? "comes" : "come"} along.`}
        {report.also_adds.length > 0 && ` They also need ${report.also_adds.join(", ")}.`}
      </p>
      {older && (
        <p className="world-warning">
          Minecraft {report.minecraft} is older than {pack.minecraft}. Worlds can break when they
          move to an older version.
        </p>
      )}
      <div className="fates">
        <Mods mods={out} />
        <Mods mods={look} />
        {works.length > 0 && (
          <details open={out.length + look.length === 0}>
            <summary>{mods(works.length)} without problems</summary>
            <Mods mods={works} />
          </details>
        )}
      </div>
      <div className="buttons">
        <button className="quiet" onClick={props.onBack}>
          Back
        </button>
        <button onClick={() => setStep("change")}>Change this pack</button>
        <button className="primary" onClick={() => setStep("copy")}>
          Make a copy
        </button>
      </div>
    </>
  );
}

const verdicts = {
  works: { kind: "safe", text: "Works" },
  needs_a_look: { kind: "careful", text: "Needs a look" },
  left_out: { kind: "bad", text: "Left out" },
  not_needed: { kind: "safe", text: "Not needed" },
} as const;

function Mods({ mods }: { mods: api.MovedMod[] }) {
  if (mods.length === 0) return null;
  return (
    <ul>
      {mods.map((m, i) => (
        <li key={i}>
          <Icon url={m.icon_url} title={m.title} />
          <div className="what">
            <strong>{m.title}</strong>
            {m.to !== null && (
              <span>{m.from === m.to ? "Same file" : m.from ? `${m.from} to ${m.to}` : m.to}</span>
            )}
            {m.reasons.map((reason) => (
              <span className="reason" key={reason}>
                {reason}
              </span>
            ))}
          </div>
          <Status {...verdicts[m.fate]} />
        </li>
      ))}
    </ul>
  );
}
