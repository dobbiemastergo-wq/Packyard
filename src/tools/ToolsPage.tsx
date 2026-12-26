import { useState } from "react";
import { Art } from "./Picture";
import { SeedMap } from "./SeedMap";
import "./tools.css";

/** Things that help while playing and building. */
export function ToolsPage(props: { onError: (error: unknown) => void }) {
  const [open, setOpen] = useState(false);
  if (open) return <SeedMap onBack={() => setOpen(false)} onError={props.onError} />;
  return (
    <main>
      <h1>Tools</h1>
      <div className="tool-card">
        <Art name="seedmap" />
        <div>
          <h2>Seed map</h2>
          <p>Biomes, structures and slime chunks of your world, or of any seed.</p>
        </div>
        <button className="primary" onClick={() => setOpen(true)}>
          Open seed map
        </button>
      </div>
    </main>
  );
}
