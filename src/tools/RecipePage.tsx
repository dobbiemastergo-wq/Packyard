import { invoke } from "@tauri-apps/api/core";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { Pack } from "../api";
import { Glyph } from "../icons";
import { lastPack } from "../lastPack";
import { drawItems, type ItemIcons } from "./items";
import { matching, stationName, type Book, type Recipe, type RecipeItem, type RecipesOf, type Slot } from "./recipes";
import { ToolHead } from "./ToolHead";

/** What the pictures and names of a recipe are looked up with. */
interface Look {
  item: (id: string) => RecipeItem | undefined;
  icons: Record<string, string>;
  /** Goes up every second or so, for places that take any of a kind. */
  turn: number;
  choose: (id: string) => void;
}

const nameOf = (look: Look, id: string) => look.item(id)?.name ?? id.split(":")[1].replace(/_/g, " ");

/** `minecraft:planks` as "planks", `c:ingots/iron` as "iron ingots". */
const kind = (tag: string) => tag.split(":")[1].split("/").reverse().join(" ").replace(/_/g, " ");

function Picture({ look, id }: { look: Look; id: string }) {
  const url = look.icons[id];
  return url ? (
    <img key={id} className="pixels" src={url} alt="" />
  ) : (
    <b key={id}>{nameOf(look, id).slice(0, 2)}</b>
  );
}

function Place({ look, slot }: { look: Look; slot: Slot | null }) {
  if (!slot) return <span className="slot" />;
  // Those that can't be drawn don't take a turn.
  const drawn = slot.items.filter((item) => look.icons[item]);
  const choices = drawn.length ? drawn : slot.items;
  const id = choices[look.turn % choices.length];
  const any = slot.tag && slot.items.length !== 1 ? `Any ${kind(slot.tag)}` : null;
  if (!id)
    return (
      <span className="slot" title={any ?? undefined}>
        <b>{kind(slot.tag ?? "?:?").slice(0, 2)}</b>
      </span>
    );
  const title = any ? `${any}: ${nameOf(look, id)}` : nameOf(look, id);
  return (
    <button className="slot" title={title} aria-label={title} onClick={() => look.choose(id)}>
      <Picture look={look} id={id} />
    </button>
  );
}

function Card({ look, recipe }: { look: Look; recipe: Recipe }) {
  const made = nameOf(look, recipe.makes);
  const any = [...new Set(recipe.slots.flatMap((s) => (s?.tag && s.items.length !== 1 ? [kind(s.tag)] : [])))];
  return (
    <li className="recipe-card">
      <h3>
        {stationName(recipe.station)}
        {recipe.shapeless && <small> in any order</small>}
      </h3>
      <div className="recipe-row">
        <div className={recipe.station === "crafting" ? "slots table" : "slots"}>
          {recipe.slots.map((slot, i) => (
            <Place key={i} look={look} slot={slot} />
          ))}
        </div>
        <Glyph name="forward" />
        <span className="made">
          <button className="slot" title={made} aria-label={made} onClick={() => look.choose(recipe.makes)}>
            <Picture look={look} id={recipe.makes} />
            {recipe.count > 1 && <i>{recipe.count}</i>}
          </button>
          <small>{made}</small>
        </span>
      </div>
      {any.length > 0 && <p>Takes any {any.join(" and any ")}.</p>}
    </li>
  );
}

/** How to craft any item of the game, or of a pack with its mods. */
export function RecipePage(props: { packs: Pack[]; onBack: () => void; onError: (error: unknown) => void }) {
  const { packs, onError } = props;
  const [pack, setPack] = useState<string | null>(() => packs.find((p) => p.id === lastPack())?.id ?? null);
  const [book, setBook] = useState<Book | null>(null);
  const [failed, setFailed] = useState<string | null>(null);
  const [search, setSearch] = useState("");
  /** The items looked at, the one on screen last. */
  const [seen, setSeen] = useState<string[]>([]);
  const [recipes, setRecipes] = useState<(RecipesOf & { id: string }) | null>(null);
  const [icons, setIcons] = useState<Record<string, string>>({});
  const [turn, setTurn] = useState(0);
  const asked = useRef(new Set<string>());

  useEffect(() => {
    let gone = false;
    setBook(null);
    setFailed(null);
    setRecipes(null);
    setIcons({});
    asked.current = new Set();
    invoke<Book>("recipe_book", { pack }).then(
      (found) => !gone && setBook(found),
      (error) => !gone && setFailed(String(error)),
    );
    return () => {
      gone = true;
    };
  }, [pack]);

  const byId = useMemo(() => new Map(book?.items.map((i) => [i.id, i])), [book]);
  const found = useMemo(() => matching(book?.items ?? [], search), [book, search]);
  const chosen = seen.at(-1);
  const item = chosen ? byId.get(chosen) : undefined;

  useEffect(() => {
    if (!book || !item) return;
    let gone = false;
    invoke<RecipesOf>("recipes_of", { pack, item: item.id }).then(
      (of) => !gone && setRecipes({ ...of, id: item.id }),
      (error) => !gone && onError(error),
    );
    return () => {
      gone = true;
    };
  }, [book, item, pack, onError]);

  const shown = recipes && recipes.id === item?.id ? recipes : null;

  // Pictures for what is on screen, as far as they aren't there yet.
  useEffect(() => {
    if (!book) return;
    const ids = [...found.map((i) => i.id), ...(item ? [item.id] : [])];
    for (const recipe of [...(shown?.makes ?? []), ...(shown?.uses ?? [])]) {
      ids.push(recipe.makes, ...recipe.slots.flatMap((s) => s?.items ?? []));
    }
    const wanted = [...new Set(ids)].filter((id) => !asked.current.has(id));
    if (!wanted.length) return;
    const mine = asked.current;
    wanted.forEach((id) => mine.add(id));
    invoke<ItemIcons>("recipe_icons", { pack, ids: wanted })
      .then(drawItems)
      .then((drawn) => asked.current === mine && setIcons((all) => ({ ...all, ...drawn })))
      // Without pictures, the names still say what goes where.
      .catch(() => {});
  }, [book, found, item, shown, pack]);

  useEffect(() => {
    const timer = setInterval(() => setTurn((n) => n + 1), 1500);
    return () => clearInterval(timer);
  }, []);

  // What is chosen starts at its top, also when it was chosen far down.
  const top = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (top.current && top.current.getBoundingClientRect().top < 0) top.current.scrollIntoView();
  }, [chosen]);

  const choose = useCallback((id: string) => setSeen((all) => (all.at(-1) === id ? all : [...all, id])), []);
  const look: Look = { item: (id) => byId.get(id), icons, turn, choose };
  const before = seen.at(-2);

  return (
    <main>
      <ToolHead title="Recipes" onBack={props.onBack} />
      <div className="tool-options recipe-options">
        <select
          aria-label="Recipes of"
          value={pack ?? ""}
          onChange={(e) => {
            setPack(e.target.value || null);
            setSeen([]);
          }}
        >
          <option value="">Minecraft without mods</option>
          {packs.map((p) => (
            <option key={p.id} value={p.id}>
              {p.name}
            </option>
          ))}
        </select>
        <input
          className="wide"
          type="search"
          aria-label="Search items"
          placeholder="Search for an item or a mod"
          value={search}
          onChange={(e) => setSearch(e.target.value)}
          autoFocus
        />
        {book && <span className="recipe-version">Minecraft {book.minecraft}</span>}
      </div>
      {failed ? (
        <p className="error">{failed}</p>
      ) : !book ? (
        <p className="hint">Reading the recipes…</p>
      ) : (
        <div className="recipe-split">
          <ul className="recipe-list">
            {found.map((i) => (
              <li key={i.id}>
                <button aria-pressed={i.id === item?.id} onClick={() => choose(i.id)}>
                  <span className="slot">
                    <Picture look={look} id={i.id} />
                  </span>
                  <span>
                    {i.name}
                    <small>{i.from}</small>
                  </span>
                </button>
              </li>
            ))}
            {!found.length && <li className="none">Nothing has that name.</li>}
          </ul>
          {!item ? (
            <p className="hint">Choose an item to see how to craft it.</p>
          ) : (
            <div className="recipe-shown" key={item.id} ref={top}>
              {before && byId.has(before) && (
                <button className="quiet" onClick={() => setSeen((all) => all.slice(0, -1))}>
                  <Glyph name="back" />
                  {byId.get(before)!.name}
                </button>
              )}
              <h2>{item.name}</h2>
              {shown && (
                <>
                  {shown.makes.length ? (
                    <ul className="recipe-cards">
                      {shown.makes.map((recipe, i) => (
                        <Card key={i} look={look} recipe={recipe} />
                      ))}
                    </ul>
                  ) : (
                    <p className="empty">
                      It can't be crafted. You find it in the world, get it from a creature or trade for it.
                    </p>
                  )}
                  {shown.uses.length > 0 && (
                    <>
                      <h2 className="tool-group">Used to make</h2>
                      <ul className="recipe-cards">
                        {shown.uses.map((recipe, i) => (
                          <Card key={i} look={look} recipe={recipe} />
                        ))}
                      </ul>
                      {shown.uses_total > shown.uses.length && (
                        <p className="hint">
                          And {shown.uses_total - shown.uses.length} more.
                        </p>
                      )}
                    </>
                  )}
                </>
              )}
            </div>
          )}
        </div>
      )}
    </main>
  );
}
