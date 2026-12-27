//! What a world already has: which chunks there are, and their real biomes, which
//! can differ from what the seed alone would make.

use std::{
    collections::HashMap,
    fs::File,
    io::Read,
    path::{Path, PathBuf},
};

use serde::Serialize;

use super::{
    Store,
    area::dimensions,
    land::{Entry, SIDE, entries},
    settings::read_bytes,
    worlds::existing,
};
use crate::{MapDimension, Result, SeedView, TILE, map_info, nbt::Nbt};

/// Looking at every chunk of a larger part of a world would take too long.
const WIDEST_SCALE: i32 = 16;

/// A cell of a tile: its place in it, and the block it stands for.
type Cell = (usize, i32, i32);

impl Store {
    /// Where the region files of one dimension of a world are.
    fn regions_of(
        &self,
        id: &str,
        world: &str,
        dimension: MapDimension,
    ) -> Result<Option<PathBuf>> {
        let world = existing(&self.folder(id)?, world)?;
        let name = match dimension {
            MapDimension::Overworld => "minecraft:overworld",
            MapDimension::Nether => "minecraft:the_nether",
            MapDimension::End => "minecraft:the_end",
        };
        let inside = dimensions(&world).remove(name);
        Ok(inside.map(|inside| world.join(inside).join("region")))
    }

    /// The chunks that a world has in a dimension.
    pub fn explored_chunks(
        &self,
        id: &str,
        world: &str,
        dimension: MapDimension,
    ) -> Result<Vec<(i32, i32)>> {
        let Some(folder) = self.regions_of(id, world, dimension)? else {
            return Ok(Vec::new());
        };
        let mut all = Vec::new();
        for file in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let Some(region) = region_of(&file.file_name().to_string_lossy()) else {
                continue;
            };
            // Only the start of the file says which chunks are in it.
            let mut head = vec![0; 8192];
            let read = File::open(file.path()).and_then(|mut f| f.read_exact(&mut head));
            if read.is_ok() {
                all.extend(entries(&head).iter().map(|entry| entry.spot(region)));
            }
        }
        Ok(all)
    }

    /// Puts the biomes that the world has over a tile of the map.
    #[allow(clippy::too_many_arguments)]
    pub fn explored_tile(
        &self,
        id: &str,
        world: &str,
        view: &SeedView,
        scale: i32,
        x: i32,
        z: i32,
        tile: &mut [u8],
    ) -> Result<()> {
        if scale > WIDEST_SCALE {
            return Ok(());
        }
        let Some(folder) = self.regions_of(id, world, view.dimension)? else {
            return Ok(());
        };
        let Some(info) = map_info(&view.minecraft) else {
            return Ok(());
        };
        let ids: HashMap<&str, u8> = info.biomes.iter().map(|b| (b.key, b.id)).collect();
        // The cells of each chunk, with the block that each stands for.
        let mut chunks: HashMap<(i32, i32), Vec<Cell>> = HashMap::new();
        let cells = TILE.cast_signed();
        for (index, _) in tile.iter().enumerate() {
            let at = |tile: i32, cell: i32| {
                let cell = tile.saturating_mul(cells).saturating_add(cell);
                cell.saturating_mul(scale).saturating_add(scale / 2)
            };
            let (bx, bz) = (at(x, index as i32 % cells), at(z, index as i32 / cells));
            chunks
                .entry((bx >> 4, bz >> 4))
                .or_default()
                .push((index, bx, bz));
        }
        let surface = view.dimension == MapDimension::Overworld;
        read_chunks(&folder, &chunks, |chunk, cells| {
            for &(index, bx, bz) in cells {
                let biome = chunk.biome(bx & 15, bz & 15, surface);
                let id = biome.and_then(|name| ids.get(name.trim_start_matches("minecraft:")));
                if let Some(&id) = id {
                    tile[index] = id;
                }
            }
        });
        Ok(())
    }
}

/// How wide a tile of the world map is, in cells.
const WORLD_TILE: i32 = 128;
/// From here down the Nether is looked at, under its roof.
const NETHER_TOP: i32 = 100;

/// A square of a world seen from above.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WorldTile {
    /// Block names without `minecraft:`. The first stands for nothing saved.
    pub palette: Vec<String>,
    /// Places in the palette, by row and column.
    pub blocks: Vec<u16>,
    /// How high each block is.
    pub heights: Vec<i16>,
}

impl Store {
    /// The highest blocks over a square of a world. Each cell stands for `step`
    /// by `step` blocks, and `x` and `z` count squares.
    pub fn world_tile(
        &self,
        id: &str,
        world: &str,
        dimension: MapDimension,
        step: i32,
        x: i32,
        z: i32,
    ) -> Result<WorldTile> {
        let size = (WORLD_TILE * WORLD_TILE) as usize;
        let mut tile = WorldTile {
            palette: vec![String::new()],
            blocks: vec![0; size],
            heights: vec![0; size],
        };
        let step = step.clamp(1, 8);
        let Some(folder) = self.regions_of(id, world, dimension)? else {
            return Ok(tile);
        };
        let mut chunks: HashMap<(i32, i32), Vec<Cell>> = HashMap::new();
        for index in 0..size {
            let at = |tile: i32, cell: usize| {
                let cell = tile.saturating_mul(WORLD_TILE).saturating_add(cell as i32);
                cell.saturating_mul(step)
            };
            let width = WORLD_TILE as usize;
            let (bx, bz) = (at(x, index % width), at(z, index / width));
            chunks
                .entry((bx >> 4, bz >> 4))
                .or_default()
                .push((index, bx, bz));
        }
        let under_roof = (dimension == MapDimension::Nether).then_some(NETHER_TOP);
        read_chunks(&folder, &chunks, |chunk, cells| {
            for &(index, bx, bz) in cells {
                let Some((name, y)) = chunk.top(bx & 15, bz & 15, under_roof) else {
                    continue;
                };
                let name = name.trim_start_matches("minecraft:");
                let at = tile.palette.iter().position(|n| n == name);
                let at = at.unwrap_or_else(|| {
                    tile.palette.push(name.to_owned());
                    tile.palette.len() - 1
                });
                tile.blocks[index] = at as u16;
                tile.heights[index] = y as i16;
            }
        });
        Ok(tile)
    }
}

/// Calls `found` with every chunk that is saved, of those that have cells.
fn read_chunks(
    folder: &Path,
    chunks: &HashMap<(i32, i32), Vec<Cell>>,
    mut found: impl FnMut(&Chunk, &[Cell]),
) {
    let mut regions: HashMap<(i32, i32), Vec<(i32, i32)>> = HashMap::new();
    for &(cx, cz) in chunks.keys() {
        let region = (cx.div_euclid(SIDE), cz.div_euclid(SIDE));
        regions.entry(region).or_default().push((cx, cz));
    }
    for (region, wanted) in regions {
        let path = folder.join(format!("r.{}.{}.mca", region.0, region.1));
        // A file that can't be read is left out.
        let Ok(Some(data)) = read_bytes(&path) else {
            continue;
        };
        let saved: HashMap<(i32, i32), Entry> = entries(&data)
            .into_iter()
            .map(|entry| (entry.spot(region), entry))
            .collect();
        for spot in wanted {
            let content = saved
                .get(&spot)
                .and_then(|e| e.content(&data, &path, spot, &mut 0));
            if let Some(chunk) = content.and_then(|c| Chunk::read(&c)) {
                found(&chunk, &chunks[&spot]);
            }
        }
    }
}

/// `r.1.-2.mca` is the region at 1, -2.
fn region_of(name: &str) -> Option<(i32, i32)> {
    let mut parts = name.strip_prefix("r.")?.strip_suffix(".mca")?.split('.');
    let at = (parts.next()?.parse().ok()?, parts.next()?.parse().ok()?);
    parts.next().is_none().then_some(at)
}

/// What the map needs of a chunk, as Minecraft has written it since 1.18.
struct Chunk(Nbt);

impl Chunk {
    fn read(content: &[u8]) -> Option<Self> {
        Nbt::parse_parts(content, &["sections", "Heightmaps", "yPos"]).map(Self)
    }

    /// The height of the highest block, 7 to a number with 9 bits each.
    fn height(&self, x: i32, z: i32) -> Option<i32> {
        let Nbt::Longs(all) = self.0.get("Heightmaps")?.get("WORLD_SURFACE")? else {
            return None;
        };
        let at = (z * 16 + x) as usize;
        let above = (all.get(at / 7)?.cast_unsigned() >> (at % 7 * 9)) & 511;
        let lowest = self.0.number("yPos").unwrap_or(-4) * 16;
        Some(i32::try_from(lowest).ok()? + above as i32 - 1)
    }

    /// The block at a height, and its name.
    fn block(&self, x: i32, y: i32, z: i32) -> Option<&str> {
        let Nbt::List(sections) = self.0.get("sections")? else {
            return None;
        };
        let section = sections
            .iter()
            .find(|s| s.number("Y") == Some((y >> 4).into()))?;
        let states = section.get("block_states")?;
        let Nbt::List(palette) = states.get("palette")? else {
            return None;
        };
        let index = match states.get("data") {
            Some(Nbt::Longs(data)) => {
                // At least 4 bits, and none split over two numbers.
                let bits = (usize::BITS - (palette.len().max(2) - 1).leading_zeros()).max(4);
                let bits = bits as usize;
                let at = (((y & 15) << 8) | (z << 4) | x) as usize;
                let number = data.get(at / (64 / bits))?.cast_unsigned();
                (number >> (at % (64 / bits) * bits)) as usize & ((1 << bits) - 1)
            }
            _ => 0,
        };
        palette.get(index)?.block_name()
    }

    /// The highest block of a column, and its height. With `under_roof`, the first
    /// one below the air under that height.
    fn top(&self, x: i32, z: i32, under_roof: Option<i32>) -> Option<(&str, i32)> {
        let air = |name: &str| name.ends_with("air");
        if let Some(start) = under_roof {
            let mut seen_air = false;
            for y in (0..=start).rev() {
                let name = self.block(x, y, z)?;
                if air(name) {
                    seen_air = true;
                } else if seen_air {
                    return Some((name, y));
                }
            }
            return self.block(x, start, z).map(|name| (name, start));
        }
        let y = self.height(x, z)?;
        let name = self.block(x, y, z)?;
        (!air(name)).then_some((name, y))
    }

    /// The biome at a place in the chunk, at the surface or else at the height the
    /// seed map looks at.
    fn biome(&self, x: i32, z: i32, surface: bool) -> Option<&str> {
        let y = if surface { self.height(x, z)? } else { 64 };
        let Nbt::List(sections) = self.0.get("sections")? else {
            return None;
        };
        let section = sections
            .iter()
            .find(|s| s.number("Y") == Some((y >> 4).into()))?;
        let biomes = section.get("biomes")?;
        let Nbt::List(palette) = biomes.get("palette")? else {
            return None;
        };
        let index = match biomes.get("data") {
            Some(Nbt::Longs(data)) => {
                // As many bits as the palette needs. None is split over two numbers.
                let bits = (usize::BITS - (palette.len().max(2) - 1).leading_zeros()) as usize;
                let at = ((((y & 15) >> 2) << 4) | ((z >> 2) << 2) | (x >> 2)) as usize;
                let each = 64 / bits;
                let number = data.get(at / each)?.cast_unsigned();
                (number >> (at % each * bits)) as usize & ((1 << bits) - 1)
            }
            _ => 0,
        };
        match palette.get(index)? {
            Nbt::Text(name) => Some(name),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_top_block_also_under_a_roof() {
        let named = |name: &str| Nbt::Compound(vec![("Name".into(), Nbt::Text(name.into()))]);
        // Stone at the bottom, air above it, stone as a roof.
        let mut data = vec![0i64; 256];
        for y in 0..16 {
            let which = i64::from(y == 0 || y == 15);
            for at in y * 256..(y + 1) * 256 {
                data[at / 16] |= which << (at % 16 * 4);
            }
        }
        let states = Nbt::Compound(vec![
            (
                "palette".into(),
                Nbt::List(vec![named("minecraft:air"), named("minecraft:stone")]),
            ),
            ("data".into(), Nbt::Longs(data)),
        ]);
        let section = Nbt::Compound(vec![
            ("Y".into(), Nbt::Byte(0)),
            ("block_states".into(), states),
        ]);
        let chunk = Chunk(Nbt::Compound(vec![(
            "sections".into(),
            Nbt::List(vec![section]),
        )]));
        assert_eq!(chunk.top(3, 5, Some(15)), Some(("minecraft:stone", 0)));
        assert_eq!(chunk.block(3, 15, 5), Some("minecraft:stone"));
        assert_eq!(chunk.block(3, 1, 5), Some("minecraft:air"));
    }

    #[test]
    fn reads_block_names_as_every_version_writes_them() {
        let text = |t: &str| Nbt::Text(t.into());
        let named = |key: &str| Nbt::Compound(vec![(key.into(), text("minecraft:stone"))]);
        // Before 26.4, then as 26.4 does in a mixed list, and on its own.
        for block in [
            named("Name"),
            named("id"),
            named(""),
            text("minecraft:stone"),
        ] {
            assert_eq!(block.block_name(), Some("minecraft:stone"), "{block:?}");
        }
    }

    #[test]
    fn reads_the_biome_at_the_surface() {
        let compound = |all: Vec<(&str, Nbt)>| {
            Nbt::Compound(all.into_iter().map(|(n, v)| (n.into(), v)).collect())
        };
        // Every column is 133 blocks above the lowest, so the surface is at y 68.
        let heights = (0..37).map(|_| (0..7).fold(0, |all, i| all | (133 << (i * 9))));
        let text = |t: &str| Nbt::Text(t.into());
        // Two biomes, so a bit each: the second is in the cells with an odd x.
        let biomes = compound(vec![
            (
                "palette",
                Nbt::List(vec![text("minecraft:plains"), text("minecraft:desert")]),
            ),
            (
                "data",
                Nbt::Longs(vec![0xaaaa_aaaa_aaaa_aaaa_u64.cast_signed()]),
            ),
        ]);
        let section = compound(vec![("Y", Nbt::Byte(4)), ("biomes", biomes)]);
        let chunk = Chunk(compound(vec![
            (
                "Heightmaps",
                compound(vec![("WORLD_SURFACE", Nbt::Longs(heights.collect()))]),
            ),
            ("yPos", Nbt::Number(-4)),
            ("sections", Nbt::List(vec![section])),
        ]));

        assert_eq!(chunk.height(3, 9), Some(68));
        assert_eq!(chunk.biome(1, 0, true), Some("minecraft:plains"));
        assert_eq!(chunk.biome(5, 0, true), Some("minecraft:desert"));
        assert_eq!(region_of("r.1.-2.mca"), Some((1, -2)));
        assert_eq!(region_of("r.1.mca"), None);
    }
}
