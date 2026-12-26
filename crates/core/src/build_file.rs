//! Reads a build someone saved in a file, to look at it and to count what it takes.
//! Litematica (`.litematic`), WorldEdit (`.schem`) and structure blocks (`.nbt`).

use std::{collections::BTreeMap, path::Path};

use serde::Serialize;

use crate::{
    Error, Result,
    nbt::{Nbt, unzipped},
};

/// More room than this isn't a build anyone places by hand.
const MAX_CELLS: usize = 16 << 20;
/// The most that is drawn. A bigger build still gets its list.
const MAX_SHOWN: usize = 2 << 20;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Build {
    pub name: String,
    /// Wide, high and long.
    pub size: [usize; 3],
    /// Block names without `minecraft:`. The first is air.
    pub palette: Vec<String>,
    /// Places in the palette, by layer, then row, then column. Empty when the
    /// build is too big to draw.
    pub blocks: Vec<u16>,
    pub materials: Vec<Material>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Material {
    pub item: String,
    pub count: u64,
    /// How many go in one slot.
    pub stack: u32,
}

/// A kind of block as the file has it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct State {
    name: String,
    properties: BTreeMap<String, String>,
}

impl State {
    fn new(name: &str, properties: BTreeMap<String, String>) -> Self {
        let name = name.strip_prefix("minecraft:").unwrap_or(name).to_owned();
        Self { name, properties }
    }

    /// From a compound with `Name` and `Properties`.
    fn read(tag: &Nbt) -> Option<Self> {
        let mut properties = BTreeMap::new();
        if let Some(Nbt::Compound(all)) = tag.get("Properties") {
            for (key, value) in all {
                if let Nbt::Text(value) = value {
                    properties.insert(key.clone(), value.clone());
                }
            }
        }
        Some(Self::new(tag.text("Name")?, properties))
    }

    /// From `oak_stairs[facing=east,half=bottom]`.
    fn parse(text: &str) -> Self {
        let (name, rest) = text.split_once('[').unwrap_or((text, ""));
        let pairs = rest.trim_end_matches(']').split(',');
        let properties = pairs
            .filter_map(|pair| pair.split_once('='))
            .map(|(k, v)| (k.to_owned(), v.to_owned()));
        Self::new(name, properties.collect())
    }

    fn is(&self, property: &str, value: &str) -> bool {
        self.properties.get(property).is_some_and(|v| v == value)
    }

    fn is_air(&self) -> bool {
        matches!(
            self.name.as_str(),
            "air" | "cave_air" | "void_air" | "structure_void"
        )
    }
}

struct Grid {
    size: [usize; 3],
    palette: Vec<State>,
    cells: Vec<u16>,
}

impl Grid {
    fn new(size: [usize; 3]) -> Result<Self> {
        let cells = size
            .iter()
            .try_fold(1usize, |all, side| all.checked_mul(*side))
            .filter(|all| (1..=MAX_CELLS).contains(all))
            .ok_or_else(|| Error::msg("This build is empty, or too big to open"))?;
        Ok(Self {
            size,
            palette: vec![State::new("air", BTreeMap::new())],
            cells: vec![0; cells],
        })
    }

    /// Where a state is in the palette, adding it if it is new.
    fn index(&mut self, state: State) -> u16 {
        if state.is_air() {
            return 0;
        }
        match self.palette.iter().position(|s| *s == state) {
            Some(at) => at as u16,
            // Minecraft has fewer states than fit, so only a made-up file gets here.
            None if self.palette.len() > usize::from(u16::MAX) => 0,
            None => {
                self.palette.push(state);
                (self.palette.len() - 1) as u16
            }
        }
    }

    fn set(&mut self, [x, y, z]: [usize; 3], block: u16) {
        let [wide, high, long] = self.size;
        if x < wide && y < high && z < long && block != 0 {
            self.cells[(y * long + z) * wide + x] = block;
        }
    }

    /// Fills the grid from a list in the same order as the cells.
    fn fill(&mut self, from: [usize; 3], size: [usize; 3], mut block: impl FnMut(usize) -> u16) {
        let mut at = 0;
        for y in 0..size[1] {
            for z in 0..size[2] {
                for x in 0..size[0] {
                    let found = block(at);
                    self.set([from[0] + x, from[1] + y, from[2] + z], found);
                    at += 1;
                }
            }
        }
    }
}

fn damaged() -> Error {
    Error::msg("That file is damaged, or isn't a build")
}

fn list<'a>(tag: &'a Nbt, name: &str) -> Option<&'a [Nbt]> {
    match tag.get(name)? {
        Nbt::List(all) => Some(all),
        _ => None,
    }
}

/// Three numbers, as `{x, y, z}` or as a list.
fn three(tag: &Nbt) -> Option<[i64; 3]> {
    let whole = |n: &Nbt| match n {
        Nbt::Number(n) => Some(*n),
        _ => None,
    };
    let found = match tag {
        Nbt::List(all) => [
            whole(all.first()?)?,
            whole(all.get(1)?)?,
            whole(all.get(2)?)?,
        ],
        _ => [tag.number("x")?, tag.number("y")?, tag.number("z")?],
    };
    // Far enough that sums can't run over.
    found
        .iter()
        .all(|n| n.unsigned_abs() < 1 << 30)
        .then_some(found)
}

fn litematic(regions: &[(String, Nbt)]) -> Result<Grid> {
    // A size below zero means the region runs the other way from its corner.
    let mut found = Vec::new();
    for (_, region) in regions {
        let position = region.get("Position").and_then(three).ok_or_else(damaged)?;
        let size = region.get("Size").and_then(three).ok_or_else(damaged)?;
        let corner: [i64; 3] =
            std::array::from_fn(|i| position[i] + if size[i] < 0 { size[i] + 1 } else { 0 });
        found.push((corner, size.map(|s| s.unsigned_abs() as usize), region));
    }
    let low: [i64; 3] =
        std::array::from_fn(|i| found.iter().map(|f| f.0[i]).min().unwrap_or_default());
    let size = std::array::from_fn(|i| {
        let ends = found.iter().map(|f| (f.0[i] - low[i]) as usize + f.1[i]);
        ends.max().unwrap_or_default()
    });
    let mut grid = Grid::new(size)?;
    for (corner, size, region) in found {
        let palette = list(region, "BlockStatePalette").ok_or_else(damaged)?;
        let places: Vec<u16> = palette
            .iter()
            .map(|tag| State::read(tag).map(|s| grid.index(s)))
            .collect::<Option<_>>()
            .ok_or_else(damaged)?;
        let Some(Nbt::Longs(longs)) = region.get("BlockStates") else {
            return Err(damaged());
        };
        // Numbers of as few bits as the palette needs, packed end to end.
        let last = places.len().saturating_sub(1);
        let bits = (usize::BITS - last.leading_zeros()).max(2) as usize;
        let cells = size.iter().try_fold(1usize, |all, s| all.checked_mul(*s));
        if cells.is_none_or(|cells| cells > MAX_CELLS || cells * bits > longs.len() * 64) {
            return Err(damaged());
        }
        let from = std::array::from_fn(|i| (corner[i] - low[i]) as usize);
        grid.fill(from, size, |at| {
            let (long, shift) = (at * bits / 64, at * bits % 64);
            let mut number = longs[long] as u64 >> shift;
            if shift + bits > 64 {
                number |= (longs[long + 1] as u64) << (64 - shift);
            }
            let number = (number & ((1 << bits) - 1)) as usize;
            places.get(number).copied().unwrap_or_default()
        });
    }
    Ok(grid)
}

/// WorldEdit's, from the Sponge format.
fn sponge(tag: &Nbt) -> Result<Grid> {
    // Version 3 keeps the blocks together, version 2 has them at the top.
    let (holder, data) = match tag.get("Blocks") {
        Some(blocks) => (blocks, "Data"),
        None => (tag, "BlockData"),
    };
    let side = |name| {
        tag.number(name)
            .map(|n| usize::from(n as u16))
            .ok_or_else(damaged)
    };
    let size = [side("Width")?, side("Height")?, side("Length")?];
    let mut grid = Grid::new(size)?;
    let Some(Nbt::Compound(palette)) = holder.get("Palette") else {
        return Err(damaged());
    };
    let mut places = BTreeMap::new();
    for (name, number) in palette {
        let Nbt::Number(number) = number else {
            return Err(damaged());
        };
        places.insert(*number as u64, grid.index(State::parse(name)));
    }
    let Some(Nbt::Bytes(data)) = holder.get(data) else {
        return Err(damaged());
    };
    let mut bytes = data.iter();
    grid.fill([0; 3], size, |_| {
        let mut number = 0u64;
        for part in 0..5 {
            let Some(byte) = bytes.next() else { break };
            number |= u64::from(byte & 0x7f) << (7 * part);
            if byte & 0x80 == 0 {
                break;
            }
        }
        places.get(&number).copied().unwrap_or_default()
    });
    Ok(grid)
}

/// A structure block's.
fn structure(tag: &Nbt) -> Result<Grid> {
    let size = tag.get("size").and_then(three).ok_or_else(damaged)?;
    let mut grid = Grid::new(size.map(|s| usize::try_from(s).unwrap_or_default()))?;
    // Ones with several looks have a list of palettes.
    let palette = list(tag, "palette").or_else(|| match list(tag, "palettes")?.first()? {
        Nbt::List(first) => Some(first),
        _ => None,
    });
    let places: Vec<u16> = palette
        .ok_or_else(damaged)?
        .iter()
        .map(|tag| State::read(tag).map(|s| grid.index(s)))
        .collect::<Option<_>>()
        .ok_or_else(damaged)?;
    for block in list(tag, "blocks").ok_or_else(damaged)? {
        let at = block.get("pos").and_then(three).ok_or_else(damaged)?;
        let state = block.number("state").ok_or_else(damaged)?;
        let place = places.get(state as usize).copied().unwrap_or_default();
        grid.set(at.map(|n| usize::try_from(n).unwrap_or(usize::MAX)), place);
    }
    Ok(grid)
}

fn read(tag: &Nbt) -> Result<Grid> {
    let tag = tag.get("Schematic").unwrap_or(tag);
    if let Some(Nbt::Compound(regions)) = tag.get("Regions") {
        litematic(regions)
    } else if tag.get("Palette").is_some() || tag.get("Blocks").is_some_and(has_palette) {
        sponge(tag)
    } else if tag.get("size").is_some() {
        structure(tag)
    } else if tag.get("Materials").is_some() {
        Err(Error::msg(
            "This is an old .schematic file, from before Minecraft 1.13. Open it in WorldEdit and save it again.",
        ))
    } else {
        Err(damaged())
    }
}

fn has_palette(blocks: &Nbt) -> bool {
    blocks.get("Palette").is_some()
}

/// The items one block of this kind takes, and how many of each.
fn items(state: &State) -> Vec<(String, u64)> {
    let name = state.name.as_str();
    let count = |property: &str| {
        let found = state.properties.get(property);
        found.and_then(|v| v.parse().ok()).unwrap_or(1)
    };
    let one = |item: &str| vec![(item.to_owned(), 1)];
    // The second half of something that is one item.
    let second = state.is("part", "head")
        || (state.is("half", "upper")
            && (name.ends_with("_door")
                || matches!(
                    name,
                    "tall_grass"
                        | "large_fern"
                        | "sunflower"
                        | "lilac"
                        | "rose_bush"
                        | "peony"
                        | "tall_seagrass"
                        | "pitcher_plant"
                )));
    if state.is_air() || second {
        return Vec::new();
    }
    if let Some(plant) = name.strip_prefix("potted_") {
        return vec![("flower_pot".to_owned(), 1), (plant.to_owned(), 1)];
    }
    if name.ends_with("_slab") && state.is("type", "double") {
        return vec![(name.to_owned(), 2)];
    }
    if name.ends_with("candle") {
        return vec![(name.to_owned(), count("candles"))];
    }
    for (end, property) in [("sea_pickle", "pickles"), ("turtle_egg", "eggs")] {
        if name == end {
            return vec![(name.to_owned(), count(property))];
        }
    }
    if name == "snow" {
        return vec![("snow".to_owned(), count("layers"))];
    }
    if matches!(name, "water" | "lava") {
        // Only where it was poured, not where it flows.
        return match state.properties.get("level").map(String::as_str) {
            None | Some("0") => one(&format!("{name}_bucket")),
            _ => Vec::new(),
        };
    }
    // Blocks on a wall are the same item as on the floor.
    for (on_wall, item) in [
        ("_wall_hanging_sign", "_hanging_sign"),
        ("_wall_sign", "_sign"),
        ("_wall_banner", "_banner"),
        ("_wall_head", "_head"),
        ("_wall_skull", "_skull"),
        ("_wall_fan", "_fan"),
        ("wall_torch", "torch"),
    ] {
        if let Some(start) = name.strip_suffix(on_wall) {
            return one(&format!("{start}{item}"));
        }
    }
    match name {
        "piston_head" | "moving_piston" | "fire" | "soul_fire" | "nether_portal" | "end_portal"
        | "end_gateway" | "bubble_column" => Vec::new(),
        "redstone_wire" => one("redstone"),
        "tripwire" => one("string"),
        "wheat" => one("wheat_seeds"),
        "carrots" => one("carrot"),
        "potatoes" => one("potato"),
        "beetroots" => one("beetroot_seeds"),
        "cocoa" => one("cocoa_beans"),
        "melon_stem" | "attached_melon_stem" => one("melon_seeds"),
        "pumpkin_stem" | "attached_pumpkin_stem" => one("pumpkin_seeds"),
        "sweet_berry_bush" => one("sweet_berries"),
        "cave_vines" | "cave_vines_plant" => one("glow_berries"),
        "kelp_plant" => one("kelp"),
        "weeping_vines_plant" => one("weeping_vines"),
        "twisting_vines_plant" => one("twisting_vines"),
        "big_dripleaf_stem" => one("big_dripleaf"),
        "bamboo_sapling" => one("bamboo"),
        "farmland" | "dirt_path" => one("dirt"),
        "powder_snow" => one("powder_snow_bucket"),
        "water_cauldron" | "lava_cauldron" | "powder_snow_cauldron" => one("cauldron"),
        _ => one(name),
    }
}

fn stack(item: &str) -> u32 {
    let ends = |all: &[&str]| all.iter().any(|end| item.ends_with(end));
    if ends(&["_bed", "shulker_box", "_bucket", "cake"]) {
        1
    } else if ends(&["_sign", "_banner"]) {
        16
    } else {
        64
    }
}

fn finish(name: String, grid: Grid) -> Build {
    let mut per_state = vec![0u64; grid.palette.len()];
    for cell in &grid.cells {
        per_state[usize::from(*cell)] += 1;
    }
    let mut totals = BTreeMap::new();
    for (state, blocks) in grid.palette.iter().zip(per_state) {
        for (item, each) in items(state) {
            if blocks > 0 {
                *totals.entry(item).or_insert(0) += each * blocks;
            }
        }
    }
    let mut materials: Vec<Material> = totals
        .into_iter()
        .map(|(item, count)| Material {
            stack: stack(&item),
            item,
            count,
        })
        .collect();
    materials.sort_by_key(|m| std::cmp::Reverse(m.count));
    let shown = grid.cells.len() <= MAX_SHOWN;
    Build {
        name,
        size: grid.size,
        palette: grid.palette.into_iter().map(|s| s.name).collect(),
        blocks: if shown { grid.cells } else { Vec::new() },
        materials,
    }
}

pub fn open_build(file: &Path) -> Result<Build> {
    let data = unzipped(file).ok_or_else(damaged)?;
    let grid = read(&Nbt::parse(&data).ok_or_else(damaged)?)?;
    let name = file.file_stem().unwrap_or_default().to_string_lossy();
    Ok(finish(name.into_owned(), grid))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn compound(all: &[(&str, Nbt)]) -> Nbt {
        Nbt::Compound(
            all.iter()
                .map(|(n, v)| ((*n).to_owned(), v.clone()))
                .collect(),
        )
    }

    fn numbers(all: [i64; 3]) -> Nbt {
        Nbt::List(all.map(Nbt::Number).to_vec())
    }

    fn text(value: &str) -> Nbt {
        Nbt::Text(value.to_owned())
    }

    fn material(build: &Build, item: &str) -> u64 {
        let found = build.materials.iter().find(|m| m.item == item);
        found.map_or(0, |m| m.count)
    }

    #[test]
    fn reads_a_litematic_that_runs_backwards() {
        let palette = ["minecraft:air", "minecraft:stone", "minecraft:dirt"];
        let palette = palette.map(|name| compound(&[("Name", text(name))]));
        // Two bits each: stone, dirt, air, stone.
        let region = compound(&[
            ("Position", numbers([1, 0, 0])),
            ("Size", numbers([-2, 1, 2])),
            ("BlockStatePalette", Nbt::List(palette.to_vec())),
            ("BlockStates", Nbt::Longs(vec![0b01_00_10_01])),
        ]);
        let root = compound(&[("Regions", compound(&[("main", region)]))]);
        let build = finish("x".to_owned(), read(&root).unwrap());
        assert_eq!(build.size, [2, 1, 2]);
        assert_eq!(build.blocks, [1, 2, 0, 1]);
        assert_eq!(material(&build, "stone"), 2);
        assert_eq!(material(&build, "dirt"), 1);
    }

    #[test]
    fn reads_worldedit_and_counts_halves_once() {
        let palette = compound(&[
            ("minecraft:oak_door[half=lower]", Nbt::Number(0)),
            ("minecraft:oak_door[half=upper]", Nbt::Number(1)),
            ("minecraft:stone_slab[type=double]", Nbt::Number(2)),
            ("minecraft:wall_torch[facing=east]", Nbt::Number(200)),
        ]);
        let blocks = compound(&[
            ("Palette", palette),
            // 200 takes two bytes.
            ("Data", Nbt::Bytes(vec![0, 1, 2, 0xc8, 0x01])),
        ]);
        let inside = compound(&[
            ("Width", Nbt::Number(4)),
            ("Height", Nbt::Number(1)),
            ("Length", Nbt::Number(1)),
            ("Blocks", blocks),
        ]);
        let build = finish(
            "x".to_owned(),
            read(&compound(&[("Schematic", inside)])).unwrap(),
        );
        assert_eq!(material(&build, "oak_door"), 1);
        assert_eq!(material(&build, "stone_slab"), 2);
        assert_eq!(material(&build, "torch"), 1);
    }

    #[test]
    fn reads_a_structure_and_refuses_the_old_format() {
        let block = compound(&[("pos", numbers([0, 1, 0])), ("state", Nbt::Number(0))]);
        let root = compound(&[
            ("size", numbers([1, 2, 1])),
            (
                "palette",
                Nbt::List(vec![compound(&[("Name", text("minecraft:glass"))])]),
            ),
            ("blocks", Nbt::List(vec![block])),
        ]);
        let build = finish("x".to_owned(), read(&root).unwrap());
        assert_eq!(build.blocks, [0, 1]);
        let old = compound(&[("Materials", text("Alpha"))]);
        assert!(read(&old).is_err());
        assert!(read(&compound(&[])).is_err());
    }
}
