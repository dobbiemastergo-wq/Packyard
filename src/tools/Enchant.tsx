import { useMemo, useState } from "react";
import { cheapest, clash, enchantments, items, steps, type Thing, type Wanted } from "./anvil";
import { ToolHead } from "./ToolHead";

const roman = ["", "I", "II", "III", "IV", "V"];
const title = (w: Wanted) => (enchantments[w.key].max > 1 ? `${enchantments[w.key].name} ${roman[w.level]}` : enchantments[w.key].name);

export function Enchant(props: { onBack: () => void }) {
  const [item, setItem] = useState(items[0].name);
  const [wanted, setWanted] = useState<Wanted[]>([]);
  const takes = items.find((i) => i.name === item)!.takes;
  const plan = useMemo(() => cheapest(wanted), [wanted]);

  const toggle = (key: string) =>
    setWanted((now) =>
      now.some((w) => w.key === key)
        ? now.filter((w) => w.key !== key)
        : [...now.filter((w) => !clash(w.key, key)), { key, level: enchantments[key].max }],
    );

  const call = (thing: Thing): string => {
    const books = thing.books.map((i) => title(wanted[i])).join(" + ");
    if (!thing.item) return `${books} book`;
    return books ? `${item} with ${books}` : item;
  };

  return (
    <main>
      <ToolHead title="Enchantment planner" onBack={props.onBack} />
      <div className="tool-options">
        <select aria-label="Item" value={item} onChange={(e) => (setItem(e.target.value), setWanted([]))}>
          {items.map((i) => (
            <option key={i.name}>{i.name}</option>
          ))}
        </select>
      </div>
      <div className="tool-split">
        <section className="tool-panel">
          <h2>Enchantments</h2>
          {takes.map((key) => {
            const chosen = wanted.find((w) => w.key === key);
            const { name, max } = enchantments[key];
            return (
              <div className="enchant-row" key={key}>
                <label className="check">
                  <input type="checkbox" checked={!!chosen} onChange={() => toggle(key)} />
                  {name}
                </label>
                {chosen && max > 1 && (
                  <select
                    aria-label={`Level of ${name}`}
                    value={chosen.level}
                    onChange={(e) => setWanted(wanted.map((w) => (w.key === key ? { key, level: Number(e.target.value) } : w)))}
                  >
                    {Array.from({ length: max }, (_, i) => (
                      <option key={i} value={i + 1}>
                        {roman[i + 1]}
                      </option>
                    ))}
                  </select>
                )}
              </div>
            );
          })}
        </section>
        <section className="tool-panel">
          <h2>In the anvil</h2>
          {!wanted.length ? (
            <p className="seed-hint">Tick what you want. Each one on its own book, and a new {item.toLowerCase()}.</p>
          ) : !plan ? (
            <p>The anvil says "Too expensive!" whichever order you use. Leave one out.</p>
          ) : (
            <>
              <p>{plan.total} levels in all</p>
              <ol className="anvil-steps">
                {steps(plan.result).map((step, i) => (
                  <li key={i}>
                    <span>
                      <b>{call(step.target)}</b> + <b>{call(step.added)}</b>
                    </span>
                    <small>{step.levels === 1 ? "1 level" : `${step.levels} levels`}</small>
                  </li>
                ))}
              </ol>
              <p className="seed-hint">Put the first one on the left.</p>
            </>
          )}
        </section>
      </div>
    </main>
  );
}
