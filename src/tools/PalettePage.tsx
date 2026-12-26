import { invoke } from "@tauri-apps/api/core";
import { useEffect, useRef, useState } from "react";
import { ColourPicker } from "../ColourPicker";
import { blockName } from "./builds";
import { dataUrl } from "./dataUrl";
import { presets, type Preset } from "./mapBlocks";
import { blocks, mainColours, matching } from "./palette";
import { loadTextures, type Textures } from "./textures";
import { ToolHead } from "./ToolHead";

export function PalettePage(props: { onBack: () => void; onError: (error: unknown) => void }) {
  const [colour, setColour] = useState("#7d9f4e");
  const [fromPicture, setFromPicture] = useState<string[]>([]);
  const [preset, setPreset] = useState<Preset>("survival");
  const picker = useRef<HTMLInputElement>(null);
  const [textures, setTextures] = useState<Textures>();

  useEffect(() => {
    invoke<Record<string, number[]>>("block_textures", { blocks: blocks.map(([block]) => block) })
      .then(loadTextures)
      .then(setTextures, props.onError);
    // Only once.
    // eslint-disable-next-line
  }, []);

  const open = (file: File | undefined) => {
    if (!file) return;
    const image = new Image();
    image.onload = () => {
      // Small is enough to see which colours there are most of.
      const canvas = document.createElement("canvas");
      canvas.width = canvas.height = 64;
      const context = canvas.getContext("2d")!;
      context.drawImage(image, 0, 0, 64, 64);
      setFromPicture(mainColours(context.getImageData(0, 0, 64, 64).data, 5));
    };
    image.onerror = () => props.onError("That file isn't a picture");
    dataUrl(file).then((url) => (image.src = url), props.onError);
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
      {textures && !Object.keys(textures.urls).length && (
        <p className="seed-hint">Play Minecraft once and the blocks show as they look in the game.</p>
      )}
      {shown.map((each) => (
        <section className="tool-panel palette-row" key={each}>
          <i style={{ background: each }} aria-label="The colour" />
          {matching(each, preset, 8, textures?.looks).map((m) => (
            <div key={m.block}>
              {textures?.urls[m.block] ? (
                <img src={textures.urls[m.block]} alt="" />
              ) : (
                <i style={{ background: m.look }} />
              )}
              {blockName(m.block)}
            </div>
          ))}
        </section>
      ))}
    </main>
  );
}
