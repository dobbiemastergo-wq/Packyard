import { useEffect, useState } from "react";
import type { Pack } from "../api";
import type { World } from "../history/api";
import { when } from "../history/words";
import { Glyph } from "../icons";
import { Problem, Progress } from "../ui";
import * as api from "./api";

const difficulties = ["Peaceful", "Easy", "Normal", "Hard"];

/** What is known about a world, and what can be changed about it. */
export function AboutWorld(props: {
  pack: Pack;
  world: World;
  onSave: (changes: api.WorldChanges) => void;
}) {
  const { pack, world } = props;
  const [changed, setChanged] = useState<Omit<api.WorldChanges, "rules">>({});
  /** By the id of the rule. */
  const [rules, setRules] = useState<Record<string, string>>({});
  const [details, setDetails] = useState<api.WorldDetails | null>(null);
  const [copied, setCopied] = useState(false);
  const [error, setError] = useState("");

  // Again after playing, because the game changes these.
  useEffect(() => {
    let current = true;
    api.worldDetails(pack.id, world.folder).then(
      (result) => current && setDetails(result),
      (e) => current && setError(String(e)),
    );
    return () => {
      current = false;
    };
  }, [pack.id, world.folder, world.last_played]);

  async function copy(seed: string) {
    try {
      await navigator.clipboard.writeText(seed);
      setCopied(true);
      setError("");
    } catch {
      setError("Couldn't copy the seed. Select it and press Ctrl+C.");
    }
  }

  function save() {
    if (!details) return;
    const { name, difficulty, cheats } = changed;
    props.onSave({
      name: name?.trim() !== world.name ? name : undefined,
      difficulty: difficulty !== details.difficulty ? difficulty : undefined,
      cheats: cheats !== details.cheats ? cheats : undefined,
      rules: newRules.map(({ id }) => ({ id, value: rules[id] })),
    });
  }
  const newRules = (details?.rules ?? []).filter((r) => (rules[r.id] ?? r.value) !== r.value);
  const isChanged =
    details !== null &&
    (newRules.length > 0 ||
      (changed.name ?? world.name).trim() !== world.name ||
      (changed.difficulty ?? details.difficulty) !== details.difficulty ||
      (changed.cheats ?? details.cheats) !== details.cheats);
  const isLegal =
    (changed.name ?? world.name).trim() !== "" &&
    newRules.every(({ id }) => /^(true|false|-?\d+)$/.test(rules[id]));

  if (!details && !error) return <Progress label="Reading the world" step={null} />;
  return (
    <>
      {error && (
        <p className="error" role="alert">
          <Problem text={error} />
        </p>
      )}
      {details && (
        <>
          <dl className="world-facts">
            <div>
              <dt>Seed</dt>
              <dd>
                <span className="seed">{details.seed ?? "Unknown"}</span>
                {details.seed && (
                  <button onClick={() => void copy(details.seed!)}>
                    <Glyph name="copy" />
                    {copied ? "Copied" : "Copy seed"}
                  </button>
                )}
              </dd>
            </div>
            {details.cheats !== null && (
              <div>
                <dt>Name</dt>
                <dd>
                  <input
                    aria-label="Name"
                    value={changed.name ?? world.name}
                    maxLength={100}
                    onChange={(e) => setChanged({ ...changed, name: e.target.value })}
                  />
                </dd>
              </div>
            )}
            {details.difficulty && (
              <div>
                <dt>Difficulty</dt>
                <dd>
                  {details.hardcore ? (
                    "Hardcore"
                  ) : (
                    <select
                      aria-label="Difficulty"
                      value={changed.difficulty ?? details.difficulty}
                      onChange={(e) => setChanged({ ...changed, difficulty: e.target.value })}
                    >
                      {difficulties.map((name) => (
                        <option key={name}>{name}</option>
                      ))}
                    </select>
                  )}
                </dd>
              </div>
            )}
            {details.cheats !== null && (
              <div>
                <dt>Commands</dt>
                <dd>
                  <select
                    aria-label="Commands"
                    value={String(changed.cheats ?? details.cheats)}
                    onChange={(e) =>
                      setChanged({ ...changed, cheats: e.target.value === "true" })
                    }
                  >
                    <option value="true">Allowed</option>
                    <option value="false">Not allowed</option>
                  </select>
                </dd>
              </div>
            )}
          </dl>
          <h3>Advancements</h3>
          {details.advancements.length === 0 && (
            <p>None yet. They show up here once you have played this world.</p>
          )}
          {details.advancements.map((tab, i) => {
            const done = tab.advancements.filter((a) => a.done).length;
            return (
              <details key={i}>
                <summary>
                  <span>{tab.name}</span>
                  <progress value={done} max={tab.advancements.length} aria-hidden />
                  <span>
                    {done} of {tab.advancements.length}
                  </span>
                </summary>
                <ul className="advancements">
                  {tab.advancements.map((advancement, j) => (
                    <li key={j} className={advancement.done ? "done" : undefined}>
                      <Glyph name={advancement.done ? "check" : "more"} />
                      <div>
                        <strong>{advancement.title}</strong>
                        <span>{advancement.description}</span>
                        {advancement.done && (
                          <span>
                            Done{advancement.done_at !== null && ` ${when(advancement.done_at)}`}
                          </span>
                        )}
                      </div>
                    </li>
                  ))}
                </ul>
              </details>
            );
          })}
          <h3>Rules</h3>
          {details.rules.length === 0 ? (
            <p>This world doesn't say which rules it has.</p>
          ) : (
            <details>
              <summary>
                <span>All rules</span>
                <span>{details.rules.length}</span>
              </summary>
              <div className="world-rules">
                {details.rules.map(({ id, name, value }) => {
                  const now = rules[id] ?? value;
                  const change = (to: string) => setRules({ ...rules, [id]: to });
                  return (
                    <label key={id}>
                      <span>{name}</span>
                      {value === "true" || value === "false" ? (
                        <input
                          type="checkbox"
                          checked={now === "true"}
                          onChange={(e) => change(String(e.target.checked))}
                        />
                      ) : (
                        <input
                          inputMode="numeric"
                          value={now}
                          onChange={(e) => change(e.target.value.trim())}
                        />
                      )}
                    </label>
                  );
                })}
              </div>
            </details>
          )}
          {isChanged && (
            <div className="world-save" data-keep>
              <span>A backup of the world is made first.</span>
              <button
                onClick={() => {
                  setChanged({});
                  setRules({});
                }}
              >
                Undo
              </button>
              <button className="primary" disabled={!isLegal} onClick={save}>
                Save changes
              </button>
            </div>
          )}
        </>
      )}
    </>
  );
}
