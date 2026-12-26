//! Making a world smaller.

use std::collections::BTreeMap;

use flate2::{Compression, write::ZlibEncoder};

use super::{
    worlds::{compound, file},
    *,
};
use crate::nbt::tests::{named, text};

type Spot = (i32, i32);

/// A region file with these chunks, whose places start at 0.
pub(super) fn region(chunks: &[(Spot, &[u8])]) -> Vec<u8> {
    let mut data = vec![0; 8192];
    for ((x, z), content) in chunks {
        let mut zip = ZlibEncoder::new(Vec::new(), Compression::fast());
        zip.write_all(content).unwrap();
        let packed = zip.finish().unwrap();
        let start = data.len() / 4096;
        data.extend((packed.len() as u32 + 1).to_be_bytes());
        data.push(2);
        data.extend(&packed);
        data.resize(data.len().next_multiple_of(4096), 0);
        let sectors = data.len() / 4096 - start;
        let at = ((x & 31) + (z & 31) * 32) as usize * 4;
        let place = (start as u32) << 8 | sectors as u32;
        data[at..at + 4].copy_from_slice(&place.to_be_bytes());
        data[4096 + at..4100 + at].copy_from_slice(&(*x as u32).to_be_bytes());
    }
    data
}

/// The chunks in a region file at the start, with when they were saved.
pub(super) fn chunks(data: &[u8]) -> BTreeMap<Spot, (u32, Vec<u8>)> {
    let number = |at: usize| u32::from_be_bytes(data[at..at + 4].try_into().unwrap());
    let all = (0..1024).filter(|i| number(i * 4) != 0);
    all.map(|i| {
        let place = number(i * 4);
        let start = (place >> 8) as usize * 4096;
        let whole = data[start..start + (place & 255) as usize * 4096].to_vec();
        (
            (i as i32 % 32, i as i32 / 32),
            (number(4096 + i * 4), whole),
        )
    })
    .collect()
}

pub(super) fn chunk(seconds: i64, blocks: &[Vec<u8>]) -> Vec<u8> {
    let count = (blocks.len() as u32).to_be_bytes();
    let blocks = [&[10][..], &count, &blocks.concat()].concat();
    let time = named(4, "InhabitedTime", &(seconds * 20).to_be_bytes());
    compound("", &[time, named(9, "block_entities", &blocks)])
}

fn block(id: &str, more: &[Vec<u8>]) -> Vec<u8> {
    [&named(8, "id", &text(id))[..], &more.concat(), &[0]].concat()
}

#[tokio::test]
async fn takes_out_only_land_where_nobody_was() {
    let w = World::new().await;
    let pack = w.pack().await;
    let id = &pack.id;
    // Region 2, 2 is far from the start. Its first chunk is 64, 64.
    let loot = named(8, "LootTable", &text("minecraft:chests/village"));
    let chest = |more: &[Vec<u8>]| block("minecraft:chest", more);
    let mut land: BTreeMap<Spot, Vec<u8>> = BTreeMap::new();
    for x in 0..32 {
        for z in 0..32 {
            land.insert((x, z), chunk(0, &[]));
        }
    }
    land.insert((2, 2), chunk(90, &[]));
    land.insert((10, 2), chunk(20, &[]));
    land.insert((20, 2), chunk(0, &[chest(&[])]));
    let natural = [chest(&[loot]), block("minecraft:mob_spawner", &[])];
    land.insert((28, 2), chunk(0, &natural));
    land.insert((2, 20), b"damaged".to_vec());
    let land: Vec<_> = land.iter().map(|(at, c)| (*at, &c[..])).collect();
    let before = region(&land);
    w.write(&pack, "saves/Home/region/r.2.2.mca", &before);

    let pet = [&named(8, "Owner", &text("me"))[..], &[0]].concat();
    let pets = [&[10, 0, 0, 0, 1][..], &pet].concat();
    let pets = compound("", &[named(9, "Entities", &pets)]);
    let cows = compound("", &[named(9, "Entities", &[0; 5])]);
    let entities = region(&[((10, 20), &pets), ((28, 28), &cows)]);
    w.write(&pack, "saves/Home/entities/r.2.2.mca", entities);
    let portal = compound("", &[named(8, "type", &text("minecraft:nether_portal"))]);
    let places = region(&[((20, 20), &portal)]);
    w.write(&pack, "saves/Home/poi/r.2.2.mca", places);
    // 28, 20 in that region is kept loaded.
    let forced = ((64_i64 + 20) << 32 | (64 + 28)).to_be_bytes();
    let forced = named(12, "Forced", &[&[0, 0, 0, 1][..], &forced].concat());
    w.write(&pack, "saves/Home/data/chunks.dat", file("data", &[forced]));

    // Nobody was in this part of the Nether at all, but the start always stays.
    let empty = chunk(1, &[]);
    let nether = "saves/Home/DIM-1/region";
    w.write(
        &pack,
        &format!("{nether}/r.3.3.mca"),
        region(&[((0, 0), &empty)]),
    );
    w.write(
        &pack,
        &format!("{nether}/r.0.0.mca"),
        region(&[((0, 0), &empty)]),
    );
    w.write(&pack, &format!("{nether}/c.96.96.mcc"), "large");
    let pos = |n: f64| n.to_be_bytes();
    let pos = [
        &[6, 0, 0, 0, 3][..],
        &pos(-8000.5),
        &pos(64.0),
        &pos(-8000.5),
    ]
    .concat();
    let player = compound("Player", &[named(9, "Pos", &pos)]);
    w.write(&pack, "saves/Home/level.dat", file("Data", &[player]));
    // -8000 is in chunk -501, which is in region -16.
    let here = region(&[((-501, -501), &empty), ((-490, -490), &empty)]);
    w.write(&pack, "saves/Home/region/r.-16.-16.mca", here);

    let found = w.store.land(id, "Home", &quiet).unwrap();
    assert_eq!(found.chunks, 1024 + 2 + 2);
    let counts: Vec<_> = found
        .choices
        .iter()
        .map(|c| (c.seconds, c.chunks))
        .collect();
    // Those that stay take the eight around them along.
    let some = 1024 + 2;
    assert_eq!(
        counts,
        [(15, some - 7 * 9), (60, some - 6 * 9), (300, some - 5 * 9)]
    );
    assert!(found.choices[1].bytes >= (some as u64 - 6 * 9) * 4096);

    w.store.make_smaller(id, "Home", 60, &quiet).unwrap();
    let after = fs::read(w.file(&pack, "saves/Home/region/r.2.2.mca")).unwrap();
    let (old, new) = (chunks(&before), chunks(&after));
    assert_eq!(new.len(), 6 * 9);
    assert_eq!(after.len(), 8192 + 6 * 9 * 4096);
    assert!(new.iter().all(|(at, chunk)| old[at] == *chunk));
    for stays in [
        (2, 2),
        (1, 3),
        (20, 2),
        (2, 20),
        (10, 20),
        (20, 20),
        (28, 20),
    ] {
        assert!(new.contains_key(&stays), "{stays:?}");
    }
    assert!(!new.contains_key(&(10, 2)) && !new.contains_key(&(28, 2)));
    let entities = fs::read(w.file(&pack, "saves/Home/entities/r.2.2.mca")).unwrap();
    assert_eq!(chunks(&entities).keys().collect::<Vec<_>>(), [&(10, 20)]);
    assert!(!w.file(&pack, &format!("{nether}/r.3.3.mca")).exists());
    assert!(!w.file(&pack, &format!("{nether}/c.96.96.mcc")).exists());
    assert!(w.file(&pack, &format!("{nether}/r.0.0.mca")).exists());
    let here = fs::read(w.file(&pack, "saves/Home/region/r.-16.-16.mca")).unwrap();
    assert_eq!(chunks(&here).len(), 1);

    // It isn't cleaned up by itself, and brings everything back.
    let backup = w.store.worlds(id).unwrap()[0].backups[0].clone();
    assert!(backup.by_hand);
    assert_eq!(backup.reason, "Before making it smaller");
    let again = w.store.make_smaller(id, "Home", 60, &quiet);
    assert!(again.unwrap_err().to_string().contains("no land"));
    assert!(w.store.make_smaller(id, "Home", 61, &quiet).is_err());
    w.store.restore_world(id, "Home", &backup.id).unwrap();
    let back = fs::read(w.file(&pack, "saves/Home/region/r.2.2.mca")).unwrap();
    assert_eq!(back, before);
}

#[tokio::test]
async fn leaves_a_world_alone_that_it_cannot_read() {
    let w = World::new().await;
    let pack = w.pack().await;
    w.build(&pack, "Home", "not a region file");
    let found = w.store.land(&pack.id, "Home", &quiet).unwrap();
    assert_eq!(found.chunks, 0);
    // Packed in a way that only some servers use.
    let mut odd = region(&[((0, 0), &chunk(0, &[]))]);
    odd[8196] = 4;
    w.write(&pack, "saves/Home/region/r.5.5.mca", odd);
    let found = w.store.land(&pack.id, "Home", &quiet).unwrap();
    assert_eq!(found.choices[2].chunks, 0);
    // Half of a file.
    let half = &region(&[((0, 0), &chunk(0, &[]))])[..8200];
    w.write(&pack, "saves/Home/region/r.5.5.mca", half);
    let found = w.store.land(&pack.id, "Home", &quiet).unwrap();
    assert_eq!(found.choices[2].chunks, 0);
    assert!(w.store.worlds(&pack.id).unwrap()[0].backups.is_empty());
}

#[test]
fn stops_when_the_player_cancels() {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let (w, pack) = runtime.block_on(async {
        let w = World::new().await;
        let pack = w.pack().await;
        (w, pack)
    });
    let land = region(&[((0, 0), &chunk(0, &[]))]);
    w.build(&pack, "Home", "x");
    w.write(&pack, "saves/Home/region/r.5.5.mca", land);
    let stop = crate::Stop::default();
    stop.stop();
    let work = || w.store.make_smaller(&pack.id, "Home", 60, &quiet);
    assert!(matches!(stop.during(work), Err(Error::Stopped)));
    let world = &w.store.worlds(&pack.id).unwrap()[0];
    assert!(world.here && world.backups.is_empty());
}
