//! Getting one area of a world back from a backup.

use super::{
    land::{chunk, chunks, region},
    worlds::{compound, file},
    *,
};
use crate::{
    Area,
    nbt::tests::{named, text},
};

fn area(x: i32, z: i32, reach: i32) -> Area {
    Area {
        dimension: "minecraft:overworld".into(),
        x,
        z,
        reach,
    }
}

impl World {
    fn newest(&self, pack: &Pack) -> crate::WorldBackup {
        let worlds = self.store.worlds(&pack.id).unwrap();
        worlds[0].backups[0].clone()
    }

    fn level_at(&self, pack: &Pack, x: f64, z: f64) {
        let pos = [
            &[6, 0, 0, 0, 3][..],
            &x.to_be_bytes(),
            &[0; 8],
            &z.to_be_bytes(),
        ]
        .concat();
        let place = named(8, "Dimension", &text("minecraft:the_nether"));
        let player = compound("Player", &[named(9, "Pos", &pos), place]);
        self.write(pack, "saves/Home/level.dat", file("Data", &[player]));
    }
}

#[tokio::test]
async fn brings_back_only_the_area() {
    let w = World::new().await;
    let pack = w.pack().await;
    let id = &pack.id;
    let (old, new) = (chunk(1, &[]), chunk(2, &[]));
    let whole = |content: &[u8]| {
        let spots = (0..32).flat_map(|x| (0..32).map(move |z| (x, z)));
        let all: Vec<_> = spots.map(|spot| (spot, content)).collect();
        region(&all)
    };
    w.level_at(&pack, -20.5, 40.0);
    // The area is around the corner of four region files.
    let regions = ["r.0.0", "r.-1.0", "r.0.-1", "r.-1.-1"];
    for name in regions {
        w.write(&pack, &format!("saves/Home/region/{name}.mca"), whole(&old));
    }
    w.write(&pack, "saves/Home/DIM-1/region/r.0.0.mca", whole(&old));
    let cow = region(&[((1, 1), &old), ((9, 9), &old)]);
    w.write(&pack, "saves/Home/entities/r.0.0.mca", &cow);
    w.store.back_up_world(id, "Home").unwrap();
    let backup = w.newest(&pack);

    for name in &regions[..3] {
        w.write(&pack, &format!("saves/Home/region/{name}.mca"), whole(&new));
    }
    // This one is damaged, and there are creepers now.
    w.write(&pack, "saves/Home/region/r.-1.-1.mca", "");
    let creepers = region(&[((0, 0), &new), ((9, 9), &new)]);
    w.write(&pack, "saves/Home/entities/r.0.0.mca", creepers);
    w.write(&pack, "saves/Home/region/c.1.1.mcc", "too large");
    w.write(&pack, "saves/Home/region/c.9.9.mcc", "too large");

    let choices = w.store.area_choices(id, "Home", &backup.id).unwrap();
    let names: Vec<_> = choices.dimensions.iter().map(|d| &d.name).collect();
    assert_eq!(names, ["Overworld", "The nether"]);
    let standing = choices.standing.unwrap();
    assert_eq!(standing.dimension, "minecraft:the_nether");
    assert_eq!((standing.x, standing.z), (-21, 40));

    let all = w.store.restore_area(id, "Home", &backup.id, &area(5, 5, 3));
    assert!(all.unwrap());
    let read = |path: &str| fs::read(w.file(&pack, &format!("saves/Home/{path}"))).unwrap();
    let (before, after) = (chunks(&whole(&old)), chunks(&whole(&new)));
    let now = chunks(&read("region/r.0.0.mca"));
    assert_eq!(now.len(), 1024);
    for (spot, (_, content)) in &now {
        let inside = spot.0 <= 3 && spot.1 <= 3;
        let wanted = if inside { &before } else { &after };
        assert_eq!(*content, wanted[spot].1, "{spot:?}");
    }
    let damaged = chunks(&read("region/r.-1.-1.mca"));
    assert_eq!(damaged.len(), 9, "only the area comes back");
    let near = &chunks(&read("region/r.-1.0.mca"));
    assert_eq!(near[&(31, 0)].1, before[&(31, 0)].1);
    assert_eq!(near[&(28, 0)].1, after[&(28, 0)].1);
    let animals = chunks(&read("entities/r.0.0.mca"));
    assert_eq!(animals.keys().collect::<Vec<_>>(), [&(1, 1), &(9, 9)]);
    assert_eq!(
        animals[&(9, 9)].1,
        chunks(&region(&[((9, 9), &new)]))[&(9, 9)].1
    );
    assert!(!w.file(&pack, "saves/Home/region/c.1.1.mcc").exists());
    assert!(w.file(&pack, "saves/Home/region/c.9.9.mcc").exists());
    assert_eq!(read("DIM-1/region/r.0.0.mca"), whole(&old));

    // It can be undone, and what goes wrong changes nothing.
    let undo = w.newest(&pack);
    assert_eq!(undo.reason, "Before getting an area back");
    for wrong in [area(5000, 0, 1), area(0, 0, 2), area(i32::MAX, 0, 1)] {
        assert!(
            w.store
                .restore_area(id, "Home", &backup.id, &wrong)
                .is_err()
        );
    }
    assert_eq!(w.newest(&pack), undo);
    let part = w
        .store
        .restore_area(id, "Home", &backup.id, &area(511, 0, 1));
    assert!(!part.unwrap(), "nobody had been to the other half");
    w.store.restore_world(id, "Home", &undo.id).unwrap();
    assert_eq!(read("region/r.0.0.mca"), whole(&new));
}

#[tokio::test]
async fn brings_back_large_chunks_in_folders_of_another_version() {
    let w = World::new().await;
    let pack = w.pack().await;
    let id = &pack.id;
    let old = chunk(1, &[]);
    w.level_at(&pack, 0.0, 0.0);
    // Its first byte after the length says that it has a file of its own.
    let mut large = region(&[((0, 0), &old), ((1, 0), b"damaged")]);
    large[8196] |= 0x80;
    let mut zip = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
    zip.write_all(&old).unwrap();
    let own = zip.finish().unwrap();
    w.write(&pack, "saves/Home/region/r.0.0.mca", &large);
    w.write(&pack, "saves/Home/region/c.0.0.mcc", &own);
    w.store.back_up_world(id, "Home").unwrap();
    let backup = w.newest(&pack);

    fs::remove_dir_all(w.file(&pack, "saves/Home/region")).unwrap();
    let now = "saves/Home/dimensions/minecraft/overworld/region";
    let here = region(&[((0, 0), &chunk(2, &[])), ((1, 0), &chunk(3, &[]))]);
    w.write(&pack, &format!("{now}/r.0.0.mca"), &here);
    let all = w.store.restore_area(id, "Home", &backup.id, &area(0, 0, 1));
    assert!(!all.unwrap());
    let after = chunks(&fs::read(w.file(&pack, &format!("{now}/r.0.0.mca"))).unwrap());
    assert_eq!(after[&(0, 0)].1, chunks(&large)[&(0, 0)].1);
    assert_eq!(
        after[&(1, 0)].1,
        chunks(&here)[&(1, 0)].1,
        "not a damaged one"
    );
    let file = w.file(&pack, &format!("{now}/c.0.0.mcc"));
    assert_eq!(fs::read(file).unwrap(), own);
    assert!(!w.file(&pack, "saves/Home/region").exists());
}
