//! Making a world smaller, by taking out land where nobody really was. The game
//! makes it again when someone goes there.
//!
//! The game keeps count of how long players were near each chunk, a piece of land
//! of 16 by 16 blocks. Chunks are together in region files, of 32 by 32 each.
//! Anything that could be someone's work stays, whatever that count says, and so
//! does everything that can't be read.

use std::{
    collections::{HashMap, HashSet},
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
    sync::{
        Mutex, PoisonError,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    thread,
};

use flate2::read::{GzDecoder, ZlibDecoder};
use serde::Serialize;
use walkdir::WalkDir;

use super::{Store, backups::each_file, worlds::existing};
use crate::{Error, Progress, Result, halt, nbt::Nbt};

/// The choices for how short a visit doesn't count, in seconds.
const VISITS: [u32; 3] = [15, 60, 300];
const TICKS: i64 = 20;
const SECTOR: usize = 4096;
/// A region file has one byte for how many sectors a chunk takes.
const MOST_SECTORS: u8 = u8::MAX;
pub(super) const SIDE: i32 = 32;
const MAX_CHUNK_BYTES: u64 = 64 * 1024 * 1024;
/// In chunks. Around where the world starts and where players are.
const NEAR_START: i32 = 12;
const NEAR_PLAYER: i32 = 6;

/// Blocks with something in them that the game also places by itself. Any other,
/// such as a hopper or a sign, or one from a mod, can be someone's work.
const NATURAL: [&str; 25] = [
    "banner",
    "bed",
    "beehive",
    "bell",
    "blast_furnace",
    "brewing_stand",
    "brushable_block",
    "campfire",
    "chiseled_bookshelf",
    "comparator",
    "creaking_heart",
    "decorated_pot",
    "end_gateway",
    "end_portal",
    "furnace",
    "jigsaw",
    "lectern",
    "mob_spawner",
    "sculk_catalyst",
    "sculk_sensor",
    "sculk_shrieker",
    "skull",
    "smoker",
    "trial_spawner",
    "vault",
];

pub(super) type Spot = (i32, i32);

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Land {
    pub chunks: usize,
    /// What could be taken out, with the shortest visit first.
    pub choices: Vec<LandChoice>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LandChoice {
    /// Nobody was near this land for longer than this.
    pub seconds: u32,
    pub chunks: usize,
    pub bytes: u64,
}

/// The Overworld, the Nether, the End, or one from a mod.
#[derive(Default)]
struct Dimension {
    chunks: HashMap<Spot, Chunk>,
    /// Chunks that stay for a reason that isn't in the chunk itself.
    stay: HashSet<Spot>,
}

#[derive(Default)]
struct Chunk {
    bytes: u64,
    /// How long players were near it. Nothing if it has to stay.
    ticks: Option<i64>,
}

/// What a file has in it.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Part {
    Land,
    Entities,
    Places,
}

pub(super) struct RegionFile {
    /// Which of the dimensions it belongs to.
    pub dimension: PathBuf,
    pub part: Part,
    at: Spot,
    path: PathBuf,
}

impl Store {
    /// Works out how much smaller a world can be. Changes nothing.
    pub fn land(&self, id: &str, world: &str, progress: Progress<'_>) -> Result<Land> {
        let world = existing(&self.folder(id)?, world)?;
        let all = survey(&world, progress)?;
        let choices = VISITS.map(|seconds| {
            let mut choice = LandChoice {
                seconds,
                chunks: 0,
                bytes: 0,
            };
            for dimension in all.values() {
                let empty = dimension.unvisited(seconds);
                choice.chunks += empty.len();
                let sizes = empty.iter().map(|spot| dimension.chunks[spot].bytes);
                choice.bytes += sizes.sum::<u64>();
            }
            choice
        });
        Ok(Land {
            chunks: all.values().map(|d| d.chunks.len()).sum(),
            choices: choices.into(),
        })
    }

    /// Takes out the land where nobody was for longer than this. The world as it
    /// was becomes a backup that stays until the player deletes it, because it can
    /// take a while before someone misses something.
    pub fn make_smaller(
        &self,
        id: &str,
        world: &str,
        seconds: u32,
        progress: Progress<'_>,
    ) -> Result<()> {
        if !VISITS.contains(&seconds) {
            return Err(Error::msg("That isn't one of the choices"));
        }
        self.change_world(id, world, ("Before making it smaller", true), |from, to| {
            let all = survey(from, progress)?;
            let empty: HashMap<_, _> = all
                .iter()
                .map(|(path, dimension)| (path.clone(), dimension.unvisited(seconds)))
                .collect();
            if empty.values().all(HashSet::is_empty) {
                return Err(Error::msg("There is no land to take out of this world"));
            }
            copy_without(from, to, &empty)
        })
    }
}

impl Dimension {
    /// Chunks next to one that stays do too, so that nothing is cut off sharply.
    fn unvisited(&self, seconds: u32) -> HashSet<Spot> {
        let visited = |chunk: &Chunk| chunk.ticks.is_none_or(|t| t >= i64::from(seconds) * TICKS);
        let stays = self.chunks.iter().filter(|(_, chunk)| visited(chunk));
        let stays: HashSet<Spot> = stays
            .map(|(spot, _)| *spot)
            .chain(self.stay.iter().copied())
            .collect();
        let empty = self.chunks.keys().copied();
        empty
            .filter(|spot| around(*spot, 1).all(|near| !stays.contains(&near)))
            .collect()
    }
}

fn around((x, z): Spot, distance: i32) -> impl Iterator<Item = Spot> {
    let row = move |d: i32| (-distance..=distance).map(move |e| (d, e));
    (-distance..=distance)
        .flat_map(row)
        .map(move |(a, b)| (x.saturating_add(a), z.saturating_add(b)))
}

/// Reads everything that decides about each chunk. This can take a while, so every
/// processor helps.
fn survey(world: &Path, progress: Progress<'_>) -> Result<HashMap<PathBuf, Dimension>> {
    let files = region_files(world);
    let mut all: HashMap<PathBuf, Dimension> = HashMap::new();
    let everywhere = where_players_are(world);
    for file in &files {
        if file.part == Part::Land && !all.contains_key(&file.dimension) {
            let mut stay = everywhere.clone();
            stay.extend(kept_loaded(&file.dimension));
            let dimension = Dimension {
                stay,
                ..Dimension::default()
            };
            all.insert(file.dimension.clone(), dimension);
        }
    }

    let all = Mutex::new(all);
    let (next, done, stop) = (
        AtomicUsize::new(0),
        AtomicUsize::new(0),
        AtomicBool::new(false),
    );
    let work = |check: &dyn Fn() -> Result<()>| -> Result<()> {
        while let Some(file) = files.get(next.fetch_add(1, Ordering::Relaxed)) {
            if stop.load(Ordering::Relaxed) {
                return Ok(());
            }
            let found = check().and_then(|()| look_in(file));
            let found = found.inspect_err(|_| stop.store(true, Ordering::Relaxed))?;
            {
                let mut all = all.lock().unwrap_or_else(PoisonError::into_inner);
                if let Some(dimension) = all.get_mut(&file.dimension) {
                    for (spot, chunk) in found {
                        let there = dimension.chunks.entry(spot);
                        match (file.part, chunk.ticks) {
                            (Part::Land, _) => {
                                let there = there.or_default();
                                there.bytes += chunk.bytes;
                                there.ticks = chunk.ticks;
                            }
                            (_, None) => drop(dimension.stay.insert(spot)),
                            (Part::Entities, _) => {
                                there.and_modify(|there| there.bytes += chunk.bytes);
                            }
                            (Part::Places, _) => {}
                        }
                    }
                }
            }
            progress(done.fetch_add(1, Ordering::Relaxed) + 1, files.len());
        }
        Ok(())
    };
    progress(0, files.len());
    let helpers = thread::available_parallelism()
        .map_or(1, |n| n.get())
        .min(8)
        - 1;
    thread::scope(|scope| {
        let work = &work;
        let helping: Vec<_> = (0..helpers)
            .map(|_| scope.spawn(move || work(&|| Ok(()))))
            .collect();
        // Only this thread hears it when the player cancels.
        let mut result = work(&halt::check);
        for helper in helping {
            let ended = helper.join();
            let ended = ended.unwrap_or_else(|_| Err(Error::msg("The world couldn't be read")));
            result = result.and(ended);
        }
        result
    })?;
    Ok(all.into_inner().unwrap_or_else(PoisonError::into_inner))
}

/// The land comes first, because the rest is only about chunks that are there.
pub(super) fn region_files(world: &Path) -> Vec<RegionFile> {
    let mut files: Vec<_> = WalkDir::new(world)
        .into_iter()
        .filter_map(|entry| region_file(entry.ok()?.path()))
        .collect();
    files.sort_by_key(|f| (f.part != Part::Land, f.path.clone()));
    files
}

fn region_file(path: &Path) -> Option<RegionFile> {
    let mut name = path.file_name()?.to_str()?.split('.');
    if name.next()? != "r" {
        return None;
    }
    let at = (name.next()?.parse().ok()?, name.next()?.parse().ok()?);
    let (Some("mca"), None) = (name.next(), name.next()) else {
        return None;
    };
    let folder = path.parent()?;
    let part = match folder.file_name()?.to_str()? {
        "region" => Part::Land,
        "entities" => Part::Entities,
        "poi" => Part::Places,
        _ => return None,
    };
    Some(RegionFile {
        dimension: folder.parent()?.to_owned(),
        part,
        at,
        path: path.to_owned(),
    })
}

fn look_in(file: &RegionFile) -> Result<Vec<(Spot, Chunk)>> {
    let data = fs::read(&file.path)?;
    let chunks = entries(&data).into_iter().map(|entry| {
        let spot = entry.spot(file.at);
        let mut bytes = (entry.sectors * SECTOR) as u64;
        let content = entry.content(&data, &file.path, spot, &mut bytes);
        let ticks = content.and_then(|content| match file.part {
            Part::Land => time_near(&content),
            Part::Entities => (!has_a_friend(&content)?).then_some(0),
            Part::Places => (!is_a_destination(&content)).then_some(0),
        });
        (spot, Chunk { bytes, ticks })
    });
    Ok(chunks.collect())
}

/// Where a region file has a chunk.
pub(super) struct Entry {
    index: usize,
    /// In sectors, like the size.
    start: usize,
    sectors: usize,
}

pub(super) fn entries(data: &[u8]) -> Vec<Entry> {
    // The second sector has the times at which they were saved.
    if data.len() < 2 * SECTOR {
        return Vec::new();
    }
    let places = data[..SECTOR].as_chunks::<4>().0.iter().enumerate();
    places
        .filter(|(_, place)| **place != [0; 4])
        .map(|(index, &[a, b, c, sectors])| {
            let start = u32::from_be_bytes([0, a, b, c]) as usize;
            Entry {
                index,
                start,
                sectors: match sectors {
                    MOST_SECTORS => real_sectors(data, start),
                    _ => sectors.into(),
                },
            }
        })
        .collect()
}

/// Forge for older versions of Minecraft also uses the highest number for chunks that
/// are larger than that. Then only the chunk itself says how large it is.
fn real_sectors(data: &[u8], start: usize) -> usize {
    let most = usize::from(MOST_SECTORS);
    let length = data.get(start * SECTOR..).and_then(|d| d.first_chunk());
    let length = length.map_or(0, |l| u32::from_be_bytes(*l) as usize);
    // Exactly as Forge does it, which can be one more than needed.
    let sectors = (length + 4) / SECTOR + 1;
    // Something that doesn't fit in the file is damaged.
    let fits = start + sectors <= data.len().div_ceil(SECTOR);
    if fits { sectors.max(most) } else { most }
}

impl Entry {
    pub fn spot(&self, (x, z): Spot) -> Spot {
        let index = self.index as i32;
        (
            x.saturating_mul(SIDE).saturating_add(index % SIDE),
            z.saturating_mul(SIDE).saturating_add(index / SIDE),
        )
    }

    fn data<'a>(&self, file: &'a [u8]) -> Option<&'a [u8]> {
        // The last chunk doesn't always fill its last sector.
        let end = ((self.start + self.sectors) * SECTOR).min(file.len());
        file.get(self.start * SECTOR..end).filter(|d| d.len() > 5)
    }

    /// The chunk exactly as it is in the file. Nothing if the file ends before it.
    pub fn whole<'a>(&self, file: &'a [u8]) -> Option<Whole<'a>> {
        let at = SECTOR + self.index * 4;
        Some(Whole {
            index: self.index,
            sectors: self.sectors,
            chunk: self.data(file)?,
            saved: &file[at..at + 4],
        })
    }

    /// Whether it is too large for the region file, which only says so then.
    pub fn has_own_file(&self, file: &[u8]) -> bool {
        self.data(file).is_some_and(|data| data[4] & 0x80 != 0)
    }

    /// Whether it can be read, as far as this knows how it is packed.
    pub fn is_sound(&self, file: &[u8], path: &Path, region: Spot) -> bool {
        let Some(data) = self.data(file) else {
            return false;
        };
        let spot = self.spot(region);
        if !(1..=3).contains(&(data[4] & 0x7F)) {
            return !self.has_own_file(file) || path.with_file_name(own_file(spot)).is_file();
        }
        let content = self.content(file, path, spot, &mut 0);
        content.is_some_and(|content| Nbt::parse_parts(&content, &[]).is_some())
    }

    /// Returns nothing if it is damaged, or packed in a way this doesn't know.
    pub fn content(
        &self,
        file: &[u8],
        path: &Path,
        spot: Spot,
        bytes: &mut u64,
    ) -> Option<Vec<u8>> {
        let data = self.data(file)?;
        let (length, rest) = data.split_first_chunk::<4>()?;
        let (kind, rest) = rest.split_first()?;
        let length = usize::try_from(u32::from_be_bytes(*length)).ok()?;
        let packed: Box<dyn Read> = if kind & 0x80 == 0 {
            Box::new(rest.get(..length.checked_sub(1)?)?)
        } else {
            // Too large for the region file, so it has one of its own.
            let file = File::open(path.with_file_name(own_file(spot))).ok()?;
            *bytes += file.metadata().ok()?.len();
            Box::new(file)
        };
        let unpacked: Box<dyn Read> = match kind & 0x7F {
            1 => Box::new(GzDecoder::new(packed)),
            2 => Box::new(ZlibDecoder::new(packed)),
            3 => packed,
            _ => return None,
        };
        let mut content = Vec::new();
        let mut unpacked = unpacked.take(MAX_CHUNK_BYTES);
        unpacked.read_to_end(&mut content).ok()?;
        Some(content)
    }
}

pub(super) fn own_file((x, z): Spot) -> String {
    format!("c.{x}.{z}.mcc")
}

/// Nothing if the chunk has to stay.
fn time_near(chunk: &[u8]) -> Option<i64> {
    // The last two are from before Minecraft 1.18 and 1.17.
    let wanted = [
        "InhabitedTime",
        "block_entities",
        "TileEntities",
        "Entities",
    ];
    let chunk = Nbt::parse_parts(chunk, &wanted)?;
    let blocks = [chunk.get("block_entities"), chunk.get("TileEntities")];
    for block in blocks.into_iter().flatten().flat_map(items) {
        let id = block.text("id").unwrap_or_default();
        // Nobody has opened a chest yet that still says what will be in it.
        let unopened = block.text("LootTable").is_some();
        let natural = NATURAL.contains(&id.strip_prefix("minecraft:").unwrap_or(id));
        if !unopened && !natural {
            return None;
        }
    }
    if chunk.get("Entities").is_some_and(friend_in) {
        return None;
    }
    chunk.number("InhabitedTime")
}

fn items(list: &Nbt) -> &[Nbt] {
    match list {
        Nbt::List(items) => items,
        _ => &[],
    }
}

fn has_a_friend(entities: &[u8]) -> Option<bool> {
    let entities = Nbt::parse_parts(entities, &["Entities"])?;
    Some(entities.get("Entities").is_some_and(friend_in))
}

/// A pet, or something with a name or on a lead.
fn friend_in(entities: &Nbt) -> bool {
    let signs = ["Owner", "OwnerUUID", "CustomName", "Leash", "leash"];
    let is_friend = |entity: &Nbt| signs.iter().any(|sign| entity.get(sign).is_some());
    items(entities).iter().any(is_friend)
}

/// Portals and lodestones lead players here, however short they stayed.
fn is_a_destination(places: &[u8]) -> bool {
    let has = |id: &[u8]| places.windows(id.len()).any(|part| part == id);
    has(b"minecraft:nether_portal") || has(b"minecraft:lodestone")
}

/// Around the start of the world, and around every player and where they wake up.
/// These count in every dimension, which only makes a bit more stay.
fn where_players_are(world: &Path) -> HashSet<Spot> {
    let mut stay: HashSet<Spot> = around((0, 0), NEAR_START).collect();
    let level = Nbt::read(&world.join("level.dat"));
    let level = level.or_else(|| Nbt::read(&world.join("level.dat_old")));
    let data = level.as_ref().and_then(|l| l.get("Data"));
    let chunk = |x: i64, z: i64| Some(((x >> 4).try_into().ok()?, (z >> 4).try_into().ok()?));
    let start = data.and_then(|d| match d.get("spawn").and_then(|s| s.get("pos")) {
        // Since Minecraft 1.21.9.
        Some(Nbt::Ints(pos)) => chunk((*pos.first()?).into(), (*pos.get(2)?).into()),
        _ => chunk(d.number("SpawnX")?, d.number("SpawnZ")?),
    });
    stay.extend(start.into_iter().flat_map(|spot| around(spot, NEAR_START)));

    let mut players: Vec<Nbt> = data
        .and_then(|d| d.get("Player"))
        .cloned()
        .into_iter()
        .collect();
    // The second one is since Minecraft 26.1.
    for folder in ["playerdata", "players/data"] {
        let files = fs::read_dir(world.join(folder))
            .into_iter()
            .flatten()
            .flatten();
        players.extend(files.filter_map(|file| Nbt::read(&file.path())));
    }
    for player in &players {
        let here = match player.get("Pos") {
            Some(Nbt::List(pos)) => match pos[..] {
                [Nbt::Fraction(x), _, Nbt::Fraction(z)] => {
                    chunk(x.floor() as i64, z.floor() as i64)
                }
                _ => None,
            },
            _ => None,
        };
        let bed = match player.get("respawn").and_then(|r| r.get("pos")) {
            // Since Minecraft 1.21.5.
            Some(Nbt::Ints(pos)) if pos.len() == 3 => chunk(pos[0].into(), pos[2].into()),
            _ => player
                .number("SpawnX")
                .zip(player.number("SpawnZ"))
                .and_then(|(x, z)| chunk(x, z)),
        };
        let spots = [here, bed].into_iter().flatten();
        stay.extend(spots.flat_map(|spot| around(spot, NEAR_PLAYER)));
    }
    stay
}

/// Chunks that keep going when nobody is there, which doesn't add to their time.
fn kept_loaded(dimension: &Path) -> HashSet<Spot> {
    let mut stay = HashSet::new();
    // The others are since Minecraft 26.1.
    for file in [
        "data/chunks.dat",
        "data/chunk_tickets.dat",
        "data/minecraft/chunk_tickets.dat",
    ] {
        if let Some(about) = Nbt::read(&dimension.join(file)) {
            chunks_in(&about, &mut stay);
        }
    }
    stay
}

/// Every version and mod loader writes these in its own way, so anything that can
/// be a chunk counts as one.
fn chunks_in(about: &Nbt, stay: &mut HashSet<Spot>) {
    let mut add = |both: i64| {
        stay.insert((both as i32, (both >> 32) as i32));
    };
    match about {
        Nbt::Number(both) => add(*both),
        Nbt::Longs(all) => all.iter().copied().for_each(add),
        Nbt::Ints(all) => {
            if let [x, z] = all[..] {
                stay.insert((x, z));
            }
        }
        Nbt::List(all) => all.iter().for_each(|part| chunks_in(part, stay)),
        Nbt::Compound(all) => all.iter().for_each(|(_, part)| chunks_in(part, stay)),
        _ => {}
    }
}

fn copy_without(from: &Path, to: &Path, empty: &HashMap<PathBuf, HashSet<Spot>>) -> Result<()> {
    each_file(from, to, |file, target| {
        let none = HashSet::new();
        let gone = |dimension: &Path| empty.get(dimension).unwrap_or(&none);
        if let Some(region) = region_file(file) {
            let gone = gone(&region.dimension);
            let data = fs::read(file)?;
            let left = without(&data, |entry| gone.contains(&entry.spot(region.at)));
            return match left {
                Left::All => fs::copy(file, target).map(drop),
                Left::Some(data) => fs::write(target, data),
                Left::Nothing => Ok(()),
            };
        }
        let dimension = file.parent().and_then(Path::parent);
        if dimension.is_some_and(|dimension| is_own_file(file, gone(dimension))) {
            return Ok(());
        }
        fs::copy(file, target).map(drop)
    })
}

fn is_own_file(file: &Path, gone: &HashSet<Spot>) -> bool {
    let spot = || {
        let name = file.file_name()?.to_str()?;
        let (x, z) = name
            .strip_prefix("c.")?
            .strip_suffix(".mcc")?
            .split_once('.')?;
        Some((x.parse().ok()?, z.parse().ok()?))
    };
    !gone.is_empty() && spot().is_some_and(|spot| gone.contains(&spot))
}

enum Left {
    All,
    Some(Vec<u8>),
    Nothing,
}

/// A region file without some of its chunks. The others move together, exactly as
/// they were.
fn without(data: &[u8], gone: impl Fn(&Entry) -> bool) -> Left {
    let (gone, stay): (Vec<_>, Vec<_>) = entries(data).into_iter().partition(gone);
    if gone.is_empty() {
        return Left::All;
    }
    if stay.is_empty() {
        return Left::Nothing;
    }
    let stay: Option<Vec<_>> = stay.iter().map(|entry| entry.whole(data)).collect();
    // Without all of them something is wrong with this file, so it is left alone.
    stay.map_or(Left::All, |stay| Left::Some(region_of(stay)))
}

/// A chunk on its way to another region file.
pub(super) struct Whole<'a> {
    index: usize,
    sectors: usize,
    chunk: &'a [u8],
    /// When it was saved.
    saved: &'a [u8],
}

pub(super) fn region_of(chunks: Vec<Whole<'_>>) -> Vec<u8> {
    let mut new = vec![0; 2 * SECTOR];
    for one in chunks {
        let at = one.index * 4;
        let start = (new.len() / SECTOR) as u32;
        new[at..at + 3].copy_from_slice(&start.to_be_bytes()[1..]);
        new[at + 3] = u8::try_from(one.sectors).unwrap_or(MOST_SECTORS);
        new[SECTOR + at..SECTOR + at + 4].copy_from_slice(one.saved);
        new.extend(one.chunk);
        new.resize((start as usize + one.sectors) * SECTOR, 0);
    }
    new
}
