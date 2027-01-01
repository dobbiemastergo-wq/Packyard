import { useEffect, useMemo, useState } from "react";
import { Glyph } from "../icons";
import {
  type Dimension,
  type MapInfo,
  nearestBiome,
  nearestStructure,
  type Own,
  type Place,
  type Places,
  type Point,
  seedExplored,
  seedFromText,
  seedInfo,
  seedPlaces,
  sendWaypoints,
  seedSpawn,
  seedWorlds,
  type SeedWorld,
  type View,
} from "./api";
import { useGameIcons } from "./gameIcons";
import { Art } from "./Picture";
import { type Camera, CLOSEST, FURTHEST, SeedMapCanvas, type Size } from "./SeedMapCanvas";
import { type Route, RoutePanel } from "./RoutePanel";
import { FindSeed } from "./FindSeed";
import { canMakeWorlds, NewWorld } from "./NewWorld";
import { SpotPopup } from "./SpotPopup";
import { biomeColour, biomeName, hiddenAtFirst, prizes, prizeText, shownUpTo, structureNames, wayTo } from "./words";

const dimensions: [Dimension, string][] = [
  ["overworld", "Overworld"],
  ["nether", "Nether"],
  ["end", "End"],
];
const versions = ["26.4", "26.3", "26.2", "26.1", "1.21.11", "1.21.8", "1.21.4", "1.21.1", "1.20.6", "1.19.4", "1.18.2", "1.16.5", "1.12.2"];
const START: Camera = { x: 0, z: 0, zoom: 3 };

const remembered = (key: string, otherwise: string[]): string[] => {
  try {
    return JSON.parse(localStorage.getItem(key) ?? "null") ?? otherwise;
  } catch {
    return otherwise;
  }
};

/** The biomes and structures of a world, or of any seed. */
export function SeedMap(props: { onBack: () => void; onError: (error: unknown) => void }) {
  const [worlds, setWorlds] = useState<SeedWorld[]>();
  const [typing, setTyping] = useState(false);
  const [chosen, setChosen] = useState(0);
  const [typed, setTyped] = useState("");
  const [typedSeed, setTypedSeed] = useState<string | null>(null);
  const [version, setVersion] = useState(versions[0]);
  const [dimension, setDimension] = useState<Dimension>("overworld");
  const [finding, setFinding] = useState(false);
  const [making, setMaking] = useState(false);

  useEffect(() => {
    seedWorlds().then((all) => {
      setWorlds(all);
      if (!all.length) setTyping(true);
    }, props.onError);
  }, []);

  useEffect(() => {
    let old = false;
    seedFromText(typed).then((seed) => !old && setTypedSeed(seed), props.onError);
    return () => {
      old = true;
    };
  }, [typed]);

  const world = typing ? undefined : worlds?.[chosen];
  const seed = typing ? typedSeed : world?.seed;
  const minecraft = world?.minecraft ?? version;
  const view = useMemo<View | null>(
    () => (seed ? { minecraft, seed, dimension, large: world?.large ?? false } : null),
    [minecraft, seed, dimension, world?.large],
  );

  return (
    <main className="seed-map">
      <button className="quiet back" onClick={props.onBack}>
        <Glyph name="back" />
        Tools
      </button>
      <div className="seed-head">
        <h1>Seed map</h1>
        <div className="seed-box">
          <button aria-pressed={!typing} disabled={!worlds?.length} onClick={() => setTyping(false)}>
            A world of yours
          </button>
          <button aria-pressed={typing} onClick={() => setTyping(true)}>
            Type a seed
          </button>
        </div>
        {typing ? (
          <>
            <input aria-label="Seed" placeholder="Seed" value={typed} onChange={(e) => setTyped(e.target.value)} />
            <select aria-label="Minecraft version" value={version} onChange={(e) => setVersion(e.target.value)}>
              {versions.map((v) => (
                <option key={v}>{v}</option>
              ))}
            </select>
            <button onClick={() => setFinding(true)}>Find a seed</button>
          </>
        ) : (
          <select aria-label="World" value={chosen} onChange={(e) => setChosen(Number(e.target.value))}>
            {worlds?.map((w, i) => (
              <option key={`${w.pack_id} ${w.folder}`} value={i}>
                {w.pack_name} · {w.name}
              </option>
            ))}
          </select>
        )}
        {world && (
          <div className="seed-number">
            <span>Seed</span>
            <b>{world.seed}</b>
            <button
              className="quiet"
              title="Copy the seed"
              aria-label="Copy the seed"
              onClick={() => void navigator.clipboard.writeText(world.seed).catch(props.onError)}
            >
              <Glyph name="copy" />
            </button>
            <span className="seed-version">Minecraft {world.minecraft}</span>
          </div>
        )}
        {view && canMakeWorlds(view.minecraft) && <button onClick={() => setMaking(true)}>New world</button>}
      </div>
      {finding && (
        <FindSeed
          minecraft={version}
          onFound={(found) => {
            setTyped(found);
            setFinding(false);
          }}
          onClose={() => setFinding(false)}
          onError={props.onError}
        />
      )}
      {making && view && <NewWorld view={view} onClose={() => setMaking(false)} onError={props.onError} />}
      {view ? (
        <Explorer
          key={`${view.minecraft} ${view.seed} ${world?.folder ?? ""}`}
          view={view}
          world={world ? [world.pack_id, world.folder] : null}
          player={world?.player ?? null}
          onDimension={setDimension}
          onError={props.onError}
        />
      ) : (
        worlds && <p className="seed-hint">Type a seed to see its world.</p>
      )}
    </main>
  );
}

function Explorer(props: {
  view: View;
  world: Own;
  player: SeedWorld["player"];
  onDimension: (dimension: Dimension) => void;
  onError: (error: unknown) => void;
}) {
  const { view, player } = props;
  const icons = useGameIcons();
  const [info, setInfo] = useState<MapInfo | null>();
  const [camera, setCamera] = useState<Camera>(
    player?.dimension === view.dimension ? { ...START, x: player.x, z: player.z } : START,
  );
  const [size, setSize] = useState<Size>({ width: 0, height: 0 });
  const [hidden, setHidden] = useState(() => remembered("seed-map-hidden", hiddenAtFirst));
  const visitedKey = `seed-map-visited ${view.seed}`;
  const [visited, setVisited] = useState(() => remembered(visitedKey, []));
  const [panel, setPanel] = useState<"structures" | "biomes" | "route">("structures");
  const [found, setFound] = useState<Places>({ places: [], slime: [] });
  const [spawn, setSpawn] = useState<Point>();
  const [picked, setPicked] = useState<Place>();
  /** A point of the map that was right-clicked. */
  const [spot, setSpot] = useState<Point>();
  const [only, setOnly] = useState<number | null>(null);
  const [onlyAt, setOnlyAt] = useState<Point | null>();
  const [pointed, setPointed] = useState<{ at: Point; biome?: number }>();
  const [filter, setFilter] = useState("");
  const [explored, setExplored] = useState<Point[]>([]);
  const [own] = useState(props.world);
  const [sought, setSought] = useState("");
  const [route, setRoute] = useState<Route>();
  /** What the last sending to the minimap did. */
  const [sent, setSent] = useState("");

  useEffect(() => {
    seedInfo(view.minecraft).then(setInfo, props.onError);
  }, [view.minecraft]);

  useEffect(() => {
    setExplored([]);
    if (!own) return;
    let old = false;
    seedExplored(own, view.dimension).then((all) => !old && setExplored(all), props.onError);
    return () => {
      old = true;
    };
  }, [own, view.dimension]);

  useEffect(() => {
    setPicked(undefined);
    setSpot(undefined);
    setOnly(null);
    setRoute(undefined);
    if (view.dimension === "overworld") seedSpawn(view).then(setSpawn, () => {});
  }, [view]);

  useEffect(() => setSent(""), [picked, route, spot]);

  async function send(places: { name: string; x: number; z: number }[]) {
    try {
      const added = await sendWaypoints(own!, view.dimension, places);
      setSent(
        added
          ? `Sent ${added}. Open the world again to see ${added === 1 ? "it" : "them"}.`
          : "Already in your minimap.",
      );
    } catch (error) {
      props.onError(error);
    }
  }

  const structures = info?.structures.filter((s) => s.dimension === view.dimension) ?? [];
  const biomes = info?.biomes.filter((b) => b.dimension === view.dimension) ?? [];
  const colours = useMemo(() => {
    const all: string[] = [];
    for (const biome of info?.biomes ?? []) all[biome.id] = biomeColour(biome.key);
    return all;
  }, [info]);

  const near = structures.filter((s) => !hidden.includes(s.kind) && camera.zoom <= shownUpTo(s.kind));
  const slimeShown = view.dimension === "overworld" && !hidden.includes("slime");
  const kinds = [...near.map((s) => s.kind), ...(slimeShown && camera.zoom <= shownUpTo("slime") ? ["slime"] : [])];
  const tooFar = structures.filter((s) => !hidden.includes(s.kind) && !near.includes(s));
  // Named when there are few, so that it's clear why one doesn't show.
  const tooFarNames = tooFar.length > 3 ? "more structures" : tooFar.map((s) => structureNames[s.kind].toLowerCase()).join(", ");
  const wanted = kinds.join();

  useEffect(() => {
    if (!size.width || !kinds.length) {
      setFound({ places: [], slime: [] });
      return;
    }
    let old = false;
    // Waits until the map stands still.
    const timer = setTimeout(() => {
      const around = (middle: number, pixels: number): Point => {
        const reach = pixels * camera.zoom * 0.6;
        return [Math.floor(middle - reach), Math.ceil(middle + reach)];
      };
      seedPlaces(view, kinds, around(camera.x, size.width), around(camera.z, size.height)).then(
        (now) => !old && setFound(now),
        props.onError,
      );
    }, 150);
    return () => {
      old = true;
      clearTimeout(timer);
    };
  }, [view, camera, size, wanted]);

  const you: Point | undefined = player?.dimension === view.dimension ? [player.x, player.z] : undefined;
  const from: Point = you ?? (view.dimension === "overworld" ? spawn : undefined) ?? [0, 0];
  const fromWhat = you ? "you" : view.dimension === "overworld" ? "spawn" : "the middle";

  const id = (p: Place) => `${view.dimension} ${p.kind} ${p.x} ${p.z}`;
  const toggleVisited = (p: Place) => {
    const key = id(p);
    const now = visited.includes(key) ? visited.filter((v) => v !== key) : [...visited, key];
    localStorage.setItem(visitedKey, JSON.stringify(now));
    setVisited(now);
  };
  const show = (kinds: string[]) => {
    localStorage.setItem("seed-map-hidden", JSON.stringify(kinds));
    setHidden(kinds);
  };

  function highlight(biome: number | null) {
    setOnly(biome);
    setOnlyAt(undefined);
    if (biome !== null) nearestBiome(view, biome, from).then(setOnlyAt, props.onError);
  }

  const choices = [
    ...structures.map((s) => ({ name: structureNames[s.kind], kind: s.kind, biome: undefined, prize: false })),
    ...structures.flatMap((s) =>
      prizes[s.kind] ? [{ name: prizes[s.kind].name, kind: s.kind, biome: undefined, prize: true }] : [],
    ),
    ...biomes.map((b) => ({ name: biomeName(b.key), kind: undefined, biome: b.id, prize: false })),
  ];
  async function find(name: string) {
    const choice = choices.find((c) => c.name.toLowerCase() === name.trim().toLowerCase());
    if (!choice) return;
    try {
      const at = choice.kind
        ? await nearestStructure(view, choice.kind, from, choice.prize)
        : await nearestBiome(view, choice.biome!, from);
      if (!at) return props.onError(`No ${choice.name.toLowerCase()} was found nearby.`);
      setCamera({ x: at[0], z: at[1], zoom: Math.min(camera.zoom, 4) });
      if (choice.kind) {
        show(hidden.filter((k) => k !== choice.kind));
        // The map then says how many there are.
        setPicked({ kind: choice.kind, x: at[0], z: at[1] });
      } else {
        setOnly(choice.biome!);
        setOnlyAt(at);
      }
    } catch (error) {
      props.onError(error);
    }
  }

  if (info === null) return <p className="seed-hint">Packyard can't work out Minecraft {view.minecraft} worlds yet.</p>;

  const places = picked && !found.places.some((p) => id(p) === id(picked)) ? [...found.places, picked] : found.places;
  /** What was found nearby says nothing of its prize until the map has it too. */
  const prize = picked && (found.places.find((p) => id(p) === id(picked)) ?? picked).prize;
  const markers = [
    ...places.map((p) => ({
      key: id(p),
      at: [p.x, p.z] as Point,
      content: (
        <button
          className={`place ${visited.includes(id(p)) ? "visited" : ""} ${p.prize === 0 && route?.what === prizes[p.kind]?.name ? "without" : ""} ${picked && id(picked) === id(p) ? "picked" : ""}`}
          aria-label={`${structureNames[p.kind]} at X ${p.x}, Z ${p.z}${p.prize ? `, with ${prizes[p.kind].name.toLowerCase()}` : ""}`}
          title={[structureNames[p.kind], prizeText(p.kind, p.prize)].filter(Boolean).join(". ")}
          onClick={() => (setSpot(undefined), setPicked(p))}
        >
          <Art name={p.kind} icons={icons} />
          {!!p.prize && (
            <span className="prize">
              <Art name={prizes[p.kind].icon} icons={icons} />
            </span>
          )}
        </button>
      ),
    })),
    ...(view.dimension === "overworld" && spawn
      ? [{ key: "spawn", at: spawn, content: <span className="spawn">Spawn</span> }]
      : []),
    ...(route?.stops.map((stop, i) => ({
      key: `stop ${i}`,
      at: [stop.x, stop.z] as Point,
      content: <span className="stop">{i + 1}</span>,
    })) ?? []),
    ...(you ? [{ key: "you", at: you, content: <span className="you">You</span> }] : []),
    ...(spot ? [{ key: "spot", at: spot, content: <span className="spot" /> }] : []),
  ];
  const chosenBiome = biomes.find((b) => b.id === only);
  const pointedBiome = biomes.find((b) => b.id === pointed?.biome);
  const zoomBy = (by: number) => setCamera({ ...camera, zoom: Math.min(Math.max(camera.zoom * by, CLOSEST), FURTHEST) });

  return (
    <div className="seed-layout">
      <SeedMapCanvas
        view={view}
        world={own}
        explored={explored}
        camera={camera}
        onCamera={setCamera}
        onSize={setSize}
        colours={colours}
        only={only}
        slime={slimeShown ? found.slime : []}
        route={route && [route.start, ...route.stops.map((s): Point => [s.x, s.z]), ...(route.back ? [route.start] : [])]}
        markers={markers}
        onPoint={(at, biome) => setPointed({ at, biome })}
        onPick={(at) => (setPicked(undefined), setSpot(at))}
        onAway={() => (setPicked(undefined), setSpot(undefined))}
      >
        <div className="float dims">
          {dimensions.map(([key, name]) => (
            <button key={key} aria-pressed={view.dimension === key} onClick={() => props.onDimension(key)}>
              {name}
            </button>
          ))}
        </div>
        <form
          className="float find"
          onSubmit={(e) => {
            e.preventDefault();
            void find(sought);
          }}
        >
          <Glyph name="search" />
          <input
            aria-label="Find the nearest"
            placeholder="Find the nearest…"
            list="seed-map-choices"
            value={sought}
            onChange={(e) => {
              setSought(e.target.value);
              // Picked from the list, not typed.
              if (!(e.nativeEvent as InputEvent).inputType?.startsWith("insertText")) void find(e.target.value);
            }}
          />
          <datalist id="seed-map-choices">
            {choices.map((c) => (
              <option key={`${c.kind} ${c.biome}`} value={c.name} />
            ))}
          </datalist>
        </form>
        {chosenBiome && (
          <div className="float only">
            <i style={{ background: biomeColour(chosenBiome.key) }} />
            <b>Only {biomeName(chosenBiome.key).toLowerCase()}</b>
            {onlyAt !== undefined && <span>{onlyAt ? `nearest ${wayTo(onlyAt, from)}` : "none nearby"}</span>}
            <button onClick={() => highlight(null)}>Show all</button>
          </div>
        )}
        <div className="float zoom">
          <button aria-label="Zoom in" onClick={() => zoomBy(0.6)}>
            +
          </button>
          <button aria-label="Zoom out" onClick={() => zoomBy(1 / 0.6)}>
            −
          </button>
          <button aria-label={`Go to ${fromWhat}`} title={`Go to ${fromWhat}`} onClick={() => setCamera({ ...camera, x: from[0], z: from[1] })}>
            ◎
          </button>
        </div>
        {pointed && (
          <div className="float coords">
            <span>X {pointed.at[0]}</span>
            <span>Z {pointed.at[1]}</span>
            {pointedBiome && <span>{biomeName(pointedBiome.key)}</span>}
          </div>
        )}
        <div className="float note">
          {tooFar.length
            ? `Zoom in to see ${tooFarNames}.`
            : explored.length
              ? "Inside the dashed line: your world as it is. Outside it: worked out from the seed."
              : "Worked out from the seed. Mods that change the world aren't shown."}
        </div>
        {picked && (
          // Each place gets its own, so that one is seen to take the other's place.
          <div className="popup" key={id(picked)}>
            <div className="title">
              <Art name={picked.kind} icons={icons} />
              <h3>{structureNames[picked.kind]}</h3>
              <button className="quiet" aria-label="Close" onClick={() => setPicked(undefined)}>
                <Glyph name="cross" />
              </button>
            </div>
            <p>
              X {picked.x}, Z {picked.z} · {wayTo([picked.x, picked.z], from)} of {fromWhat}
            </p>
            {prizeText(picked.kind, prize) && <p>{prizeText(picked.kind, prize)}</p>}
            {view.dimension === "overworld" && (
              <p>
                Nether side of a portal here: X {Math.floor(picked.x / 8)}, Z {Math.floor(picked.z / 8)}
              </p>
            )}
            {view.dimension === "nether" && (
              <p>
                Overworld side of a portal here: X {picked.x * 8}, Z {picked.z * 8}
              </p>
            )}
            <div className="buttons">
              <button
                className="primary"
                onClick={() => void navigator.clipboard.writeText(`/tp @s ${picked.x} ~ ${picked.z}`).catch(props.onError)}
              >
                <Glyph name="copy" />
                Copy /tp
              </button>
              <button onClick={() => toggleVisited(picked)}>
                {visited.includes(id(picked)) ? "Unmark visited" : "Mark visited"}
              </button>
              {own && (
                <button onClick={() => void send([{ name: structureNames[picked.kind], x: picked.x, z: picked.z }])}>
                  Send to minimap
                </button>
              )}
            </div>
            {sent && <p role="status">{sent}</p>}
          </div>
        )}
        {spot && !picked && (
          <SpotPopup
            key={spot.join()}
            at={spot}
            dimension={view.dimension}
            from={from}
            fromWhat={fromWhat}
            sent={sent}
            onSend={own ? () => void send([{ name: "Marked place", x: spot[0], z: spot[1] }]) : undefined}
            onClose={() => setSpot(undefined)}
            onError={props.onError}
          />
        )}
      </SeedMapCanvas>
      <aside>
        <div className="seed-box wide">
          <button aria-pressed={panel === "structures"} onClick={() => setPanel("structures")}>
            Structures
          </button>
          <button aria-pressed={panel === "biomes"} onClick={() => setPanel("biomes")}>
            Biomes
          </button>
          <button aria-pressed={panel === "route"} onClick={() => setPanel("route")}>
            Route
          </button>
        </div>
        {/* Kept while other panels show, so that it remembers what was asked. */}
        <div hidden={panel !== "route"}>
          <RoutePanel
            view={view}
            choices={[
              ...structures.flatMap((s) => (prizes[s.kind] ? [{ name: prizes[s.kind].name, kind: s.kind, prize: true }] : [])),
              ...structures.map((s) => ({ name: structureNames[s.kind], kind: s.kind, prize: false })),
            ]}
            icons={icons}
            from={spot ?? from}
            fromWhat={spot ? "the point you right-clicked" : fromWhat}
            visited={(p) => visited.includes(id({ ...p, prize: null }))}
            route={route}
            onRoute={(made) => {
              setRoute(made);
              if (!made) return;
              setSpot(undefined);
              setPicked(undefined);
              // All of it in view.
              const xs = [made.start[0], ...made.stops.map((s) => s.x)];
              const zs = [made.start[1], ...made.stops.map((s) => s.z)];
              const wide = (all: number[], pixels: number) => (Math.max(...all) - Math.min(...all)) / (pixels * 0.8 || 1);
              const middle = (all: number[]) => (Math.max(...all) + Math.min(...all)) / 2;
              const fit = Math.max(wide(xs, size.width), wide(zs, size.height), 3);
              setCamera({ x: middle(xs), z: middle(zs), zoom: Math.min(fit, FURTHEST) });
            }}
            onStop={(stop) => {
              setCamera({ x: stop.x, z: stop.z, zoom: Math.min(camera.zoom, 4) });
              setSpot(undefined);
              setPicked({ kind: stop.kind, x: stop.x, z: stop.z });
            }}
            onError={props.onError}
          />
          {own && route && (
            <>
              <button
                onClick={() =>
                  void send(route.stops.map((s, i) => ({ name: `${i + 1}. ${structureNames[s.kind]}`, x: s.x, z: s.z })))
                }
              >
                Send route to minimap
              </button>
              {sent && <p role="status">{sent}</p>}
            </>
          )}
        </div>
        {panel === "route" ? null : panel === "structures" ? (
          <>
            <div className="all-none">
              <span>Click to show or hide</span>
              <button className="quiet" onClick={() => show([])}>
                All
              </button>
              <button className="quiet" onClick={() => show(Object.keys(structureNames))}>
                None
              </button>
            </div>
            <div className="tiles">
              {Object.keys(structureNames)
                .filter((kind) =>
                  kind === "slime" ? view.dimension === "overworld" : structures.some((s) => s.kind === kind),
                )
                .map((kind) => (
                  <button
                    key={kind}
                    aria-pressed={!hidden.includes(kind)}
                    onClick={() =>
                      show(hidden.includes(kind) ? hidden.filter((k) => k !== kind) : [...hidden, kind])
                    }
                  >
                    <Art name={kind} icons={icons} />
                    {structureNames[kind]}
                  </button>
                ))}
            </div>
          </>
        ) : (
          <>
            <input
              className="filter"
              aria-label="Search biomes"
              placeholder={`Search ${biomes.length} biomes`}
              value={filter}
              onChange={(e) => setFilter(e.target.value)}
            />
            <div className="biomes">
              {biomes
                .filter((b) => biomeName(b.key).toLowerCase().includes(filter.trim().toLowerCase()))
                .sort((a, b) => biomeName(a.key).localeCompare(biomeName(b.key)))
                .map((b) => (
                  <button
                    key={b.id}
                    aria-pressed={only === b.id}
                    onClick={() => highlight(only === b.id ? null : b.id)}
                  >
                    <i style={{ background: biomeColour(b.key) }} />
                    {biomeName(b.key)}
                  </button>
                ))}
            </div>
            <p className="seed-hint">Click one to highlight only that biome.</p>
          </>
        )}
      </aside>
    </div>
  );
}
