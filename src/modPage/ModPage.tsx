import { useEffect, useRef, useState } from "react";
import type { Notice } from "../App";
import { loaderNames, type Pack, type PackFile } from "../api";
import { isOn, type Kind, kinds } from "../contentApi";
import { downloads, useJob, waitingFor } from "../downloads/downloads";
import { Results } from "../FindMods";
import { Heart } from "../favourites/Heart";
import { Glyph } from "../icons";
import { Dialog, Icon, RowProgress, Status } from "../ui";
import type { Update } from "../updateApi";
import { useAddContent } from "../useAddContent";
import * as api from "./api";
import { Dependencies } from "./Dependencies";
import "./modPage.css";
import { PageFacts, PageNumbers } from "./PageFacts";
import { Gallery } from "./Gallery";
import { type Destination, followLink } from "./pages";
import { RichText } from "./RichText";
import { Versions } from "./Versions";

/** What is known about a project before its page has loaded. */
export interface Viewing {
  project: string;
  kind: Kind;
  title: string;
  icon_url: string | null;
  /** The tab that was open, when going back to it. */
  tab?: Tab;
  /** Add it to the pack right away. */
  add?: boolean;
}

export type Tab = "about" | "pictures" | "dependencies" | "addons" | "versions";

/** Everything Modrinth has about one mod, resource pack or shader, for one pack. */
export function ModPage(props: {
  pack: Pack;
  viewing: Viewing;
  onChange: (pack: Pack) => void;
  /** Asks before it removes the file. */
  onRemove: (file: PackFile) => void;
  /** Where the button to go back leads. */
  back: string;
  onBack: () => void;
  /** Opens the page of another project or a maker, and remembers the tab of this one. */
  onGo: (to: Destination, tab: Tab) => void;
  onNotice: (notice: Notice) => void;
  onError: (error: unknown) => void;
}) {
  const { pack, viewing, onError } = props;
  const { project, kind } = viewing;
  const { minecraft, loader } = pack;
  const [page, setPage] = useState<api.ProjectPage | null>(null);
  const [versions, setVersions] = useState<api.VersionChoice[] | null>(null);
  const [tab, setTab] = useState<Tab>(viewing.tab ?? "about");
  const [saving, setSaving] = useState(false);
  const [chosen, setChosen] = useState<string | null>(null);
  const [asking, setAsking] = useState<{ update: Update; file: PackFile } | null>(null);
  const { adding, start, question } = useAddContent({ ...props, kind });
  const { busy: isAdding, job: addJob } = adding(project);
  const changeKey = `version ${project}`;
  const changeJob = useJob(changeKey, pack.id);
  const job = addJob ?? changeJob;

  const file = pack.files.find((f) => f.project_id === project);

  // Its answer is a question on this page.
  const checking = useRef(0);
  useEffect(() => () => downloads.cancel(checking.current), []);

  useEffect(() => {
    let current = true;
    api.projectPage(project).then(
      (found) => current && setPage(found),
      (error) => current && onError(error),
    );
    api.versionChoices(project, kind, minecraft, loader).then(
      (found) => current && setVersions(found),
      (error) => current && onError(error),
    );
    return () => {
      current = false;
    };
  }, [project, kind, minecraft, loader, onError]);

  // Another page asked for it, and the player may also come back here later.
  const added = useRef(false);
  useEffect(() => {
    if (!viewing.add || added.current || file) return;
    added.current = true;
    void start({ project_id: project, title: viewing.title, icon_url: viewing.icon_url });
  }, []);

  const title = page?.title ?? viewing.title;
  const working = saving || isAdding || changeJob !== null;
  const pictures = page?.gallery ?? [];

  function choose(version: api.VersionChoice) {
    setChosen(version.id);
    const icon_url = viewing.icon_url;
    if (!file) return void start({ project_id: project, title, icon_url, version: version.id });
    checking.current = downloads.run({
      label: `Checking ${title} ${version.version_number}`,
      pack,
      check: true,
      hide: "after",
      key: changeKey,
      work: (onStep) => api.checkVersion(pack.id, file.path, version.id, onStep),
      done: (update) => {
        if (update.risk === "safe") apply(update, file);
        else setAsking({ update, file });
      },
    });
  }

  function apply(update: Update, file: PackFile) {
    downloads.run({
      label: `Changing ${title} to ${update.to}`,
      pack,
      icon: viewing.icon_url,
      key: changeKey,
      work: (onStep) => api.applyVersion(pack.id, file.path, onStep),
      done: ({ pack: changed }) => {
        props.onChange(changed);
        const isNewest = versions?.[0]?.version_number === update.to;
        const stay =
          isNewest || file.pinned ? "" : ` To stay on it, choose "Don't update this ${one(kind)}".`;
        props.onNotice({
          text: `${title} is now version ${update.to}. The pack was backed up first.${stay}`,
          stay: stay !== "",
        });
      },
    });
  }

  async function pin(file: PackFile) {
    setChosen(null);
    setSaving(true);
    try {
      props.onChange(await api.pinFile(pack.id, file.path, !file.pinned));
    } catch (error) {
      onError(error);
    } finally {
      setSaving(false);
    }
  }

  const go = (to: Destination) => props.onGo(to, tab);
  const openLink = (link: string) => void followLink(link, project, go).catch(onError);
  function visit({ id, kind, title, icon_url }: api.Related) {
    if (kind) go({ project: id, kind, title, icon_url });
    else openLink(`https://modrinth.com/project/${id}`);
  }

  const tabs: [Tab, string][] = [
    ["about", "Description"],
    ["dependencies", "Dependencies"],
    // Not for helper mods, which half of all mods need.
    ...(kind === "mod" && file && !file.automatic ? [["addons", "Add-ons"] as [Tab, string]] : []),
    ["versions", "Versions and changes"],
    // Last, because it is only known later whether there are any.
    ...(pictures.length ? [["pictures", `Pictures (${pictures.length})`] as [Tab, string]] : []),
  ];

  return (
    <div className="mod-page">
      <button className="quiet back" onClick={props.onBack}>
        <Glyph name="back" />
        {props.back}
      </button>
      <section className="mod-head">
        <Icon url={page?.icon_url ?? viewing.icon_url} title={title} />
        <div className="mod-about">
          <h1>{title}</h1>
          <p>{page?.description}</p>
          {/* In place of this line, so that nothing below it moves while it is busy. */}
          {job ? (
            <RowProgress label={waitingFor(job) ?? job.task.label} step={job.step} />
          ) : (
            <PageNumbers page={page} onGo={go} />
          )}
        </div>
        <div className="buttons">
          <Heart
            item={{ project_id: project, kind, title, icon_url: page?.icon_url ?? viewing.icon_url }}
            onError={onError}
          />
          {file ? (
            <button disabled={working} onClick={() => props.onRemove(file)}>
              Remove
            </button>
          ) : (
            <>
              {kind === "mod" && (
                <button
                  className="big"
                  disabled={working || versions?.length === 0}
                  onClick={() => {
                    setChosen(null);
                    void start({ project_id: project, title, icon_url: viewing.icon_url }, true);
                  }}
                >
                  Try it
                </button>
              )}
              <button
                className="primary big"
                disabled={working || versions?.length === 0}
                onClick={() => {
                  setChosen(null);
                  void start({ project_id: project, title, icon_url: viewing.icon_url });
                }}
              >
                <Glyph name="plus" />
                {isAdding ? "Adding…" : "Add to pack"}
              </button>
            </>
          )}
        </div>
        {file && (
          <div className="mod-in-pack">
            <span className="in-pack">
              <Glyph name="check" />
              {isOn(file) ? "In your pack" : "In your pack, switched off"}
              {file.version_number && `: ${file.version_number}`}
            </span>
            <label>
              Don't update this {one(kind)}
              <input
                type="checkbox"
                role="switch"
                checked={file.pinned ?? false}
                disabled={working}
                onChange={() => void pin(file)}
              />
            </label>
          </div>
        )}
      </section>

      <div className="tabs page-tabs">
        {tabs.map(([name, text]) => (
          <button key={name} aria-pressed={tab === name} onClick={() => setTab(name)}>
            {text}
          </button>
        ))}
      </div>

      {tab === "versions" ? (
        <Versions
          target={`Minecraft ${pack.minecraft}${kind === "mod" ? ` and ${loaderNames[pack.loader]}` : ""}`}
          versions={versions}
          current={file?.version_id ?? null}
          busy={working}
          installing={working ? chosen : null}
          onChoose={choose}
          source={page?.source_url}
          onLink={openLink}
        />
      ) : tab === "dependencies" ? (
        <Dependencies {...props} project={project} kind={kind} title={title} onOpen={visit} />
      ) : tab === "addons" && file ? (
        <Results
          {...props}
          kind="mod"
          addonTo={{ project, title }}
          onOpen={(page) => go(page)}
          onMaker={(maker) => go({ maker })}
        />
      ) : tab === "pictures" ? (
        <Gallery pictures={pictures} />
      ) : (
        <div className="mod-text">
          <section className="mod-panel">
            {page ? <RichText text={page.body} source={page.source_url} onLink={openLink} /> : <p>Loading…</p>}
          </section>
          <aside>
            {page && (
              <Facts page={page} kind={kind} pack={pack} versions={versions} onGo={go} onLink={openLink} />
            )}
          </aside>
        </div>
      )}

      {question}
      {asking && (
        <VersionQuestion
          title={title}
          update={asking.update}
          onClose={() => setAsking(null)}
          onInstall={() => {
            setAsking(null);
            apply(asking.update, asking.file);
          }}
        />
      )}
    </div>
  );
}

/** The column next to the description. */
function Facts(props: {
  page: api.ProjectPage;
  kind: Kind;
  pack: Pack;
  versions: api.VersionChoice[] | null;
  onGo: (to: Destination) => void;
  onLink: (link: string) => void;
}) {
  const { page, kind, pack, versions, onGo, onLink } = props;
  const target = `Minecraft ${pack.minecraft}${kind === "mod" ? ` on ${loaderNames[pack.loader]}` : ""}`;
  return (
    <>
      <h2>Your pack</h2>
      {versions && (
        <Status
          kind={versions.length ? "safe" : "bad"}
          text={`${versions.length ? "Works with" : "No version for"} ${target}`}
        />
      )}
      <PageFacts page={page} onGo={onGo} onLink={onLink} />
    </>
  );
}

const one = (kind: Kind) => kinds[kind].many.replace(/s$/, "");

/** Shown when the check of a chosen version found something. */
function VersionQuestion(props: {
  title: string;
  update: Update;
  onInstall: () => void;
  onClose: () => void;
}) {
  const { update } = props;
  const breaks = update.risk === "would_break";
  const name = `${props.title} ${update.to}`;
  return (
    <Dialog
      title={breaks ? `${name} would break your pack` : `Install ${name}?`}
      onClose={props.onClose}
    >
      <ul className="plain">
        {update.reasons.map((reason) => (
          <li key={reason}>{reason}</li>
        ))}
      </ul>
      <div className="buttons">
        <button onClick={props.onClose}>{breaks ? "Close" : "Cancel"}</button>
        {!breaks && (
          <button className="primary" onClick={props.onInstall}>
            Install anyway
          </button>
        )}
      </div>
    </Dialog>
  );
}
