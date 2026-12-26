import { useState } from "react";
import { BannerPage } from "./BannerPage";
import { BuildPage } from "./BuildPage";
import type { Build } from "./builds";
import { Circles } from "./Circles";
import { CommandsPage } from "./CommandsPage";
import { Enchant } from "./Enchant";
import { MapArtPage } from "./MapArtPage";
import { Art } from "./Picture";
import { PalettePage } from "./PalettePage";
import { Portals } from "./PortalPage";
import { SeedMap } from "./SeedMap";
import { WorldMapPage } from "./WorldMapPage";
import "./tools.css";

type Tool = "seed" | "circles" | "portals" | "enchant" | "banner" | "commands" | "preview" | "materials" | "mapart" | "palette" | "world";

const groups: { title: string; tools: { tool: Tool; art: string; name: string; about: string }[] }[] = [
  {
    title: "Building",
    tools: [
      { tool: "preview", art: "preview", name: "Schematic preview", about: "Turn a build around and look inside it." },
      { tool: "materials", art: "materials", name: "Material list", about: "How many stacks and shulker boxes a build needs." },
      { tool: "circles", art: "circles", name: "Circles and domes", about: "Where each block goes, layer by layer." },
      { tool: "palette", art: "palette", name: "Block palette", about: "Blocks that match a colour or a picture." },
      { tool: "mapart", art: "mapart", name: "Map art", about: "Turn a picture into art on in-game maps." },
      { tool: "banner", art: "banner", name: "Banner designer", about: "Design a banner and get the steps to make it." },
    ],
  },
  {
    title: "Survival",
    tools: [
      { tool: "portals", art: "portals", name: "Nether portals", about: "Where to build so two portals link." },
      { tool: "enchant", art: "enchant", name: "Enchantment planner", about: "The cheapest order to use the anvil." },
    ],
  },
  {
    title: "Make your own",
    tools: [{ tool: "commands", art: "commands", name: "Commands", about: "Build a /give or /summon without typing it." }],
  },
];

/** Things that help while playing and building. */
export function ToolsPage(props: { onError: (error: unknown) => void }) {
  const [open, setOpen] = useState<Tool | null>(null);
  const [build, setBuild] = useState<Build | null>(null);
  const back = () => setOpen(null);
  if (open === "seed") return <SeedMap onBack={back} onError={props.onError} />;
  if (open === "circles") return <Circles onBack={back} />;
  if (open === "portals") return <Portals onBack={back} />;
  if (open === "enchant") return <Enchant onBack={back} />;
  if (open === "preview" || open === "materials")
    return <BuildPage show={open} build={build} onBuild={setBuild} onShow={setOpen} onBack={back} onError={props.onError} />;
  if (open === "world") return <WorldMapPage onBack={back} onError={props.onError} />;
  if (open === "palette") return <PalettePage onBack={back} onError={props.onError} />;
  if (open === "mapart") return <MapArtPage onBack={back} onError={props.onError} />;
  if (open === "banner") return <BannerPage onBack={back} onError={props.onError} />;
  if (open === "commands") return <CommandsPage onBack={back} onError={props.onError} />;
  return (
    <main>
      <h1>Tools</h1>
      <div className="tool-card">
        <Art name="seedmap" />
        <div>
          <h2>Seed map</h2>
          <p>Biomes, structures and slime chunks of your world, or of any seed.</p>
        </div>
        <button className="primary" onClick={() => setOpen("seed")}>
          Open seed map
        </button>
      </div>
      <div className="tool-card">
        <Art name="world" />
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
                <Art name={t.art} />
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
