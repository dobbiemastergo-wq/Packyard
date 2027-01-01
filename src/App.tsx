import { lazy, Suspense, useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { Broken } from "./Broken";
import { noteError } from "./noteError";
import { AccountButton } from "./accounts/AccountButton";
import { noLauncher } from "./accounts/noLauncher";
import * as api from "./api";
import { AppUpdate } from "./AppUpdate";
import { CreatePack } from "./CreatePack";
import { CloseQuestion } from "./downloads/CloseQuestion";
import { Downloads } from "./downloads/DownloadList";
import { followInstallLink, type InstallLink } from "./desktopApi";
import { downloads, useJobs } from "./downloads/downloads";
import { isActive } from "./downloads/queue";
import { loadFavourites } from "./favourites/favourites";
import { FindPacks, type FindStart } from "./FindPacks";
import { NewsPage } from "./news/NewsPage";
import { useReleases } from "./news/versions";
import { backUpAfter, catchUp } from "./history/afterPlaying";
import { Logo } from "./icons";
import { Library } from "./Library";
import type { Viewing } from "./modPage/ModPage";
import { PackPage } from "./PackPage";
import { OpenedFile } from "./OpenedFile";
import { importedNotice, importPack } from "./packFilesApi";
import { PacksAway } from "./PacksAway";
import { type Place, QuickSearch } from "./quick/QuickSearch";
import { onGamesEnded } from "./playing";
import { SharingQuestion } from "./settings/SharedSettings";
import { shareSettings } from "./settings/sharingApi";
import { ToSetting } from "./settings/controls";
import { packsFolder } from "./settings/packsFolderApi";
import { SettingsPage, type SettingsTab } from "./settings/SettingsPage";
import { ScreenshotsPage } from "./storage/ScreenshotsPage";
import { StoragePage } from "./storage/StoragePage";
import { ToolsPage } from "./tools/ToolsPage";
import { TrialQuestion, useTrials } from "./trying/Trials";
import { UseCode } from "./UseCode";
import { Problem } from "./ui";
import { useOpened } from "./useOpened";
import { useWelcome, Welcome } from "./welcome/Welcome";

// The 3D parts are large, so they load when someone opens this page.
const SkinsPage = lazy(() => import("./skins/SkinsPage"));

export interface Notice {
  text: string;
  bad?: boolean;
  /** Keep it on screen until it is closed. Problems always stay. */
  stay?: boolean;
  action?: { text: string; run: () => void };
}

/** See `expectPack` in the app. */
export type ExpectPack = () => (pack: api.Pack, notice: Notice) => Promise<void>;

/** A pack, or one world in it by the name of its folder. */
export interface ToPlay {
  id: string;
  world: string | null;
}

type Page = "packs" | "skins" | "screenshots" | "tools" | "news" | "settings" | "storage";

export function App() {
  const [packs, setPacks] = useState<api.Pack[] | null>(null);
  /** The folder with the packs, if it isn't there now. */
  const [away, setAway] = useState<string | null>(null);
  const [openId, setOpenId] = useState<string | null>(null);
  const [page, setPage] = useState<Page>("packs");
  const [finding, setFinding] = useState<FindStart | null>(null);
  /** Goes up with every search, so that each starts anew. */
  const [finds, setFinds] = useState(0);
  const [settingsTab, setSettingsTab] = useState<SettingsTab>("minecraft");
  const [creating, setCreating] = useState(false);
  const [usingCode, setUsingCode] = useState(false);
  const [notice, setNotice] = useState<Notice | null>(null);

  /** A mod that the quick search found, until the page of its pack shows it. */
  const [toVisit, setToVisit] = useState<Viewing | null>(null);
  /** The title of a setting that the quick search found, until a page shows it. */
  const [toSetting, setToSetting] = useState<string | null>(null);
  /** What a shortcut wants to play, until its page starts it. */
  const [toPlay, setToPlay] = useState<ToPlay | null>(null);
  const [shortcuts, setShortcuts] = useState(0);
  const [toolsHome, setToolsHome] = useState(0);
  const [files, setFiles] = useState<string[]>([]);

  const fail = useCallback((error: unknown) => {
    noteError(error);
    const text = String(error);
    const offer = noLauncher(text, {
      notice: setNotice,
      setting: () => showAppSetting("minecraft", "Minecraft Launcher"),
    });
    setNotice(offer ?? { text, bad: true });
  }, []);

  const reload = useCallback(async () => {
    try {
      const list = await api.listPacks();
      setPacks((all) =>
        list.packs.map((pack) => api.keepFiles(all?.find((p) => p.id === pack.id), pack)),
      );
      setAway(null);
      if (list.unreadable.length) {
        fail(
          `${list.unreadable.length} pack(s) couldn't be read and aren't shown. Their files are still on your PC.`,
        );
      }
    } catch (error) {
      const place = await packsFolder().catch(() => null);
      setAway(place?.away ? place.folder : null);
      setPacks([]);
      if (!place?.away) fail(error);
    }
  }, [fail]);

  useEffect(() => {
    void reload();
  }, [reload]);

  useEffect(() => {
    downloads.onFailure = fail;
    loadFavourites().catch(fail);
  }, [fail]);

  const known = useRef(packs);
  known.current = packs;
  useEffect(
    () =>
      onGamesEnded((ids) => {
        // What was changed in that game goes to the other packs.
        shareSettings().catch(() => {});
        for (const pack of known.current?.filter((p) => ids.includes(p.id)) ?? []) {
          backUpAfter(pack);
        }
      }),
    [],
  );
  // Once, as soon as the packs are there.
  const looked = useRef(false);
  useEffect(() => {
    if (!packs || looked.current) return;
    looked.current = true;
    // Games that ended while Packyard was closed.
    shareSettings().catch(() => {});
    catchUp(packs).catch(fail);
  }, [packs, fail]);

  // Counts what the player does, to know if they are only waiting.
  const actions = useRef(0);
  useEffect(() => {
    const count = () => void actions.current++;
    const events = ["pointerdown", "keydown"] as const;
    for (const event of events) window.addEventListener(event, count, true);
    return () => {
      for (const event of events) window.removeEventListener(event, count, true);
    };
  }, []);

  /**
   * Called when work starts that makes a new pack. Returns what to do with that
   * pack: open it if the player only waited, or else just say that it's there.
   */
  const expectPack = useCallback(() => {
    const before = actions.current;
    return async (pack: api.Pack, notice: Notice) => {
      await reload();
      const show = () => {
        setPage("packs");
        setFinding(null);
        setOpenId(pack.id);
      };
      const more = downloads.jobs.filter((job) => isActive(job) && !job.task.pack).length > 1;
      if (actions.current === before && !more) {
        show();
        setNotice(notice);
      } else {
        setNotice({ ...notice, action: { text: `Open ${pack.name}`, run: show } });
      }
    };
  }, [reload]);

  // Good news goes away by itself.
  useEffect(() => {
    if (!notice || notice.bad || notice.stay) return;
    const timer = setTimeout(() => setNotice(null), 6000);
    return () => clearTimeout(timer);
  }, [notice]);

  const update = useCallback(
    (pack: api.Pack) =>
      setPacks((all) => all?.map((p) => (p.id === pack.id ? api.keepFiles(p, pack) : p)) ?? null),
    [],
  );

  async function deleted(pack: api.Pack) {
    // Right away, because the library asks about every pack in the list.
    setPacks((all) => all?.filter((p) => p.id !== pack.id) ?? null);
    setOpenId(null);
    await reload();
    setNotice({ text: `${pack.name} was moved to the Recycle Bin` });
  }

  function chooseImport() {
    const arrived = expectPack();
    downloads.run({
      label: "Importing a pack",
      // There is nothing to show while the player still chooses a file.
      hide: "until step",
      work: importPack,
      done: (imported) => imported && arrived(imported.pack, importedNotice(imported)),
    });
  }

  function go(to: Page) {
    setPage(to);
    setOpenId(null);
    setFinding(null);
    setToSetting(null);
  }

  function openPack(id: string) {
    go("packs");
    setOpenId(id);
  }

  function playPack(wanted: ToPlay) {
    openPack(wanted.id);
    setToPlay(wanted);
    setShortcuts((count) => count + 1);
  }

  function findPacks(start: FindStart) {
    go("packs");
    setFinding(start);
    setFinds((count) => count + 1);
  }

  function visit(pack: string, page: Viewing) {
    openPack(pack);
    setToVisit(page);
  }

  function showPackSetting(pack: string, title: string) {
    openPack(pack);
    setToSetting(title);
  }

  function showAppSetting(tab: SettingsTab, title: string) {
    go("settings");
    setSettingsTab(tab);
    setToSetting(title);
  }

  async function followLink(link: InstallLink) {
    try {
      const page = await followInstallLink(link);
      if (page) findPacks({ page });
      else fail("Packyard can't install this from Modrinth. It may be gone, or only for servers.");
    } catch (error) {
      fail(error);
    }
  }

  // The buttons along the top. An error belongs to what was on screen, so it doesn't
  // come along, and pressing the page you are on goes back to where it starts.
  function browse(to: Page) {
    setNotice((now) => (now?.bad ? null : now));
    if (to === "tools" && page === "tools") setToolsHome((n) => n + 1);
    go(to);
  }

  const places: Place[] = [
    { title: "Packs", also: "library home", icon: "folder", go: () => go("packs") },
    { title: "New pack", also: "create make", icon: "plus", go: () => setCreating(true) },
    { title: "Find packs", also: "modpacks modrinth", icon: "search", go: () => findPacks({}) },
    { title: "Import a pack", also: "file zip mrpack packyard curseforge", icon: "import", go: chooseImport },
    { title: "Use a code", also: "share friend", icon: "share", go: () => setUsingCode(true) },
    { title: "Skins", icon: "player", go: () => go("skins") },
    { title: "News", also: "minecraft version update", icon: "copy", go: () => go("news") },
    { title: "Screenshots", also: "pictures", icon: "copy", go: () => go("screenshots") },
    { title: "Tools", also: "recipe craft crafting seed map biomes structures slime chunks circles domes nether portals ore mining height diamond y level enchantment anvil banner shield pattern loom commands give summon schematic litematic material list map art world map", icon: "search", go: () => browse("tools") },
    { title: "Settings", also: "options", icon: "filter", go: () => go("settings") },
    { title: "Storage", also: "space backups clean", icon: "folder", go: () => go("storage") },
  ];

  // A page starts at its top. The ones with packs see to that themselves.
  useLayoutEffect(() => {
    if (page !== "packs") window.scrollTo(0, 0);
  }, [page]);

  const trials = useTrials(packs, fail);
  const releases = useReleases();
  const welcome = useWelcome(packs && packs.length);
  const installing = useJobs().some(isActive);
  useOpened((opened) => {
    if (opened.kind === "play") {
      playPack(opened);
    } else if (opened.kind === "link") {
      void followLink(opened.link);
    } else {
      setFiles((all) => (all.includes(opened.path) ? all : [...all, opened.path]));
    }
  });

  useEffect(() => {
    if (!packs || !toPlay || packs.some((p) => p.id === toPlay.id)) return;
    setToPlay(null);
    fail("That pack isn't on this PC any more. You can delete its shortcut.");
  }, [packs, toPlay, fail]);

  const open = packs?.find((p) => p.id === openId);

  return (
    <>
      <header className="bar">
        <button className="brand" aria-label="Packyard" onClick={() => browse("packs")}>
          <Logo />
          <span className="wide">Packyard</span>
        </button>
        <nav className="tabs">
          <button aria-pressed={page === "packs"} onClick={() => browse("packs")}>
            Packs
          </button>
          <button aria-pressed={page === "skins"} onClick={() => browse("skins")}>
            Skins
          </button>
          <button aria-pressed={page === "news"} onClick={() => browse("news")}>
            News{releases.fresh && <span className="new-dot" aria-label="new Minecraft version" />}
          </button>
          <button aria-pressed={page === "screenshots"} onClick={() => browse("screenshots")}>
            Screenshots
          </button>
          <button aria-pressed={page === "tools"} onClick={() => browse("tools")}>
            Tools
          </button>
          <button
            aria-pressed={page === "settings" || page === "storage"}
            onClick={() => browse("settings")}
          >
            Settings
          </button>
        </nav>
        <QuickSearch
          packs={packs ?? []}
          open={page === "packs" ? open : undefined}
          places={places}
          onOpen={openPack}
          onPlay={(id) => playPack({ id, world: null })}
          onVisit={visit}
          onPackSetting={showPackSetting}
          onAppSetting={showAppSetting}
          onFindPacks={findPacks}
        />
        <AppUpdate onError={fail} />
        <Downloads
          packs={packs ?? []}
          onOpen={openPack}
        />
        <AccountButton onError={fail} />
      </header>
      <main key={page}>
        <Broken page={`${page} ${openId} ${!!finding}`}>
        {page === "skins" ? (
          <Suspense>
            <SkinsPage onNotice={setNotice} onError={fail} />
          </Suspense>
        ) : page === "news" ? (
          <NewsPage
            packs={packs ?? []}
            versions={releases.versions}
            onSeen={releases.seen}
            onOpenPack={openPack}
            onError={fail}
          />
        ) : page === "tools" ? (
          <ToolsPage home={toolsHome} packs={packs ?? []} onError={fail} />
        ) : page === "screenshots" ? (
          <ScreenshotsPage packs={packs ?? []} onNotice={setNotice} onError={fail} />
        ) : page === "storage" ? (
          <StoragePage onBack={() => go("settings")} onNotice={setNotice} onError={fail} />
        ) : page === "settings" ? (
          <ToSetting value={toSetting ? { title: toSetting, onShown: () => setToSetting(null) } : null}>
            <SettingsPage
              tab={settingsTab}
              onTab={setSettingsTab}
              onStorage={() => go("storage")}
              onMoved={async (text) => {
                await reload();
                setNotice({ text });
              }}
              onError={fail}
            />
          </ToSetting>
        ) : open ? (
          <PackPage
            key={`${open.id} ${shortcuts}`}
            pack={open}
            trials={trials}
            play={toPlay?.id === open.id ? toPlay : null}
            onPlay={() => setToPlay(null)}
            visit={toVisit}
            onVisited={() => setToVisit(null)}
            toSetting={toSetting}
            onToSetting={() => setToSetting(null)}
            onChange={update}
            onBack={() => setOpenId(null)}
            onDeleted={() => void deleted(open)}
            onFindPacks={findPacks}
            expectPack={expectPack}
            onNotice={setNotice}
            onError={fail}
          />
        ) : finding ? (
          <FindPacks
            key={finds}
            start={finding}
            packs={packs ?? []}
            onBack={() => setFinding(null)}
            onOpenPack={openPack}
            onVisit={visit}
            expectPack={expectPack}
            onError={fail}
          />
        ) : away ? (
          <PacksAway
            folder={away}
            onRetry={() => void reload()}
            onSettings={() => {
              setSettingsTab("general");
              go("settings");
            }}
          />
        ) : welcome.offered ? (
          <Welcome {...welcome.offered} expectPack={expectPack} onDone={welcome.done} />
        ) : (
          packs &&
          !welcome.looking && (
            <Library
              packs={packs}
              onOpen={setOpenId}
              onCreate={() => setCreating(true)}
              onFind={() => setFinding({})}
              onUseCode={() => setUsingCode(true)}
              onImport={chooseImport}
              onCopied={async (pack) => {
                await reload();
                setNotice({ text: `${pack.name} was made` });
              }}
              onDeleted={(pack) => void deleted(pack)}
              onChange={update}
              onNotice={setNotice}
              onError={fail}
              expectPack={expectPack}
            />
          )
        )}
        </Broken>
      </main>
      <CloseQuestion />
      {creating && (
        <CreatePack
          onClose={() => setCreating(false)}
          expectPack={expectPack}
          onCreated={async (pack) => {
            setCreating(false);
            await reload();
            setOpenId(pack.id);
          }}
        />
      )}
      {usingCode && (
        <UseCode onClose={() => setUsingCode(false)} expectPack={expectPack} />
      )}
      {/* Where an import ends, which is often the page of the last pack. */}
      {packs && page === "packs" && !finding && !welcome.offered && !installing && files.length === 0 && (
        <SharingQuestion packs={packs} onError={fail} />
      )}
      {packs && (
        <TrialQuestion
          packs={packs}
          trials={trials}
          onChange={update}
          onNotice={setNotice}
          onError={fail}
        />
      )}
      {files[0] && (
        <OpenedFile
          key={files[0]}
          path={files[0]}
          onClose={() => setFiles((all) => all.slice(1))}
          expectPack={expectPack}
        />
      )}
      {notice && (
        <div className={`notice ${notice.bad ? "bad" : ""}`} role={notice.bad ? "alert" : "status"}>
          <span>
            <Problem text={notice.text} />
          </span>
          {notice.action && (
            <button
              onClick={() => {
                setNotice(null);
                notice.action?.run();
              }}
            >
              {notice.action.text}
            </button>
          )}
          <button className="quiet" onClick={() => setNotice(null)}>
            Close
          </button>
        </div>
      )}
    </>
  );
}
