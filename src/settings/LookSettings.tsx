import { useState } from "react";
import { ColourPicker } from "../ColourPicker";
import { changeLook, colours, savedLook, textSizes, type Theme } from "../theme";
import { Setting } from "./controls";

const themes: [Theme, string][] = [
  ["dark", "Dark"],
  ["light", "Light"],
  ["system", "Same as Windows"],
];

/** The theme and colour of Packyard itself. */
export function LookSettings() {
  const [look, setLook] = useState(savedLook);
  const change = (part: Partial<typeof look>) => {
    const next = { ...look, ...part };
    setLook(next);
    changeLook(next);
  };

  return (
    <>
      <Setting title="Theme">
        <div className="tabs">
          {themes.map(([theme, name]) => (
            <button key={theme} aria-pressed={look.theme === theme} onClick={() => change({ theme })}>
              {name}
            </button>
          ))}
        </div>
      </Setting>
      <Setting title="Text size">
        <div className="tabs">
          {textSizes.map(({ size, name }) => (
            <button key={size} aria-pressed={look.size === size} onClick={() => change({ size })}>
              {name}
            </button>
          ))}
        </div>
      </Setting>
      <Setting title="Colour">
        <div className="swatches">
          {colours.map(({ name, colour }) => (
            <button
              key={colour}
              className="swatch"
              style={{ background: colour }}
              aria-label={name}
              title={name}
              aria-pressed={look.colour === colour}
              onClick={() => change({ colour })}
            />
          ))}
          <ColourPicker
            label="Your own colour"
            className={colours.some((c) => c.colour === look.colour) ? undefined : "chosen"}
            value={look.colour}
            onChange={(colour) => change({ colour })}
          />
        </div>
      </Setting>
    </>
  );
}
