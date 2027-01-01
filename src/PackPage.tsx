import { useCallback, useEffect, useId, useLayoutEffect, useRef, useState } from "react";
import type { ExpectPack, Notice, ToPlay } from "./App";
import * as api from "./api";
import { ChangeDialog, ChangeVersion, type VersionChange, VersionChoices } from "./ChangeVersion";
import { Cover } from "./Cover";
import { CrashReport, useCrash } from "./crash/Crash";
import { Speed } from "./speed/Speed";
import { CulpritSearch, StartSearch, useSearch } from "./culprit/FindCulprit";
import { ExportPack } from "./ExportPack";
import type { FindStart } from "./FindPacks";
import { DropFiles } from "./files/DropFiles";
import { useAddFiles, useByHand } from "./files/useFiles";
import { CollectionBanner, CollectionSection, useCollection } from "./favourites/CollectionNews";
import { FindMods } from "./FindMods";
import { HistoryPage, useFresh } from "./history/HistoryPage";
import { Glyph } from "./icons";
import { rememberPack } from "./lastPack";
import { DeletePack } from "./library/DeletePack";
import { MakeFaster } from "./MakeFaster";
import { MissingFiles } from "./MissingFiles";
import type { MakerRef } from "./modPage/api";
import { MakerPage } from "./modPage/MakerPage";
import { ModPage, type Tab, type Viewing } from "./modPage/ModPage";
import { type Destination, inPack, keyOf, titleOf } from "./modPage/pages";
import * as modSettingsApi from "./modSettings/api";
import { KeyClashes, unsettled } from "./modSettings/KeyClashes";
import { ModSettings } from "./modSettings/ModSettings";
import { PackContents } from "./PackContents";
import { PlayButton } from "./PlayButton";
import { useRepair } from "./repair/Repair";
import { PackServers } from "./servers/Servers";
import { ToSetting } from "./settings/controls";
import { PackSettings } from "./settings/PackSettings";
import { groupOf, type PackGroup } from "./settings/settingsList";
import { SharePack } from "./SharePack";
import { saveHelpFile } from "./packFilesApi";
import { PackSize, useStoredPack } from "./storage/Parts";
import { RemoveFile } from "./trying/RemoveFile";
import { PackTrials, type Trials } from "./trying/Trials";
import { GoBack, Updates, useUpdates } from "./Updates";
import { WholePack } from "./whole/WholePack";
import { useMaps } from "./worlds/useMaps";

export function PackPage(props: {
  pack: api.Pack;
  trials: Trials;
  /** Play it right away. */
  play: ToPlay | null;
  onPlay: () => void;
  /** Show the page of this mod right away. */
  visit: Viewing | null;
  onVisited: () => void;
  /** Show this setting right away, by its title. */
  toSetting: string | null;
  onToSetting: () => void;
  onChange: (pack: api.Pack) => void;
  onBack: () => void;
  onDeleted: () => void;
  onFindPacks: (start: FindStart) => void;
  expectPack: ExpectPack;
  onNotice: (notice: Notice) => void;
  onError: (error: unknown) => void;
}) {
  const { pack } = props;
  const [tab, setTab] = useState<
    "mods" | "find" | "updates" | "options" | "servers" | "history" | "settings"
  >(pack.files.length || pack.loader === "vanilla" ? "mods" : "find");
  const [removing, setRemoving] = useState<api.PackFile[] | null>(null);
  const removeOne = (file: api.PackFile) => setRemoving([file]);
  const [deleting, setDeleting] = useState(false);
  const [sharing, setSharing] = useState(false);
  const [change, setChange] = useState<VersionChange | null>(null);

  // Pages of mods lead to those of other mods and of makers, and going back leads to the one before.
  const [pages, setPages] = useState<(Viewing | { maker: MakerRef })[]>([]);
  const viewing = pages.at(-1);
  const scrolled = useRef(0);
  function open(page: Viewing | { maker: MakerRef }) {
    scrolled.current = window.scrollY;
    setPages([page]);
  }
  /** `tab` is the one to show when the player comes back to this page. */
  function go(to: Destination, tab?: Tab) {
    const page = "maker" in to ? to : inPack(to);
    if (!page) return props.onFindPacks({ page: to, from: pack });
    const here = viewing && !("maker" in viewing) ? { ...viewing, add: false, tab } : viewing;
    setPages([...pages.slice(0, -1), ...(here ? [here] : []), page]);
  }
  const { visit, onVisited } = props;
  useEffect(() => {
    if (!visit) return;
    open(visit);
    onVisited();
  }, [visit]);

  const [group, setGroup] = useState<PackGroup>("general");
  const [setting, setSetting] = useState<string | null>(null);
  const { toSetting, onToSetting } = props;
  useEffect(() => {
    if (!toSetting) return;
    setPages([]);
    setTab("settings");
    setGroup(groupOf(toSetting));
    setSetting(toSetting);
    onToSetting();
  }, [toSetting]);
  const before = pages.at(-2);
  const pageBefore = {
    back: before ? titleOf(before) : pack.name,
    onBack: () => setPages(pages.slice(0, -1)),
  };
  // A page starts at its top, and going back returns to the same place in the list.
  useLayoutEffect(() => {
    window.scrollTo(0, viewing ? 0 : scrolled.current);
  }, [viewing]);

  const loadKeys = useCallback(() => modSettingsApi.keys(pack.id), [pack.id]);
  const [readKeys] = useFresh(loadKeys, props.onError);
  const [keys, setKeys] = useState(readKeys);
  useEffect(() => setKeys(readKeys), [readKeys]);
  const clashes = unsettled(keys).length;

  const updates = useUpdates(props);
  const followed = useCollection(pack, props.onError);
  const adding = useAddFiles(props);
  const menu = useId();
  const stored = useStoredPack(pack, tab);
  /** Goes up when a map was added, so that the worlds are read again. */
  const [mapsAdded, setMapsAdded] = useState(0);
  const maps = useMaps({
    pack,
    onOthers: (files) => void adding.add(files),
    onAdded: () => {
      setMapsAdded((count) => count + 1);
      setTab("history");
    },
    onNotice: props.onNotice,
    onError: props.onError,
  });
  useByHand(props);
  const repair = useRepair(props);
  const searching = useSearch(pack.id, props.onError);
  const crashing = useCrash(pack, props.onError);
  const [startingSearch, setStartingSearch] = useState(false);
  /** Goes up when something else changes the settings, so that they are read again. */
  const [settings, setSettings] = useState(0);
  const { play, onPlay } = props;
  useEffect(() => {
    // A shortcut then only shows how far the search is.
    if (searching.search && play) onPlay();
  }, [searching.search, play, onPlay]);

  useEffect(() => rememberPack(pack.id), [pack.id]);

  // Part of the pack is set aside then, so there is nothing else to do with it.
  if (searching.search) {
    return <CulpritSearch {...props} search={searching.search} searching={searching} />;
  }
  return (
    // The rest is hidden behind a mod's page, not gone, so a search is still there afterwards.
    <div className={viewing ? "behind-page" : undefined}>
      {viewing &&
        ("maker" in viewing ? (
          <MakerPage
            key={`${pages.length} ${keyOf(viewing)}`}
            maker={viewing.maker}
            inPack={{ ...props, onRemove: removeOne }}
            {...pageBefore}
            onGo={go}
            onError={props.onError}
          />
        ) : (
          <ModPage
            key={`${pages.length} ${keyOf(viewing)}`}
            pack={pack}
            viewing={viewing}
            onChange={props.onChange}
            onRemove={removeOne}
            {...pageBefore}
            onGo={go}
            onNotice={props.onNotice}
            onError={props.onError}
          />
        ))}
      <button className="quiet back" onClick={props.onBack}>
        <Glyph name="back" />
        Your packs
      </button>
      <section className="feature small">
        <Cover id={pack.id} />
        <div className="feature-body">
          <div>
            <h1>{pack.name}</h1>
            <div className="pack-version">
              <p>
                Minecraft {pack.minecraft} · {api.loaderNames[pack.loader]} {pack.loader_version}
              </p>
              <ChangeVersion
                pack={pack}
                onChange={props.onChange}
                expectPack={props.expectPack}
                onNotice={props.onNotice}
              />
            </div>
            <PackSize stored={stored} />
          </div>
          <div className="buttons">
            <button className="big" onClick={() => setSharing(true)}>
              <Glyph name="share" />
              Share
            </button>
            <button className="pack-more" aria-label="More for this pack" popoverTarget={menu}>
              <Glyph name="more" />
            </button>
            <div className="pack-menu" id={menu} popover="auto">
              <VersionChoices pack={pack} menu={menu} onPick={setChange} />
              <ExportPack
                pack={pack}
                menu={menu}
                onNotice={props.onNotice}
                onError={props.onError}
              />
              <button
                popoverTarget={menu}
                popoverTargetAction="hide"
                title="Save the mod list, game log and settings in one file, to send to whoever is helping you"
                onClick={() =>
                  void saveHelpFile(pack.id).then(
                    (name) => name && props.onNotice({ text: `Saved ${name}. Send it to whoever is helping you.`, stay: true }),
                    props.onError,
                  )
                }
              >
                <Glyph name="import" />
                Save help file
              </button>
              <button
                className="delete"
                popoverTarget={menu}
                popoverTargetAction="hide"
                onClick={() => setDeleting(true)}
              >
                <Glyph name="bin" />
                Delete
              </button>
            </div>
            <PlayButton
              pack={pack}
              play={searching.search === null ? play : null}
              onPlay={onPlay}
              onNotice={props.onNotice}
              onError={props.onError}
            />
          </div>
        </div>
      </section>

      {change && (
        <ChangeDialog
          pack={pack}
          only={change}
          onChange={props.onChange}
          expectPack={props.expectPack}
          onNotice={props.onNotice}
          onClose={() => setChange(null)}
        />
      )}
      <CrashReport
        pack={pack}
        crashing={crashing}
        disabled={updates.busy !== undefined}
        onUndo={updates.setGoingBack}
        worked={updates.working !== null}
        onWorked={() => updates.setGoingToWorking(true)}
        onCheckUpdates={() => {
          setTab("updates");
          updates.check();
        }}
        onFindMod={() => setStartingSearch(true)}
        onAddMore={() => setTab("find")}
        onSettings={() => {
          setGroup("minecraft");
          setTab("settings");
        }}
        onMemory={() => setSettings(settings + 1)}
        onChange={props.onChange}
        onNotice={props.onNotice}
        onError={props.onError}
      />
      <PackTrials pack={pack} trials={props.trials} />
      <MissingFiles
        pack={pack}
        onChange={props.onChange}
        onNotice={props.onNotice}
        onError={props.onError}
      />

      {tab !== "updates" && (
        <CollectionBanner followed={followed} onShow={() => setTab("updates")} />
      )}

      <div className="tabs page-tabs">
        <button aria-pressed={tab === "mods"} onClick={() => setTab("mods")}>
          In this pack ({pack.files.length})
        </button>
        <button aria-pressed={tab === "find"} onClick={() => setTab("find")}>
          Add more
        </button>
        <button aria-pressed={tab === "updates"} onClick={() => setTab("updates")}>
          Updates{followed.offers.length > 0 && ` (${followed.offers.length} new)`}
        </button>
        <button aria-pressed={tab === "options"} onClick={() => setTab("options")}>
          Mod settings{clashes > 0 && ` (${clashes} key ${clashes === 1 ? "clash" : "clashes"})`}
        </button>
        <button aria-pressed={tab === "servers"} onClick={() => setTab("servers")}>
          Servers
        </button>
        <button aria-pressed={tab === "history"} onClick={() => setTab("history")}>
          Worlds and logs
        </button>
        <button aria-pressed={tab === "settings"} onClick={() => setTab("settings")}>
          Pack settings
        </button>
      </div>

      {tab === "settings" ? (
        <ToSetting value={setting ? { title: setting, onShown: () => setSetting(null) } : null}>
          <PackSettings
            key={settings}
            pack={pack}
            group={group}
            onGroup={setGroup}
            repair={repair}
            onRemove={removeOne}
            onDelete={() => setDeleting(true)}
            onChange={props.onChange}
            onError={props.onError}
          />
        </ToSetting>
      ) : tab === "options" ? (
        <>
          <KeyClashes pack={pack} keys={keys} onKeys={setKeys} />
          <ModSettings pack={pack} onError={props.onError} />
        </>
      ) : tab === "servers" ? (
        <PackServers pack={pack} onNotice={props.onNotice} onError={props.onError} />
      ) : tab === "history" ? (
        <HistoryPage
          key={mapsAdded}
          pack={pack}
          onAddMap={maps.choose}
          onChange={props.onChange}
          onNotice={props.onNotice}
          onError={props.onError}
        />
      ) : tab === "updates" ? (
        <>
          <WholePack
            pack={pack}
            disabled={updates.busy !== undefined}
            onChange={(changed) => {
              props.onChange(changed);
              void updates.refresh();
            }}
            onNotice={props.onNotice}
          />
          <CollectionSection {...props} followed={followed} />
          <Updates pack={pack} updates={updates} />
        </>
      ) : tab === "find" ? (
        <FindMods
          pack={pack}
          onChange={props.onChange}
          onRemove={removeOne}
          onOpen={open}
          onMaker={(maker) => open({ maker })}
          onNotice={props.onNotice}
          onError={props.onError}
        />
      ) : (
        <PackContents
          pack={pack}
          onChange={props.onChange}
          onRemove={removeOne}
          onRemoveMany={setRemoving}
          onFind={() => setTab("find")}
          onFindBroken={() => setStartingSearch(true)}
          tools={
            <button disabled={adding.busy} onClick={() => void adding.choose()}>
              <Glyph name="import" />
              {adding.busy ? "Adding…" : "Add files"}
            </button>
          }
          more={(menu) => (
            <>
              <Speed key={pack.id} pack={pack} menu={menu} />
              {pack.loader !== "vanilla" && (
                <MakeFaster
                  menu={menu}
                  pack={pack}
                  onChange={props.onChange}
                  onBackup={() => void updates.refresh()}
                  onNotice={props.onNotice}
                />
              )}
            </>
          )}
          onOpen={open}
          onNotice={props.onNotice}
          onError={props.onError}
        />
      )}

      <DropFiles pack={pack} onDrop={maps.drop} />
      {maps.question}
      {startingSearch && (
        <StartSearch
          pack={pack}
          searching={searching}
          onClose={() => setStartingSearch(false)}
        />
      )}
      <GoBack pack={pack} updates={updates} />
      {sharing && <SharePack pack={pack} onClose={() => setSharing(false)} />}
      {removing && (
        <RemoveFile
          pack={pack}
          files={removing}
          onChange={props.onChange}
          onNotice={props.onNotice}
          onError={props.onError}
          onClose={() => setRemoving(null)}
        />
      )}
      {deleting && (
        <DeletePack
          pack={pack}
          onDeleted={props.onDeleted}
          onError={props.onError}
          onClose={() => setDeleting(false)}
        />
      )}
    </div>
  );
}
