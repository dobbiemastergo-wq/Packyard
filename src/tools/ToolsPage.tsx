import { useLayoutEffect, useState } from "react";
import { BannerPage } from "./BannerPage";
import { BuildPage } from "./BuildPage";
import type { Build } from "./builds";
import { Circles } from "./Circles";
import { CommandsPage } from "./CommandsPage";
import { Enchant } from "./Enchant";
import { MapArtPage } from "./MapArtPage";
import { OrePage } from "./OrePage";
import { Portals } from "./PortalPage";
import type { Pack } from "../api";
import { RecipePage } from "./RecipePage";
import { SeedMap } from "./SeedMap";
import { ToolIcon } from "./ToolIcon";
import { WorldMapPage } from "./WorldMapPage";
import "./tools.css";

type Tool = "seed" | "circles" | "portals" | "enchant" | "commands" | "banner" | "preview" | "materials" | "mapart" | "world" | "ores" | "recipes";

const groups: { title: string; tools: { tool: Exclude<Tool, "seed">; name: string; about: string }[] }[] = [
  {
    title: "Building",
    tools: [
      { tool: "preview", name: "Schematic preview", about: "Turn a build around and look inside it." },
      { tool: "materials", name: "Material list", about: "How many stacks and shulker boxes a build needs." },
      { tool: "circles", name: "Circles and domes", about: "Where each block goes, layer by layer." },
      { tool: "mapart", name: "Map art", about: "Turn a picture into art on in-game maps." },
    ],
  },
  {
    title: "Survival",
    tools: [
      { tool: "recipes", name: "Recipes", about: "How to craft any item, mods included." },
      { tool: "ores", name: "Mining heights", about: "The best height to dig for the ores you want." },
      { tool: "portals", name: "Nether portals", about: "Where to build so two portals link." },
      { tool: "enchant", name: "Enchantment planner", about: "The cheapest order to use the anvil." },
    ],
  },
  {
    title: "Make your own",
    tools: [
      { tool: "banner", name: "Banner designer", about: "See it on a banner and a shield, and how to craft it." },
      { tool: "commands", name: "Commands", about: "Build a /give or /summon without typing it." },
    ],
  },
];

/** Things that help while playing and building. */
export function ToolsPage(props: {
  /** Goes up when the list of tools is asked for again. */
  home?: number;
  packs?: Pack[];
  onError: (error: unknown) => void;
}) {
  const [open, setOpen] = useState<Tool | null>(null);
  const [home, setHome] = useState(props.home);
  if (home !== props.home) {
    setHome(props.home);
    setOpen(null);
  }
  const [build, setBuild] = useState<Build | null>(null);
  const back = () => setOpen(null);
  // A tool starts at its top, however far down its tile was.
  useLayoutEffect(() => {
    if (open) window.scrollTo?.(0, 0);
  }, [open]);
  if (open === "seed") return <SeedMap onBack={back} onError={props.onError} />;
  if (open === "recipes") return <RecipePage packs={props.packs ?? []} onBack={back} onError={props.onError} />;
  if (open === "banner") return <BannerPage onBack={back} onError={props.onError} />;
  if (open === "circles") return <Circles onBack={back} />;
  if (open === "ores") return <OrePage onBack={back} onError={props.onError} />;
  if (open === "portals") return <Portals onBack={back} />;
  if (open === "enchant") return <Enchant onBack={back} />;
  if (open === "preview" || open === "materials")
    return <BuildPage show={open} build={build} onBuild={setBuild} onShow={setOpen} onBack={back} onError={props.onError} />;
  if (open === "world") return <WorldMapPage onBack={back} onError={props.onError} />;
  if (open === "mapart") return <MapArtPage onBack={back} onError={props.onError} />;
  if (open === "commands") return <CommandsPage onBack={back} onError={props.onError} />;
  return (
    <main>
      <h1>Tools</h1>
      <div className="tool-card">
        <ToolIcon name="seedmap" />
        <div>
          <h2>Seed map</h2>
          <p>Biomes, structures and slime chunks of your world, or of any seed.</p>
        </div>
        <button className="primary" onClick={() => setOpen("seed")}>
          Open seed map
        </button>
      </div>
      <div className="tool-card">
        <ToolIcon name="world" />
        <div>
          <h2>World map</h2>
          <p>Look around a world of yours from above, without starting the game.</p>
        </div>
        <button onClick={() => setOpen("world")}>Open world map</button>
      </div>
      {groups.map((group) => (
        <section key={group.title}>
          <h2 className="tool-group">{group.title}</h2>
          <div className="tool-grid">
            {group.tools.map((t) => (
              <button key={t.tool} className="tool-tile" onClick={() => setOpen(t.tool)}>
                <ToolIcon name={t.tool} />
                <span>
                  <b>{t.name}</b>
                  <small>{t.about}</small>
                </span>
              </button>
            ))}
          </div>
        </section>
      ))}
    </main>
  );
}
