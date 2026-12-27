//! What the seed map shows: the biomes and structures that a seed makes.

use std::{
    sync::Mutex,
    time::{Duration, Instant},
};

use packyard_seeds::{Area, Dimension, STRUCTURES, Version, World, is_slime_chunk, seed_of};
use serde::{Deserialize, Serialize};

use crate::{Error, Result};

/// The cells on each side of a tile.
pub const TILE: u32 = 128;
/// Further than this many squares of one kind, an area shows too much to be of use.
const MOST_SQUARES: i64 = 800;

/// Which world is shown.
#[derive(Debug, Clone, Deserialize)]
pub struct SeedView {
    pub minecraft: String,
    pub large: bool,
    /// As text, because not every number fits in the interface's numbers.
    pub seed: String,
    pub dimension: MapDimension,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum MapDimension {
    Overworld,
    Nether,
    End,
}

impl MapDimension {
    const ALL: [Self; 3] = [Self::Overworld, Self::Nether, Self::End];

    fn inner(self) -> Dimension {
        match self {
            Self::Overworld => Dimension::Overworld,
            Self::Nether => Dimension::Nether,
            Self::End => Dimension::End,
        }
    }

    /// The height at which biomes are looked at, in steps of 4 blocks.
    fn height(self) -> i32 {
        match self {
            Self::Overworld => 64,
            Self::Nether | Self::End => 16,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct MapBiome {
    pub id: u8,
    /// As in the game's files, such as `cherry_grove`.
    pub key: &'static str,
    pub dimension: MapDimension,
}

#[derive(Debug, Clone, Serialize)]
pub struct MapStructure {
    pub kind: &'static str,
    pub dimension: MapDimension,
    /// How far apart they are at most tried, in blocks.
    pub spacing: i32,
}

/// What there is to find in worlds of one version.
#[derive(Debug, Clone, Serialize)]
pub struct MapInfo {
    pub biomes: Vec<MapBiome>,
    pub structures: Vec<MapStructure>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Place {
    pub kind: &'static str,
    pub x: i32,
    pub z: i32,
    /// Elytra or enchanted golden apples there, where that can be worked out.
    pub prize: Option<u32>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Places {
    pub places: Vec<Place>,
    /// Chunks where slimes appear.
    pub slime: Vec<(i32, i32)>,
}

/// The number that the game makes of a typed seed.
pub fn typed_seed(text: &str) -> Option<String> {
    seed_of(text).map(|seed| seed.to_string())
}

/// Nothing if worlds of this version can't be worked out.
pub fn map_info(minecraft: &str) -> Option<MapInfo> {
    let version = Version::of(minecraft)?;
    let mut info = MapInfo {
        biomes: Vec::new(),
        structures: Vec::new(),
    };
    for dimension in MapDimension::ALL {
        let biomes = version.biomes(dimension.inner()).into_iter();
        info.biomes
            .extend(biomes.map(|(id, key)| MapBiome { id, key, dimension }));
        let world = World::new(version, false, 0, dimension.inner());
        info.structures
            .extend(STRUCTURES.iter().filter_map(|&kind| {
                Some(MapStructure {
                    kind,
                    dimension,
                    spacing: world.spacing(kind)?,
                })
            }));
    }
    Some(info)
}

fn open(view: &SeedView) -> Result<(World, i64)> {
    let version = Version::of(&view.minecraft).ok_or_else(|| {
        Error::msg(format!(
            "Packyard can't work out Minecraft {} worlds yet",
            view.minecraft
        ))
    })?;
    let seed = view
        .seed
        .parse()
        .map_err(|_| Error::msg("That isn't a seed"))?;
    let world = World::new(version, view.large, seed, view.dimension.inner());
    Ok((world, seed))
}

/// The biomes of a square of cells, row by row. `x` and `z` count tiles, and a
/// cell is `scale` blocks wide.
pub fn map_tile(view: &SeedView, scale: i32, x: i32, z: i32) -> Result<Vec<u8>> {
    let (world, _) = open(view)?;
    let cells = TILE.cast_signed();
    let first = (x.saturating_mul(cells), z.saturating_mul(cells));
    let tile = world.biomes(scale, first, TILE, view.dimension.height());
    tile.ok_or_else(|| Error::msg("The map ends there"))
}

/// Keeps the last strongholds, because finding them takes a while.
fn strongholds(view: &SeedView, world: &World) -> Vec<(i32, i32)> {
    type Kept = Option<(String, Vec<(i32, i32)>)>;
    static KEPT: Mutex<Kept> = Mutex::new(None);
    let key = format!("{} {} {}", view.minecraft, view.large, view.seed);
    let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    match &*kept {
        Some((of, found)) if *of == key => found.clone(),
        _ => {
            let found = world.strongholds();
            *kept = Some((key, found.clone()));
            found
        }
    }
}

/// The structures of these kinds that start in an area, and its slime chunks if
/// `slime` is among them. Kinds that would fill the area are left out.
pub fn map_places(
    view: &SeedView,
    kinds: &[String],
    x: (i32, i32),
    z: (i32, i32),
) -> Result<Places> {
    let (mut world, seed) = open(view)?;
    let across = |(from, to): (i32, i32)| i64::from(to) - i64::from(from);
    let widest = across(x).max(across(z));
    let mut all = Places::default();
    let inside = |&(a, b): &(i32, i32)| (x.0..x.1).contains(&a) && (z.0..z.1).contains(&b);
    for &kind in STRUCTURES.iter().filter(|k| kinds.iter().any(|w| w == *k)) {
        let found = if kind == "stronghold" {
            let all = strongholds(view, &world).into_iter();
            all.filter(inside).collect()
        } else {
            match world.spacing(kind) {
                Some(size) if widest / i64::from(size) <= MOST_SQUARES => {
                    world.structures(kind, Area { x, z })
                }
                _ => continue,
            }
        };
        all.places.extend(found.into_iter().map(|(x, z)| Place {
            kind,
            x,
            z,
            prize: world.prize(kind, (x, z)),
        }));
    }
    let slimes = view.dimension == MapDimension::Overworld && kinds.iter().any(|k| k == "slime");
    if slimes && widest <= 8192 {
        for cz in z.0.div_euclid(16)..=z.1.div_euclid(16) {
            for cx in x.0.div_euclid(16)..=x.1.div_euclid(16) {
                if is_slime_chunk(seed, cx, cz) {
                    all.slime.push((cx, cz));
                }
            }
        }
    }
    Ok(all)
}

/// About where a new player starts in the Overworld.
pub fn map_spawn(view: &SeedView) -> Result<(i32, i32)> {
    Ok(open(view)?.0.spawn())
}

fn distance((x, z): (i32, i32), (a, b): (i32, i32)) -> i64 {
    let (x, z) = (i64::from(x) - i64::from(a), i64::from(z) - i64::from(b));
    x * x + z * z
}

/// The closest structure of a kind, looking further and further. `with_prize` asks
/// for one that has elytra or enchanted golden apples.
pub fn nearest_structure(
    view: &SeedView,
    kind: &str,
    from: (i32, i32),
    with_prize: bool,
) -> Result<Option<(i32, i32)>> {
    let (mut world, _) = open(view)?;
    let closest = |all: Vec<(i32, i32)>| all.into_iter().min_by_key(|&at| distance(at, from));
    if kind == "stronghold" {
        return Ok(closest(strongholds(view, &world)));
    }
    let Some(size) = world.spacing(kind) else {
        return Ok(None);
    };
    for squares in [2, 4, 8, 16, 32, 64] {
        let reach = size.saturating_mul(squares);
        let around = |at: i32| (at.saturating_sub(reach), at.saturating_add(reach));
        let area = Area {
            x: around(from.0),
            z: around(from.1),
        };
        // One in a corner can be further than one just outside, so only what is
        // within reach counts.
        let mut found = world.structures(kind, area);
        found.sort_by_key(|&at| distance(at, from));
        let found = found
            .into_iter()
            .find(|&at| !with_prize || world.prize(kind, at).is_some_and(|n| n > 0));
        if let Some(at) = found.filter(|&at| distance(at, from) <= i64::from(reach).pow(2)) {
            return Ok(Some(at));
        }
    }
    Ok(None)
}

/// The places of a kind around a point for a route to choose from: far enough out to hold
/// twice what is wanted, if there is that much. `want` counts places, or with `with_prize`
/// the elytra or enchanted golden apples in them, and places without are left out then.
pub fn route_places(
    view: &SeedView,
    kind: &str,
    from: (i32, i32),
    want: u32,
    with_prize: bool,
) -> Result<Vec<Place>> {
    let (mut world, _) = open(view)?;
    let Some(&kind) = STRUCTURES.iter().find(|k| **k == kind) else {
        return Ok(Vec::new());
    };
    let place = |world: &mut World, (x, z): (i32, i32)| Place {
        kind,
        x,
        z,
        prize: world.prize(kind, (x, z)),
    };
    let weight = |p: &Place| if with_prize { p.prize.unwrap_or(0) } else { 1 };
    let mut found: Vec<Place> = Vec::new();
    if kind == "stronghold" {
        let all = strongholds(view, &world);
        found.extend(all.into_iter().map(|at| place(&mut world, at)));
    } else if let Some(size) = world.spacing(kind) {
        for squares in [4, 8, 16, 32, 64, 128] {
            let reach = size.saturating_mul(squares);
            let around = |at: i32| (at.saturating_sub(reach), at.saturating_add(reach));
            let area = Area {
                x: around(from.0),
                z: around(from.1),
            };
            let near = world.structures(kind, area);
            found = near
                .into_iter()
                .filter(|&at| distance(at, from) <= i64::from(reach).pow(2))
                .map(|at| place(&mut world, at))
                .filter(|p| weight(p) > 0)
                .collect();
            if found.iter().map(weight).sum::<u32>() >= want.saturating_mul(2) {
                break;
            }
        }
    }
    found.sort_by_key(|p| distance((p.x, p.z), from));
    // More than enough to choose from.
    found.truncate(600);
    Ok(found)
}

/// About the closest place with a biome, up to some 65,000 blocks away.
pub fn nearest_biome(view: &SeedView, biome: u8, from: (i32, i32)) -> Result<Option<(i32, i32)>> {
    let (world, _) = open(view)?;
    const SIDE: i32 = 256;
    for scale in [16, 64, 256] {
        let first = (from.0 / scale - SIDE / 2, from.1 / scale - SIDE / 2);
        let Some(cells) = world.biomes(scale, first, SIDE as u32, view.dimension.height()) else {
            break;
        };
        let found = cells
            .iter()
            .enumerate()
            .filter(|&(_, &id)| id == biome)
            .map(|(i, _)| {
                let i = i as i32;
                let at = |first: i32, n: i32| (first + n) * scale + scale / 2;
                (at(first.0, i % SIDE), at(first.1, i / SIDE))
            })
            .min_by_key(|&at| distance(at, from));
        if found.is_some() {
            return Ok(found);
        }
    }
    Ok(None)
}

/// Something that has to be near spawn.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Want {
    Structure(String),
    Biome(u8),
}

/// How a search for a seed went.
#[derive(Debug, Clone, Serialize)]
pub struct SeedSearch {
    /// The first seed found that has everything, as text.
    pub seed: Option<String>,
    pub tried: u32,
}

/// The next number of a row that looks like chance.
fn scramble(n: u64) -> u64 {
    let n = n.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let n = (n ^ (n >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    let n = (n ^ (n >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    n ^ (n >> 31)
}

/// Whether a world has a structure within this many blocks of a point.
fn has_structure(world: &mut World, kind: &str, from: (i32, i32), within: i32) -> bool {
    let around = |at: i32| (at - within, at + within);
    let found = if kind == "stronghold" {
        world.strongholds()
    } else {
        world.structures(
            kind,
            Area {
                x: around(from.0),
                z: around(from.1),
            },
        )
    };
    let most = i64::from(within).pow(2);
    found.into_iter().any(|at| distance(at, from) <= most)
}

fn has_biome(world: &World, biome: u8, from: (i32, i32), within: i32) -> bool {
    const SCALE: i32 = 16;
    let side = within * 2 / SCALE + 1;
    let first = ((from.0 - within) / SCALE, (from.1 - within) / SCALE);
    let cells = world.biomes(SCALE, first, side as u32, MapDimension::Overworld.height());
    cells.is_some_and(|cells| {
        cells.iter().enumerate().any(|(i, &id)| {
            let i = i as i32;
            let at = (
                (first.0 + i % side) * SCALE + SCALE / 2,
                (first.1 + i / side) * SCALE + SCALE / 2,
            );
            id == biome && distance(at, from) <= i64::from(within).pow(2)
        })
    })
}

/// Tries one seed after another for a time, until one has everything within
/// `within` blocks of spawn in the Overworld. `start` picks where the row of seeds begins.
pub fn find_seed(
    minecraft: &str,
    large: bool,
    wants: &[Want],
    within: u32,
    start: u64,
    time: Duration,
) -> Result<SeedSearch> {
    let version = Version::of(minecraft).ok_or_else(|| {
        Error::msg(format!(
            "Packyard can't work out Minecraft {minecraft} worlds yet"
        ))
    })?;
    if wants.is_empty() {
        return Err(Error::msg("Choose what has to be near spawn"));
    }
    let within = within.clamp(100, 3000).cast_signed();
    // Spawn is worked out only for seeds that have it all around the middle, as that
    // takes the longest.
    let roughly = within + 512;
    let began = Instant::now();
    let mut tried = 0;
    let mut next = start;
    while tried == 0 || began.elapsed() < time {
        next = scramble(next);
        let seed = next.cast_signed();
        tried += 1;
        let mut world = World::new(version, large, seed, Dimension::Overworld);
        let mut fits = |from: (i32, i32), within: i32| {
            wants.iter().all(|want| match want {
                Want::Structure(kind) => has_structure(&mut world, kind, from, within),
                Want::Biome(_) => true,
            }) && wants.iter().all(|want| match want {
                Want::Structure(_) => true,
                &Want::Biome(id) => has_biome(&world, id, from, within),
            })
        };
        if !fits((0, 0), roughly) {
            continue;
        }
        let spawn = World::new(version, large, seed, Dimension::Overworld).spawn();
        if fits(spawn, within) {
            return Ok(SeedSearch {
                seed: Some(seed.to_string()),
                tried,
            });
        }
    }
    Ok(SeedSearch { seed: None, tried })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view(dimension: MapDimension) -> SeedView {
        SeedView {
            minecraft: "1.21.1".into(),
            large: false,
            seed: "4815162342108".into(),
            dimension,
        }
    }

    #[test]
    fn finds_a_seed_with_what_is_wanted() {
        let cherry = map_info("1.21.1")
            .unwrap()
            .biomes
            .iter()
            .find(|b| b.key == "cherry_grove")
            .unwrap()
            .id;
        let wants = [Want::Structure("village".into()), Want::Biome(cherry)];
        let long = Duration::from_secs(60);
        let found = find_seed("1.21.1", false, &wants, 1000, 7, long).unwrap();
        let seed = found.seed.unwrap();
        let view = SeedView {
            seed,
            ..view(MapDimension::Overworld)
        };
        let spawn = map_spawn(&view).unwrap();
        let village = nearest_structure(&view, "village", spawn, false)
            .unwrap()
            .unwrap();
        assert!(distance(village, spawn) <= 1000 * 1000);
        assert!(find_seed("1.21.1", false, &[], 1000, 7, long).is_err());
    }

    #[test]
    fn shows_a_world() {
        let view = view(MapDimension::Overworld);
        let info = map_info("1.21.1").unwrap();
        let cherry = info
            .biomes
            .iter()
            .find(|b| b.key == "cherry_grove")
            .unwrap();
        assert!(info.structures.iter().any(|s| s.kind == "village"));
        assert!(map_info("24w14a").is_none());

        assert_eq!(
            map_tile(&view, 16, -1, 0).unwrap().len(),
            (TILE * TILE) as usize
        );
        let kinds = ["village", "slime", "stronghold"].map(String::from);
        let all = map_places(&view, &kinds, (-2000, 2000), (-2000, 2000)).unwrap();
        assert!(all.places.iter().any(|p| p.kind == "village"));
        assert!(!all.slime.is_empty());

        let five = route_places(&view, "village", (0, 0), 5, false).unwrap();
        assert!(five.len() >= 10);
        let village = nearest_structure(&view, "village", (0, 0), false)
            .unwrap()
            .unwrap();
        assert!(
            all.places.iter().all(|p| p.kind != "village"
                || distance((p.x, p.z), (0, 0)) >= distance(village, (0, 0)))
        );
        assert!(nearest_biome(&view, cherry.id, (0, 0)).unwrap().is_some());
        assert_eq!(typed_seed("hello"), Some("99162322".into()));
    }
}
