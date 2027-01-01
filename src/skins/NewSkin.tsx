import { type FormEvent, useMemo, useState } from "react";
import { ColourPicker } from "../ColourPicker";
import { Dialog } from "../ui";
import type { Arms } from "./api";
import { ArmChoice } from "./ArmChoice";
import { type Look, person, type Pixels } from "./pixels";
import { SkinView } from "./SkinView";

const parts: { key: keyof Look; label: string; choices: string[] }[] = [
  { key: "skin", label: "Skin", choices: ["#f1c9a5", "#e8b48c", "#c98f6b", "#8d5b3e", "#5c3a28"] },
  { key: "hair", label: "Hair", choices: ["#2a2024", "#5b3a29", "#b5713a", "#e3bf6b", "#a33a3b"] },
  { key: "eyes", label: "Eyes", choices: ["#2f6f7e", "#3f6b3a", "#5b3a29", "#5e3a66", "#1d2326"] },
  { key: "top", label: "Shirt", choices: ["#d8a13c", "#4f7394", "#5e3a66", "#3f6b3a", "#b65472"] },
  { key: "bottom", label: "Trousers", choices: ["#33506b", "#5a4632", "#3a3948", "#2b2446", "#6b7378"] },
  { key: "shoes", label: "Shoes", choices: ["#1c2c3a", "#2c2118", "#f0f0ee", "#6e3b2c", "#454b50"] },
];

const shuffled = () =>
  Object.fromEntries(
    parts.map(({ key, choices }) => [key, choices[Math.floor(Math.random() * choices.length)]]),
  ) as unknown as Look;

export function NewSkin(props: {
  onClose: () => void;
  onCreate: (name: string, arms: Arms, pixels: Pixels) => Promise<void>;
}) {
  const [name, setName] = useState("My skin");
  const [arms, setArms] = useState<Arms>("classic");
  const [look, setLook] = useState(shuffled);
  const [busy, setBusy] = useState(false);
  const pixels = useMemo(() => person(look, arms), [look, arms]);

  function submit(event: FormEvent) {
    event.preventDefault();
    setBusy(true);
    void props.onCreate(name, arms, pixels);
  }

  return (
    <Dialog title="New skin" onClose={props.onClose}>
      <form className="new-skin" onSubmit={submit}>
        <SkinView pixels={pixels} arms={arms} />
        <div className="new-skin-choices">
          <label>
            Name
            <input value={name} onChange={(e) => setName(e.target.value)} maxLength={80} autoFocus />
          </label>
          <div className="skin-row">
            <span>Arms</span>
            <ArmChoice arms={arms} onChange={setArms} />
          </div>
          {parts.map(({ key, label, choices }) => (
            <div key={key} className="skin-row">
              <span>{label}</span>
              <div className="swatches">
                {choices.map((colour) => (
                  <button
                    key={colour}
                    type="button"
                    className="swatch"
                    style={{ background: colour }}
                    aria-label={`${label} ${colour}`}
                    aria-pressed={look[key] === colour}
                    onClick={() => setLook({ ...look, [key]: colour })}
                  />
                ))}
                <ColourPicker
                  label={`Another colour for ${label.toLowerCase()}`}
                  value={look[key]}
                  onChange={(colour) => setLook({ ...look, [key]: colour })}
                />
              </div>
            </div>
          ))}
        </div>
        <div className="buttons" data-keep={busy || undefined}>
          <button type="button" className="quiet" onClick={() => setLook(shuffled())}>
            Shuffle colours
          </button>
          <button type="button" onClick={props.onClose}>
            Cancel
          </button>
          <button className="primary" disabled={busy || !name.trim()}>
            Start painting
          </button>
        </div>
      </form>
    </Dialog>
  );
}
