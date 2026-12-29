//! What can be crafted, read from the game and from the mods of a pack. None of it
//! comes with the app.

use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    fs::File,
    io::{Cursor, Read, Seek},
    path::{Path, PathBuf},
};

use serde::Serialize;
use serde_json::Value;
use zip::ZipArchive;

use crate::{Api, Error, Loader, Result, block_models::newest_jar, jar};

/// The vanilla language file is half of one of these.
const MAX_BYTES: u64 = 8 * 1024 * 1024;
const MAX_JAR_BYTES: u64 = 256 * 1024 * 1024;
/// Mods carry mods, and tags and models build on each other.
const MAX_DEPTH: usize = 6;
/// As many of a tag as are worth taking turns showing.
const MAX_CHOICES: usize = 24;
/// Sticks and planks are in hundreds of recipes.
const MAX_USES: usize = 40;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct RecipeItem {
    pub id: String,
    pub name: String,
    /// The mod it is from, or Minecraft.
    pub from: String,
    pub craftable: bool,
}

/// What may go in one place of a recipe.
#[derive(Debug, Clone, Default, Serialize, PartialEq, Eq)]
pub struct Slot {
    pub items: Vec<String>,
    /// Set when the recipe takes any of a kind, such as any planks.
    pub tag: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Recipe {
    /// `crafting`, `smelting` and so on, or what a mod calls its own, as `create:mixing`.
    pub station: String,
    /// Nine places for crafting at a table, else what goes in.
    pub slots: Vec<Option<Slot>>,
    /// The places don't matter.
    pub shapeless: bool,
    pub makes: String,
    pub count: u64,
}

#[derive(Debug, Default, Serialize)]
pub struct RecipesOf {
    pub makes: Vec<Recipe>,
    pub uses: Vec<Recipe>,
    /// How many there are, which may be more than are in `uses`.
    pub uses_total: usize,
}

/// What it takes to draw some items. Names are as the game writes them, without `minecraft:`.
#[derive(Debug, Default, Serialize)]
pub struct ItemIcons {
    /// The model of each item.
    pub items: HashMap<String, String>,
    pub models: HashMap<String, Value>,
    /// PNG.
    pub textures: HashMap<String, Vec<u8>>,
}

/// A jar, or a jar inside one.
struct Source {
    file: PathBuf,
    inside: Vec<String>,
}

pub struct RecipeBook {
    pub minecraft: String,
    pub items: Vec<RecipeItem>,
    recipes: Vec<Recipe>,
    sources: Vec<Source>,
    /// Which source has each model and picture.
    assets: HashMap<String, usize>,
}

impl Api {
    /// The unmodified game of one version: the launcher's, or else Packyard's own copy.
    pub async fn game_jar(&self, launcher: &Path, own: &Path, minecraft: &str) -> Result<PathBuf> {
        let safe = !minecraft.contains(['/', '\\']) && !minecraft.contains("..");
        if !safe {
            return Err(Error::msg("That isn't a Minecraft version"));
        }
        let played = launcher
            .join("versions")
            .join(minecraft)
            .join(format!("{minecraft}.jar"));
        if played.is_file() {
            return Ok(played);
        }
        // Not under `versions`, where the other tools look for the newest game.
        let kept = own.join("recipes").join(format!("{minecraft}.jar"));
        if !kept.is_file() {
            self.minecraft_jar(minecraft, &kept).await?;
        }
        Ok(kept)
    }
}

/// The game of the newest release in a game folder, and its version.
pub fn newest_game(folder: &Path) -> Option<(String, PathBuf)> {
    let jar = newest_jar(&folder.join("versions"))?;
    Some((jar.file_stem()?.to_str()?.to_owned(), jar))
}

/// Everything that the reading of the jars collects.
#[derive(Default)]
struct Reading {
    sources: Vec<Source>,
    assets: HashMap<String, usize>,
    names: HashMap<String, String>,
    /// Block names, for what has no item name of its own.
    block_names: HashMap<String, String>,
    recipes: BTreeMap<String, Value>,
    tags: HashMap<String, Vec<String>>,
}

impl RecipeBook {
    /// `mods` is the mods folder of a pack, or nothing for only the game itself.
    pub fn read(game: &Path, minecraft: &str, loader: Loader, mods: Option<&Path>) -> Result<Self> {
        if !has_recipe_files(minecraft) {
            return Err(Error::msg(
                "Recipes can be shown for Minecraft 1.13 and newer",
            ));
        }
        let new = is_new(minecraft);
        let mut reading = Reading::default();
        let mut zip = ZipArchive::new(File::open(game)?)?;
        reading.add(
            &mut zip,
            Source {
                file: game.to_owned(),
                inside: Vec::new(),
            },
            new,
        );
        let mut files: Vec<PathBuf> = mods
            .and_then(|folder| std::fs::read_dir(folder).ok())
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.extension().is_some_and(|e| e == "jar"))
            .collect();
        files.sort();
        let mut mod_names = HashMap::new();
        for file in files {
            // One broken mod doesn't hide what the others have.
            let Ok(Ok(mut zip)) = File::open(&file).map(ZipArchive::new) else {
                continue;
            };
            for one in jar::read(&file, loader).unwrap_or_default() {
                let name = mod_names.entry(one.id).or_insert_with(|| one.name.clone());
                if !one.nested {
                    *name = one.name;
                }
            }
            reading.add_with_nested(&mut zip, &file, Vec::new(), new);
        }
        Ok(reading.finish(minecraft, &mod_names))
    }

    pub fn recipes_of(&self, id: &str) -> RecipesOf {
        let makes = self.recipes.iter().filter(|r| r.makes == id);
        let mut uses = self.recipes.iter().filter(|r| {
            r.slots
                .iter()
                .flatten()
                .any(|slot| slot.items.iter().any(|item| item == id))
        });
        let shown: Vec<Recipe> = uses.by_ref().take(MAX_USES).cloned().collect();
        RecipesOf {
            makes: makes.cloned().collect(),
            uses_total: shown.len() + uses.count(),
            uses: shown,
        }
    }

    pub fn icons(&self, ids: &[String]) -> ItemIcons {
        let mut found = ItemIcons::default();
        let mut open = Open {
            book: self,
            zips: HashMap::new(),
        };
        let mut wanted = Vec::new();
        for id in ids {
            let (space, path) = split(id);
            // Newer games say in a file of its own which model an item has.
            let model = open
                .json(&format!("assets/{space}/items/{path}.json"))
                .and_then(|file| first_model(&file))
                .unwrap_or_else(|| short(&format!("{space}:item/{path}")));
            // Chests and beds are drawn from their own pictures, not from a model.
            if let Some(kind) = match path {
                "chest" => Some("normal"),
                "trapped_chest" => Some("trapped"),
                "ender_chest" => Some("ender"),
                _ => None,
            } {
                open.picture(&format!("entity/chest/{kind}"), &mut found);
            }
            if let Some(colour) = path.strip_suffix("_bed") {
                open.picture(&format!("entity/bed/{colour}"), &mut found);
            }
            wanted.push(model.clone());
            found.items.insert(id.clone(), model);
        }
        let mut pictures = BTreeSet::new();
        for _ in 0..16 {
            for name in std::mem::take(&mut wanted) {
                if found.models.contains_key(&name) {
                    continue;
                }
                let (space, path) = split(&name);
                let Some(model) = open.json(&format!("assets/{space}/models/{path}.json")) else {
                    continue;
                };
                if let Some(parent) = model["parent"].as_str() {
                    wanted.push(short(parent));
                }
                if let Some(all) = model["textures"].as_object() {
                    let names = all
                        .values()
                        .filter_map(|t| t.as_str().or(t["sprite"].as_str()));
                    pictures.extend(names.filter(|n| !n.starts_with('#')).map(short));
                }
                found.models.insert(name, model);
            }
        }
        for name in pictures {
            open.picture(&name, &mut found);
        }
        found
    }
}

/// The jars that are open while icons are read, so that each is read only once.
struct Open<'a> {
    book: &'a RecipeBook,
    zips: HashMap<usize, Option<ZipArchive<Cursor<Vec<u8>>>>>,
}

impl Open<'_> {
    fn bytes(&mut self, path: &str) -> Option<Vec<u8>> {
        let at = *self.book.assets.get(path)?;
        let book = self.book;
        let zip = self.zips.entry(at).or_insert_with(|| {
            let source = &book.sources[at];
            let mut data = std::fs::read(&source.file).ok()?;
            for name in &source.inside {
                let mut zip = ZipArchive::new(Cursor::new(data)).ok()?;
                data = read(&mut zip, name, MAX_JAR_BYTES)?;
            }
            ZipArchive::new(Cursor::new(data)).ok()
        });
        read(zip.as_mut()?, path, MAX_BYTES)
    }

    fn json(&mut self, path: &str) -> Option<Value> {
        serde_json::from_slice(&self.bytes(path)?).ok()
    }

    fn picture(&mut self, name: &str, found: &mut ItemIcons) {
        let (space, path) = split(name);
        if let Some(data) = self.bytes(&format!("assets/{space}/textures/{path}.png")) {
            found.textures.insert(name.to_owned(), data);
        }
    }
}

impl Reading {
    fn add_with_nested<R: Read + Seek>(
        &mut self,
        zip: &mut ZipArchive<R>,
        file: &Path,
        inside: Vec<String>,
        new: bool,
    ) {
        if inside.len() < MAX_DEPTH {
            for name in names(zip) {
                let nested = (name.starts_with("META-INF/jars/")
                    || name.starts_with("META-INF/jarjar/"))
                    && name.ends_with(".jar");
                if !nested {
                    continue;
                }
                let Some(data) = read(zip, &name, MAX_JAR_BYTES) else {
                    continue;
                };
                if let Ok(mut inner) = ZipArchive::new(Cursor::new(data)) {
                    let mut chain = inside.clone();
                    chain.push(name);
                    self.add_with_nested(&mut inner, file, chain, new);
                }
            }
        }
        let source = Source {
            file: file.to_owned(),
            inside,
        };
        self.add(zip, source, new);
    }

    fn add<R: Read + Seek>(&mut self, zip: &mut ZipArchive<R>, source: Source, new: bool) {
        let at = self.sources.len();
        self.sources.push(source);
        // Before 1.21 the folders had an s at the end.
        let (recipes, items) = if new {
            ("recipe", "item")
        } else {
            ("recipes", "items")
        };
        for name in names(zip) {
            let parts: Vec<&str> = name.splitn(4, '/').collect();
            let [top, space, kind, rest] = parts[..] else {
                continue;
            };
            if top == "assets" {
                if matches!(kind, "items" | "models" | "textures") {
                    self.assets.insert(name, at);
                } else if kind == "lang" && rest == "en_us.json" {
                    self.language(zip, &name);
                }
            } else if top == "data" && kind == recipes {
                if let Some(path) = rest.strip_suffix(".json")
                    && let Some(recipe) = json(zip, &name)
                {
                    self.recipes.insert(format!("{space}:{path}"), recipe);
                }
            } else if top == "data"
                && kind == "tags"
                && let Some(path) = rest
                    .strip_prefix(items)
                    .and_then(|p| p.strip_prefix('/'))
                    .and_then(|p| p.strip_suffix(".json"))
                && let Some(tag) = json(zip, &name)
            {
                let values = self.tags.entry(format!("{space}:{path}")).or_default();
                if tag["replace"] == true {
                    values.clear();
                }
                for value in tag["values"].as_array().into_iter().flatten() {
                    if let Some(value) = value.as_str().or(value["id"].as_str()) {
                        values.push(match value.strip_prefix('#') {
                            Some(tag) => format!("#{}", long(tag)),
                            None => long(value),
                        });
                    }
                }
            }
        }
    }

    fn language<R: Read + Seek>(&mut self, zip: &mut ZipArchive<R>, name: &str) {
        let Some(Value::Object(all)) = json(zip, name) else {
            return;
        };
        for (key, text) in all {
            let parts: Vec<&str> = key.split('.').collect();
            let (&[kind @ ("item" | "block"), space, path], Some(text)) =
                (&parts[..], text.as_str())
            else {
                continue;
            };
            let names = if kind == "item" {
                &mut self.names
            } else {
                &mut self.block_names
            };
            names.insert(format!("{space}:{path}"), text.to_owned());
        }
    }

    fn finish(self, minecraft: &str, mod_names: &HashMap<String, String>) -> RecipeBook {
        let mut names = self.block_names;
        names.extend(self.names);
        // The namespaces of what is there, to leave out recipes for absent mods.
        let spaces: HashSet<&str> = names
            .keys()
            .map(|id| split(id).0)
            .chain(mod_names.keys().map(String::as_str))
            .chain(["minecraft"])
            .collect();
        let mut tags = HashMap::new();
        let mut recipes: Vec<Recipe> = self
            .recipes
            .values()
            .filter_map(|file| applicable(file, mod_names))
            .filter_map(|file| {
                parse(file, &mut |tag| {
                    let mut items = resolve(tag, &self.tags, &mut tags);
                    if let Some(usual) = usual(tag, &names)
                        && !items.contains(&usual)
                    {
                        items.insert(0, usual);
                    }
                    items
                })
            })
            .filter(|r| spaces.contains(split(&r.makes).0))
            .collect();
        // Tables first, then what else there is.
        recipes.sort_by_cached_key(|r| (rank(&r.station), r.station.clone()));

        let mut ids: BTreeSet<&str> = BTreeSet::new();
        for recipe in &recipes {
            ids.insert(&recipe.makes);
            for slot in recipe.slots.iter().flatten() {
                ids.extend(slot.items.iter().map(String::as_str));
            }
        }
        // Items without a recipe can be found too. Blocks that can't be held have no model.
        ids.extend(names.keys().map(String::as_str).filter(|id| {
            let (space, path) = split(id);
            self.assets
                .contains_key(&format!("assets/{space}/items/{path}.json"))
                || self
                    .assets
                    .contains_key(&format!("assets/{space}/models/item/{path}.json"))
        }));
        let made: HashSet<&str> = recipes.iter().map(|r| r.makes.as_str()).collect();
        let mut items: Vec<RecipeItem> = ids
            .into_iter()
            .map(|id| {
                let space = split(id).0;
                RecipeItem {
                    id: id.to_owned(),
                    name: names.get(id).cloned().unwrap_or_else(|| pretty(id)),
                    from: match mod_names.get(space) {
                        Some(name) => name.clone(),
                        None => pretty(space),
                    },
                    craftable: made.contains(id),
                }
            })
            .collect();
        items.sort_by_cached_key(|item| (item.name.to_lowercase(), item.id.clone()));
        RecipeBook {
            minecraft: minecraft.to_owned(),
            items,
            recipes,
            sources: self.sources,
            assets: self.assets,
        }
    }
}

/// Forge and NeoForge fill their shared tags themselves, not through a mod, so the game's
/// own item is found by name: `c:ingots/iron` holds the iron ingot.
fn usual(tag: &str, names: &HashMap<String, String>) -> Option<String> {
    let (space, path) = split(tag);
    if !matches!(space, "c" | "forge") {
        return None;
    }
    let (kind, of) = path.split_once('/').unwrap_or((path, ""));
    let one = kind.strip_suffix('s').unwrap_or(kind);
    let choices = match (kind, of) {
        ("rods", "wooden") => vec!["stick".to_owned()],
        ("chests", "wooden") => vec!["chest".to_owned()],
        ("glass" | "glass_blocks", "" | "colorless") => vec!["glass".to_owned()],
        ("storage_blocks", of) => vec![format!("{of}_block")],
        (_, "") => vec![kind.to_owned(), one.to_owned()],
        (_, of) => vec![format!("{of}_{one}"), of.to_owned()],
    };
    choices
        .into_iter()
        .map(|path| format!("minecraft:{path}"))
        .find(|id| names.contains_key(id))
}

fn rank(station: &str) -> u8 {
    match station {
        "crafting" => 0,
        "smithing" => 1,
        "smelting" => 2,
        "blasting" | "smoking" | "campfire" => 3,
        "stonecutting" => 4,
        _ => 5,
    }
}

/// The recipe in a file, unless it is only for mods that aren't there.
fn applicable<'a>(file: &'a Value, mods: &HashMap<String, String>) -> Option<&'a Value> {
    if file["type"]
        .as_str()
        .is_some_and(|t| t.ends_with(":conditional"))
    {
        let choices = file["recipes"].as_array()?;
        let first = choices.iter().find(|c| holds_all(&c["conditions"], mods))?;
        return Some(&first["recipe"]);
    }
    [
        "conditions",
        "neoforge:conditions",
        "forge:conditions",
        "fabric:load_conditions",
    ]
    .iter()
    .all(|key| holds_all(&file[key], mods))
    .then_some(file)
}

fn holds_all(conditions: &Value, mods: &HashMap<String, String>) -> bool {
    conditions
        .as_array()
        .into_iter()
        .flatten()
        .all(|c| holds(c, mods) != Some(false))
}

/// Nothing for what Packyard can't know.
fn holds(condition: &Value, mods: &HashMap<String, String>) -> Option<bool> {
    let kind = condition["type"]
        .as_str()
        .or(condition["condition"].as_str())?;
    let has = |id: &Value| {
        id.as_str()
            .is_some_and(|id| id == "minecraft" || mods.contains_key(id))
    };
    let values = || condition["values"].as_array().into_iter().flatten();
    match split(kind).1 {
        "mod_loaded" => Some(has(&condition["modid"])),
        "all_mods_loaded" => Some(values().all(has)),
        "any_mods_loaded" => Some(values().any(has)),
        "false" | "never" => Some(false),
        "not" => holds(&condition["value"], mods).map(|held| !held),
        _ => None,
    }
}

/// `tag` gives the items of a tag.
fn parse(file: &Value, tag: &mut dyn FnMut(&str) -> Vec<String>) -> Option<Recipe> {
    let kind = long(file["type"].as_str()?);
    let (space, path) = split(&kind);
    let (result, count) = result(file)?;
    let mut slot = |value: &Value| slot(value, tag);
    let mut shapeless = false;
    let (station, slots) = match (space, path) {
        ("minecraft", "crafting_shaped") | ("forge" | "neoforge", "shaped") => {
            let mut slots = vec![None; 9];
            for (row, line) in file["pattern"].as_array()?.iter().take(3).enumerate() {
                for (column, key) in line.as_str()?.chars().take(3).enumerate() {
                    if key != ' ' {
                        slots[row * 3 + column] = Some(slot(&file["key"][key.to_string()])?);
                    }
                }
            }
            ("crafting", slots)
        }
        ("minecraft", "crafting_shapeless" | "crafting_transmute") => {
            shapeless = true;
            let mut slots: Vec<Option<Slot>> = match file["ingredients"].as_array() {
                Some(all) => all.iter().take(9).map(&mut slot).collect(),
                None => vec![slot(&file["input"]), slot(&file["material"])],
            };
            slots.resize(9, None);
            ("crafting", slots)
        }
        ("minecraft", "smelting" | "blasting" | "smoking" | "stonecutting") => {
            (path, vec![slot(&file["ingredient"])])
        }
        ("minecraft", "campfire_cooking") => ("campfire", vec![slot(&file["ingredient"])]),
        ("minecraft", "smithing_transform") => (
            "smithing",
            ["template", "base", "addition"]
                .iter()
                .map(|key| slot(&file[key]))
                .collect(),
        ),
        _ => {
            // A mod's own kind. Most name what goes in one of these ways.
            let mut slots = Vec::new();
            for key in [
                "base",
                "addition",
                "input",
                "inputs",
                "ingredient",
                "ingredients",
            ] {
                match &file[key] {
                    Value::Null => {}
                    Value::Array(all) => slots.extend(all.iter().map(&mut slot)),
                    one => slots.push(slot(one)),
                }
            }
            slots.retain(Option::is_some);
            slots.truncate(16);
            (kind.as_str(), slots)
        }
    };
    slots.iter().any(Option::is_some).then(|| Recipe {
        station: station.to_owned(),
        slots,
        shapeless,
        makes: result,
        count,
    })
}

/// What a recipe makes, and how many.
fn result(file: &Value) -> Option<(String, u64)> {
    let value = ["result", "results", "output", "outputs"]
        .iter()
        .map(|key| &file[key])
        .find(|value| !value.is_null())?;
    let one = value.as_array().map_or(Some(value), |all| all.first())?;
    let stack = [&one["item"], &one["stack"]]
        .into_iter()
        .find(|v| v.is_object())
        .unwrap_or(one);
    let id = stack
        .as_str()
        .or(stack["id"].as_str())
        .or(stack["item"].as_str())?;
    let count = stack["count"]
        .as_u64()
        .or(one["count"].as_u64())
        .or(file["count"].as_u64())
        .unwrap_or(1);
    Some((long(id), count))
}

/// An ingredient, in any of the ways that games and mods write one.
fn slot(value: &Value, tag: &mut dyn FnMut(&str) -> Vec<String>) -> Option<Slot> {
    let mut found = Slot::default();
    gather(value, tag, &mut found, 0);
    let mut seen = HashSet::new();
    found.items.retain(|item| seen.insert(item.clone()));
    found.items.truncate(MAX_CHOICES);
    (!found.items.is_empty() || found.tag.is_some()).then_some(found)
}

fn gather(value: &Value, tag: &mut dyn FnMut(&str) -> Vec<String>, into: &mut Slot, depth: usize) {
    let mut add_tag = |name: &str, into: &mut Slot| {
        let name = long(name);
        into.items.extend(tag(&name));
        into.tag.get_or_insert(name);
    };
    match value {
        Value::String(text) => match text.strip_prefix('#') {
            Some(name) => add_tag(name, into),
            None => into.items.push(long(text)),
        },
        Value::Array(all) if depth < MAX_DEPTH => {
            all.iter().for_each(|v| gather(v, tag, into, depth + 1));
        }
        Value::Object(all) if depth < MAX_DEPTH => {
            if let Some(name) = all.get("tag").and_then(Value::as_str) {
                add_tag(name, into);
            } else if let Some(id) = ["item", "id"].iter().find_map(|k| all.get(*k)?.as_str()) {
                into.items.push(long(id));
            } else {
                for key in ["ingredient", "base", "children", "items"] {
                    if let Some(inner) = all.get(key) {
                        gather(inner, tag, into, depth + 1);
                    }
                }
            }
        }
        _ => {}
    }
}

fn resolve(
    tag: &str,
    tags: &HashMap<String, Vec<String>>,
    done: &mut HashMap<String, Vec<String>>,
) -> Vec<String> {
    if let Some(items) = done.get(tag) {
        return items.clone();
    }
    // Set first, so that tags that name each other end.
    done.insert(tag.to_owned(), Vec::new());
    let mut items = Vec::new();
    let mut seen = HashSet::new();
    for value in tags.get(tag).into_iter().flatten() {
        let more = match value.strip_prefix('#') {
            Some(inner) => resolve(inner, tags, done),
            None => vec![value.clone()],
        };
        items.extend(more.into_iter().filter(|item| seen.insert(item.clone())));
    }
    done.insert(tag.to_owned(), items.clone());
    items
}

/// The first model that an item's file names.
fn first_model(value: &Value) -> Option<String> {
    match value {
        Value::Object(all) => {
            if all.get("type").and_then(Value::as_str) == Some("minecraft:special") {
                return all.get("base")?.as_str().map(short);
            }
            match all.get("model").and_then(Value::as_str) {
                Some(model) => Some(short(model)),
                // What an item looks like by itself comes before its other looks.
                None => [
                    "model", "fallback", "on_false", "cases", "entries", "models",
                ]
                .iter()
                .filter_map(|key| all.get(*key))
                .find_map(first_model),
            }
        }
        Value::Array(all) => all.iter().find_map(first_model),
        _ => None,
    }
}

fn long(id: &str) -> String {
    if id.contains(':') {
        id.to_owned()
    } else {
        format!("minecraft:{id}")
    }
}

fn short(id: &str) -> String {
    id.strip_prefix("minecraft:").unwrap_or(id).to_owned()
}

fn split(id: &str) -> (&str, &str) {
    id.split_once(':').unwrap_or(("minecraft", id))
}

/// `create:andesite_alloy` as Andesite Alloy.
fn pretty(id: &str) -> String {
    let path = split(id).1;
    let path = if id.contains(':') { path } else { id };
    path.rsplit('/')
        .next()
        .unwrap_or(path)
        .split('_')
        .map(|word| {
            let mut letters = word.chars();
            match letters.next() {
                Some(first) => first.to_uppercase().chain(letters).collect(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn minor(minecraft: &str) -> Option<(u32, u32)> {
    let mut parts = minecraft.split(['.', '-']);
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next().and_then(|n| n.parse().ok()).unwrap_or(0);
    Some((major, minor))
}

/// Snapshots such as `25w03a` count as the newest.
fn has_recipe_files(minecraft: &str) -> bool {
    minor(minecraft).is_none_or(|v| v >= (1, 13))
}

fn is_new(minecraft: &str) -> bool {
    minor(minecraft).is_none_or(|v| v >= (1, 21))
}

fn names<R: Read + Seek>(zip: &ZipArchive<R>) -> Vec<String> {
    zip.file_names()
        .filter_map(|n| Some(n.ok()?.into_owned()))
        .collect()
}

fn read<R: Read + Seek>(zip: &mut ZipArchive<R>, name: &str, limit: u64) -> Option<Vec<u8>> {
    let mut data = Vec::new();
    let entry = zip.by_name(name).ok()?;
    entry.take(limit + 1).read_to_end(&mut data).ok()?;
    (data.len() as u64 <= limit).then_some(data)
}

fn json<R: Read + Seek>(zip: &mut ZipArchive<R>, name: &str) -> Option<Value> {
    serde_json::from_slice(&read(zip, name, MAX_BYTES)?).ok()
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use zip::{ZipWriter, write::SimpleFileOptions};

    use super::*;

    fn jar(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        for (name, data) in files {
            zip.start_file(*name, SimpleFileOptions::default()).unwrap();
            zip.write_all(data).unwrap();
        }
        zip.finish().unwrap().into_inner()
    }

    #[test]
    fn reads_the_recipes_of_the_game_and_of_mods() {
        let folder = tempfile::tempdir().unwrap();
        let game = folder.path().join("game.jar");
        std::fs::write(
            &game,
            jar(&[
                (
                    "assets/minecraft/lang/en_us.json",
                    br#"{"item.minecraft.stick":"Stick","block.minecraft.oak_planks":"Oak Planks","block.minecraft.fire":"Fire","item.minecraft.stick.desc":"no"}"#,
                ),
                ("assets/minecraft/models/item/stick.json", br#"{"parent":"item/generated","textures":{"layer0":"item/stick"}}"#),
                ("assets/minecraft/textures/item/stick.png", b"a stick"),
                (
                    "data/minecraft/recipe/stick.json",
                    br##"{"type":"minecraft:crafting_shaped","pattern":["#","#"],"key":{"#":"#minecraft:planks"},"result":{"id":"minecraft:stick","count":4}}"##,
                ),
                ("data/minecraft/tags/item/planks.json", br#"{"values":["minecraft:oak_planks"]}"#),
            ]),
        )
        .unwrap();
        let inner = jar(&[
            (
                "data/minecraft/tags/item/planks.json",
                br#"{"values":["gears:steel_planks"]}"#,
            ),
            (
                "assets/gears/lang/en_us.json",
                br#"{"item.gears.cog":"Cog","block.gears.steel_planks":"Steel Planks"}"#,
            ),
            ("assets/gears/textures/item/cog.png", b"a cog"),
        ]);
        let mods = folder.path().join("mods");
        std::fs::create_dir(&mods).unwrap();
        std::fs::write(
            mods.join("gears.jar"),
            jar(&[
                ("fabric.mod.json", br#"{"id":"gears","name":"Gear Works","version":"1"}"#),
                ("META-INF/jars/inner.jar", &inner),
                (
                    "data/gears/recipe/cog.json",
                    br#"{"type":"gears:pressing","ingredients":[{"item":"minecraft:stick"}],"results":[{"item":"gears:cog","count":2}]}"#,
                ),
                (
                    "data/gears/recipe/compat.json",
                    br#"{"type":"minecraft:smelting","neoforge:conditions":[{"type":"neoforge:mod_loaded","modid":"absent"}],"ingredient":"gears:cog","result":"minecraft:stick"}"#,
                ),
                ("assets/gears/models/item/cog.json", br#"{"parent":"item/generated","textures":{"layer0":"gears:item/cog"}}"#),
            ]),
        )
        .unwrap();
        std::fs::write(mods.join("broken.jar"), "not a jar").unwrap();

        let book = RecipeBook::read(&game, "1.21.1", Loader::Fabric, Some(&mods)).unwrap();
        let named: Vec<_> = book
            .items
            .iter()
            .map(|i| (i.name.as_str(), i.from.as_str(), i.craftable))
            .collect();
        // Fire can't be held, so it isn't listed.
        assert_eq!(
            named,
            [
                ("Cog", "Gear Works", true),
                ("Oak Planks", "Minecraft", false),
                ("Steel Planks", "Gear Works", false),
                ("Stick", "Minecraft", true),
            ]
        );

        let stick = book.recipes_of("minecraft:stick");
        assert_eq!(stick.makes.len(), 1);
        assert_eq!(stick.makes[0].count, 4);
        let top = stick.makes[0].slots[0].as_ref().unwrap();
        assert_eq!(top.tag.as_deref(), Some("minecraft:planks"));
        assert_eq!(top.items, ["minecraft:oak_planks", "gears:steel_planks"]);
        assert_eq!(stick.makes[0].slots[3].as_ref(), Some(top));
        assert!(stick.makes[0].slots[1].is_none());
        assert_eq!(stick.uses_total, 1);
        assert_eq!(stick.uses[0].station, "gears:pressing");

        let icons = book.icons(&["minecraft:stick".into(), "gears:cog".into()]);
        assert_eq!(icons.items["gears:cog"], "gears:item/cog");
        assert_eq!(icons.textures["item/stick"], b"a stick");
        // From the jar inside the mod.
        assert_eq!(icons.textures["gears:item/cog"], b"a cog");

        let names = HashMap::from([("minecraft:iron_ingot".to_owned(), String::new())]);
        assert_eq!(
            usual("c:ingots/iron", &names).as_deref(),
            Some("minecraft:iron_ingot")
        );
        assert_eq!(usual("c:ingots/tin", &names), None);
        assert!(RecipeBook::read(&game, "1.12.2", Loader::Forge, None).is_err());
    }
}
