import { useRef, useState } from "react";
import { ColourPicker } from "../ColourPicker";
import { blockName } from "./builds";
import { presets, type Preset } from "./mapBlocks";
import { mainColours, matching } from "./palette";
import { ToolHead } from "./ToolHead";

export function PalettePage(props: { onBack: () => void; onError: (error: unknown) => void }) {
  const [colour, setColour] = useState("#7d9f4e");
  const [fromPicture, setFromPicture] = useState<string[]>([]);
  const [preset, setPreset] = useState<Preset>("survival");
  const picker = useRef<HTMLInputElement>(null);

  const open = (file: File | undefined) => {
    if (!file) return;
    const image = new Image();
    const url = URL.createObjectURL(file);
    image.onload = () => {
      URL.revokeObjectURL(url);
      // Small is enough to see which colours there are most of.
      const canvas = document.createElement("canvas");
      canvas.width = canvas.height = 64;
      const context = canvas.getContext("2d")!;
      context.drawImage(image, 0, 0, 64, 64);
      setFromPicture(mainColours(context.getImageData(0, 0, 64, 64).data, 5));
    };
    image.onerror = () => (URL.revokeObjectURL(url), props.onError("That file isn't a picture"));
    image.src = url;
  };
  const shown = fromPicture.length ? fromPicture : [colour];

  return (
    <main>
      <ToolHead title="Block palette" onBack={props.onBack} />
      <div className="tool-options">
        <ColourPicker label="Colour to match" value={colour} onChange={(next) => (setColour(next), setFromPicture([]))}>
          Pick a colour
        </ColourPicker>
        <button onClick={() => picker.current?.click()}>Match a picture</button>
        <input ref={picker} type="file" accept="image/*" hidden onChange={(e) => (open(e.target.files?.[0]), (e.target.value = ""))} />
        <div className="seed-box">
          {presets.map(([key, name]) => (
            <button key={key} aria-pressed={preset === key} onClick={() => setPreset(key)}>
              {name}
            </button>
          ))}
        </div>
      </div>
      {shown.map((each) => (
        <section className="tool-panel palette-row" key={each}>
          <i style={{ background: each }} aria-label="The colour" />
          {matching(each, preset, 8).map((m) => (
            <div key={m.block}>
              <i style={{ background: m.look }} />
              {blockName(m.block)}
            </div>
          ))}
        </section>
      ))}
    </main>
  );
}
