import { useState } from "react";
import { Circles } from "./Circles";
import { Enchant } from "./Enchant";
import { Art } from "./Picture";
import { Portals } from "./PortalPage";
import { SeedMap } from "./SeedMap";
import "./tools.css";

type Tool = "seed" | "circles" | "portals" | "enchant";

const groups: { title: string; tools: { tool: Tool; art: string; name: string; about: string }[] }[] = [
  {
    title: "Building",
    tools: [{ tool: "circles", art: "circles", name: "Circles and domes", about: "Where each block goes, layer by layer." }],
  },
  {
    title: "Survival",
    tools: [
      { tool: "portals", art: "portals", name: "Nether portals", about: "Where to build so two portals link." },
      { tool: "enchant", art: "enchant", name: "Enchantment planner", about: "The cheapest order to use the anvil." },
    ],
  },
];

/** Things that help while playing and building. */
export function ToolsPage(props: { onError: (error: unknown) => void }) {
  const [open, setOpen] = useState<Tool | null>(null);
  const back = () => setOpen(null);
  if (open === "seed") return <SeedMap onBack={back} onError={props.onError} />;
  if (open === "circles") return <Circles onBack={back} />;
  if (open === "portals") return <Portals onBack={back} />;
  if (open === "enchant") return <Enchant onBack={back} />;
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
