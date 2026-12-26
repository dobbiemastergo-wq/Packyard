import { useState } from "react";
import { enchantments } from "./anvil";
import { chatLimit, formats, give, id, marks, summon, type Format } from "./commands";
import { CopyLine } from "./CopyLine";
import { ToolHead } from "./ToolHead";

const items = [
  "diamond_sword", "netherite_sword", "diamond_pickaxe", "netherite_pickaxe", "bow", "crossbow", "trident", "mace",
  "elytra", "netherite_chestplate", "totem_of_undying", "golden_apple", "ender_pearl", "firework_rocket",
  "diamond_block", "tnt", "command_block", "barrier", "light", "debug_stick", "spawner",
];
const mobs = [
  "zombie", "skeleton", "creeper", "spider", "enderman", "witch", "villager", "iron_golem", "wolf", "cat", "horse",
  "cow", "pig", "sheep", "chicken", "bee", "axolotl", "allay", "warden", "wither", "ender_dragon", "armor_stand",
];
const targets = [
  ["@p", "The nearest player"],
  ["@s", "Yourself"],
  ["@a", "Everyone"],
  ["@r", "Someone at random"],
];

export function CommandsPage(props: { onBack: () => void; onError: (error: unknown) => void }) {
  const [kind, setKind] = useState<"give" | "summon">("give");
  const [format, setFormat] = useState<Format>("new");
  const [name, setName] = useState("");
  const [item, setItem] = useState("diamond_sword");
  const [target, setTarget] = useState("@p");
  const [count, setCount] = useState("1");
  const [enchanted, setEnchanted] = useState<{ key: string; level: number }[]>([]);
  const [unbreakable, setUnbreakable] = useState(false);
  const [mob, setMob] = useState("zombie");
  const [marked, setMarked] = useState<string[]>([]);
  const [baby, setBaby] = useState(false);

  const command =
    kind === "give"
      ? give({ target, item, count: Math.max(1, Math.floor(Number(count)) || 1), name, enchantments: enchanted, unbreakable }, format)
      : summon({ mob, name, marks: marked, baby }, format);
  const what = kind === "give" ? item : mob;

  return (
    <main>
      <ToolHead title="Commands" onBack={props.onBack} />
      <div className="tool-options">
        <div className="seed-box">
          <button aria-pressed={kind === "give"} onClick={() => setKind("give")}>
            Give an item
          </button>
          <button aria-pressed={kind === "summon"} onClick={() => setKind("summon")}>
            Summon a mob
          </button>
        </div>
        <label>
          Minecraft
          <select value={format} onChange={(e) => setFormat(e.target.value as Format)}>
            {formats.map(([key, text]) => (
              <option key={key} value={key}>
                {text}
              </option>
            ))}
          </select>
        </label>
      </div>
      <section className="tool-panel">
        <div className="tool-options">
          <label>
            {kind === "give" ? "Item" : "Mob"}
            <input
              className="wide"
              list="command-ids"
              value={what}
              onChange={(e) => (kind === "give" ? setItem : setMob)(e.target.value)}
            />
          </label>
          <datalist id="command-ids">
            {(kind === "give" ? items : mobs).map((each) => (
              <option key={each} value={each} />
            ))}
          </datalist>
          {kind === "give" && (
            <>
              <label>
                How many
                <input type="number" min={1} value={count} onChange={(e) => setCount(e.target.value)} />
              </label>
              <label>
                To
                <select value={target} onChange={(e) => setTarget(e.target.value)}>
                  {targets.map(([key, text]) => (
                    <option key={key} value={key}>
                      {text}
                    </option>
                  ))}
                </select>
              </label>
            </>
          )}
          <label>
            Name
            <input className="wide" placeholder="Its usual name" value={name} onChange={(e) => setName(e.target.value)} />
          </label>
        </div>
        {kind === "give" ? (
          <>
            <div className="tool-options">
              <select
                aria-label="Add an enchantment"
                value=""
                onChange={(e) => setEnchanted([...enchanted, { key: e.target.value, level: enchantments[e.target.value].max }])}
              >
                <option value="" disabled>
                  Add an enchantment
                </option>
                {Object.values(enchantments)
                  .filter((each) => !enchanted.some((have) => have.key === each.key))
                  .map((each) => (
                    <option key={each.key} value={each.key}>
                      {each.name}
                    </option>
                  ))}
              </select>
              <label className="check">
                <input type="checkbox" checked={unbreakable} onChange={() => setUnbreakable(!unbreakable)} />
                Never breaks
              </label>
            </div>
            {enchanted.map((have) => (
              <div className="tool-options" key={have.key}>
                <label>
                  {enchantments[have.key].name}
                  <input
                    type="number"
                    min={1}
                    max={255}
                    value={have.level}
                    onChange={(e) =>
                      setEnchanted(
                        enchanted.map((each) =>
                          each.key === have.key ? { ...each, level: Math.min(255, Math.max(1, Math.floor(Number(e.target.value)) || 1)) } : each,
                        ),
                      )
                    }
                  />
                </label>
                <button className="quiet" onClick={() => setEnchanted(enchanted.filter((each) => each.key !== have.key))}>
                  Remove
                </button>
              </div>
            ))}
          </>
        ) : (
          <div className="tool-options">
            {marks.map(([key, text]) => (
              <label className="check" key={key}>
                <input
                  type="checkbox"
                  checked={marked.includes(key)}
                  onChange={() => setMarked(marked.includes(key) ? marked.filter((m) => m !== key) : [...marked, key])}
                />
                {text}
              </label>
            ))}
            <label className="check">
              <input type="checkbox" checked={baby} onChange={() => setBaby(!baby)} />
              Baby
            </label>
          </div>
        )}
      </section>
      {command && id(what) ? (
        <>
          <CopyLine text={command} onError={props.onError} />
          {command.length > chatLimit && <p className="seed-hint">Too long for the chat box. Put it in a command block.</p>}
        </>
      ) : (
        <p>Type the {kind === "give" ? "item" : "mob"}'s name, such as {kind === "give" ? "diamond_sword" : "zombie"}.</p>
      )}
    </main>
  );
}
