//! Works out what Minecraft makes from a seed: biomes, structures and slime chunks.
//! The arithmetic is done by Cubiomes, a library in C. This is the only place that
//! talks to it.

use std::ffi::{CStr, CString, c_char, c_int};

mod ffi {
    use super::{c_char, c_int};

    #[repr(C)]
    pub struct World {
        _private: [u8; 0],
    }

    unsafe extern "C" {
        pub fn py_version(name: *const c_char) -> c_int;
        pub fn py_biome_name(mc: c_int, id: c_int) -> *const c_char;
        pub fn py_biome_generates(mc: c_int, dim: c_int, id: c_int) -> c_int;
        pub fn py_structure_type(name: *const c_char) -> c_int;
        pub fn py_open(mc: c_int, large: c_int, seed: u64, dim: c_int) -> *mut World;
        pub fn py_close(world: *mut World);
        pub fn py_end_ship(world: *const World, x: c_int, z: c_int) -> c_int;
        pub fn py_desert_apples(world: *const World, x: c_int, z: c_int) -> c_int;
        pub fn py_biomes(
            world: *const World,
            scale: c_int,
            x: c_int,
            z: c_int,
            sx: c_int,
            sz: c_int,
            y: c_int,
            out: *mut u8,
        ) -> c_int;
        pub fn py_structures(
            world: *mut World,
            kind: c_int,
            x0: c_int,
            z0: c_int,
            x1: c_int,
            z1: c_int,
            out: *mut c_int,
            max: c_int,
        ) -> c_int;
        pub fn py_spacing(world: *const World, kind: c_int) -> c_int;
        pub fn py_strongholds(world: *const World, out: *mut c_int, max: c_int) -> c_int;
        pub fn py_spawn(world: *const World, out: *mut c_int);
        pub fn py_is_slime_chunk(seed: u64, x: c_int, z: c_int) -> c_int;
    }
}

/// Further than this from the middle, a world ends.
pub const EDGE: i32 = 30_000_000;
/// The most cells that a map can have on each side.
const MAX_SIDE: u32 = 1024;
/// A place without a biome.
pub const NO_BIOME: u8 = 255;

/// Every structure this knows about, in the order they are shown.
pub const STRUCTURES: [&str; 26] = [
    "village",
    "outpost",
    "mansion",
    "camp",
    "desert",
    "jungle",
    "igloo",
    "hut",
    "portal",
    "stronghold",
    "mineshaft",
    "city",
    "trial",
    "trail",
    "treasure",
    "monument",
    "oceanruin",
    "shipwreck",
    "well",
    "geode",
    "fortress",
    "bastion",
    "fossil",
    "netherportal",
    "endcity",
    "gateway",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Dimension {
    Overworld,
    Nether,
    End,
}

impl Dimension {
    fn id(self) -> c_int {
        match self {
            Self::Nether => -1,
            Self::Overworld => 0,
            Self::End => 1,
        }
    }
}

/// A Minecraft version whose worlds can be worked out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(c_int);

impl Version {
    /// Nothing for snapshots, and for versions that are newer than this knows.
    pub fn of(minecraft: &str) -> Option<Self> {
        let mut numbers = minecraft.split('.').map(|n| n.parse::<u32>().ok());
        let (first, second) = (numbers.next()??, numbers.next()??);
        let patch = numbers.next().unwrap_or(Some(0))?;
        if numbers.next().is_some() {
            return None;
        }
        // Worlds stay the same in most small updates, so not every one has a name.
        let name = match (first, second, patch) {
            (1, 16, ..=1) => "1.16.1",
            (1, 19, ..=2) => "1.19.2",
            (1, 21, ..=1) => "1.21.1",
            (1, 21, 2..=3) => "1.21.3",
            (1, 21, 4) => "1.21.4",
            (1, 21, 5) => "1.21.5",
            (1, 21, 6..=8) => "1.21.6",
            (1, 21, 9..=10) => "1.21.9",
            (1, 21, 11) => "1.21.11",
            (1, 0..=20, _) | (26, 1..=4, _) => &format!("{first}.{second}"),
            _ => return None,
        };
        let name = CString::new(name).ok()?;
        // SAFETY: it only reads the text, which ends with a zero.
        let id = unsafe { ffi::py_version(name.as_ptr()) };
        (id > 0).then_some(Self(id))
    }

    /// The biomes that this version makes somewhere in a dimension.
    pub fn biomes(self, dimension: Dimension) -> Vec<(u8, &'static str)> {
        let generates = |id: &u8| {
            // SAFETY: any number is allowed.
            unsafe { ffi::py_biome_generates(self.0, dimension.id(), (*id).into()) != 0 }
        };
        let named = |id| Some((id, self.biome_name(id)?));
        (0..NO_BIOME).filter(generates).filter_map(named).collect()
    }

    /// The name of a biome in the game's files, such as `cherry_grove`.
    pub fn biome_name(self, id: u8) -> Option<&'static str> {
        // SAFETY: any number is allowed, and the names are never freed.
        let name = unsafe {
            let name = ffi::py_biome_name(self.0, id.into());
            (!name.is_null()).then(|| CStr::from_ptr(name))
        };
        name?.to_str().ok()
    }
}

/// Part of a world, in blocks. The end isn't part of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Area {
    pub x: (i32, i32),
    pub z: (i32, i32),
}

/// One dimension of the world that a seed makes.
pub struct World {
    pointer: *mut ffi::World,
}

// SAFETY: it isn't tied to the thread that made it.
unsafe impl Send for World {}

impl Drop for World {
    fn drop(&mut self) {
        // SAFETY: it came from `py_open`, and nothing can use it after this.
        unsafe { ffi::py_close(self.pointer) }
    }
}

impl World {
    /// `large` is the world type with large biomes.
    pub fn new(version: Version, large: bool, seed: i64, dimension: Dimension) -> Self {
        // SAFETY: a `Version` is always one that it knows.
        let pointer = unsafe {
            ffi::py_open(
                version.0,
                large.into(),
                seed.cast_unsigned(),
                dimension.id(),
            )
        };
        assert!(!pointer.is_null(), "out of memory");
        Self { pointer }
    }

    /// The biomes in a square of `side` by `side` cells, row by row. A cell is
    /// `scale` blocks wide: 4, 16, 64 or 256. `x` and `z` are the first cell, and
    /// `y` is the height in steps of 4 blocks, which only matters since 1.18.
    /// Nothing if that isn't possible.
    pub fn biomes(&self, scale: i32, (x, z): (i32, i32), side: u32, y: i32) -> Option<Vec<u8>> {
        let edge = 2 * EDGE / scale.max(1);
        let fits = [4, 16, 64, 256].contains(&scale)
            && (1..=MAX_SIDE).contains(&side)
            && [x, z].iter().all(|at| (-edge..=edge).contains(at))
            && (-16..=80).contains(&y);
        if !fits {
            return None;
        }
        let mut out = vec![NO_BIOME; (side * side) as usize];
        let side = side.cast_signed();
        // SAFETY: there is room for every cell, and the numbers are small enough.
        let failed = unsafe {
            ffi::py_biomes(self.pointer, scale, x, z, side, side, y, out.as_mut_ptr()) != 0
        };
        (!failed).then_some(out)
    }

    /// What is worth going to a structure for, counted: the elytra of an End city
    /// with a ship, and the enchanted golden apples in the chests of a desert
    /// pyramid. Nothing for other structures, or if it can't be worked out.
    pub fn prize(&self, structure: &str, (x, z): (i32, i32)) -> Option<u32> {
        // The loot tables are made when first asked for, which is not safe to do
        // twice at once.
        static TABLES: std::sync::Mutex<()> = std::sync::Mutex::new(());
        // SAFETY: the world is open, and any place may be asked about.
        match structure {
            "endcity" => Some(unsafe { ffi::py_end_ship(self.pointer, x, z) }.unsigned_abs()),
            "desert" => {
                let _one = TABLES
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                u32::try_from(unsafe { ffi::py_desert_apples(self.pointer, x, z) }).ok()
            }
            _ => None,
        }
    }

    /// How large the squares are that have one of these at most, in blocks.
    /// Nothing if this version or dimension doesn't have them.
    pub fn spacing(&self, structure: &str) -> Option<i32> {
        // SAFETY: the kind is one that it knows.
        let spacing = unsafe { ffi::py_spacing(self.pointer, kind(structure)?) };
        (spacing > 0).then_some(spacing)
    }

    /// Where structures of this kind start in an area. Strongholds have
    /// [`Self::strongholds`].
    pub fn structures(&mut self, structure: &str, area: Area) -> Vec<(i32, i32)> {
        let near = |(from, to): (i32, i32)| (from.max(-EDGE), to.min(EDGE));
        let (x, z) = (near(area.x), near(area.z));
        let Some(kind) = kind(structure).filter(|_| structure != "stronghold") else {
            return Vec::new();
        };
        let Some(size) = self.spacing(structure).filter(|_| x.0 < x.1 && z.0 < z.1) else {
            return Vec::new();
        };
        let across = |(from, to): (i32, i32)| ((to - from) / size + 2) as usize;
        let mut out = vec![0; 2 * across(x) * across(z)];
        let max = (out.len() / 2) as c_int;
        // SAFETY: there is room for `max` pairs, and it writes no more than that.
        let found = unsafe {
            ffi::py_structures(
                self.pointer,
                kind,
                x.0,
                z.0,
                x.1,
                z.1,
                out.as_mut_ptr(),
                max,
            )
        };
        out.truncate(2 * found.clamp(0, max) as usize);
        pairs(&out)
    }

    /// All strongholds, the ones nearest to the middle first. Only for the Overworld.
    pub fn strongholds(&self) -> Vec<(i32, i32)> {
        if self.spacing("stronghold").is_none() {
            return Vec::new();
        }
        let mut out = [0; 256];
        // SAFETY: there is room for 128 pairs.
        let found = unsafe { ffi::py_strongholds(self.pointer, out.as_mut_ptr(), 128) };
        pairs(&out[..2 * found.clamp(0, 128) as usize])
    }

    /// About where a new player starts. Only for the Overworld.
    pub fn spawn(&self) -> (i32, i32) {
        let mut out = [0; 2];
        // SAFETY: there is room for one pair.
        unsafe { ffi::py_spawn(self.pointer, out.as_mut_ptr()) };
        (out[0], out[1])
    }
}

fn pairs(all: &[c_int]) -> Vec<(i32, i32)> {
    all.as_chunks().0.iter().map(|&[x, z]| (x, z)).collect()
}

fn kind(structure: &str) -> Option<c_int> {
    let name = CString::new(structure).ok()?;
    // SAFETY: it only reads the text, which ends with a zero.
    let kind = unsafe { ffi::py_structure_type(name.as_ptr()) };
    (kind >= 0).then_some(kind)
}

/// Whether slimes appear in a chunk, whatever its biome is.
pub fn is_slime_chunk(seed: i64, x: i32, z: i32) -> bool {
    // SAFETY: any number is allowed.
    unsafe { ffi::py_is_slime_chunk(seed.cast_unsigned(), x, z) != 0 }
}

/// The seed that the game makes of what someone typed: a number, or any text.
pub fn seed_of(typed: &str) -> Option<i64> {
    let typed = typed.trim();
    if typed.is_empty() {
        return None;
    }
    let as_text = || {
        let hash = |all: i32, unit: u16| all.wrapping_mul(31).wrapping_add(unit.into());
        typed.encode_utf16().fold(0, hash).into()
    };
    Some(typed.parse().unwrap_or_else(|_| as_text()))
}
