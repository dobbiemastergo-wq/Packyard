//! Compares with what Minecraft itself makes. `located.txt` is what `/locate` said
//! on Mojang's own servers, for a world with the seed below: the version, the
//! structure, where it was asked, and where it is. A star means that only one of
//! the kinds of this structure was asked for, so others can be nearer.

use std::collections::HashMap;

use packyard_seeds::{Area, Dimension, Version, World};

const SEED: i64 = 4_815_162_342_108;

fn dimension(structure: &str) -> Dimension {
    match structure {
        "fortress" | "bastion" | "fossil" | "netherportal" => Dimension::Nether,
        "endcity" => Dimension::End,
        _ => Dimension::Overworld,
    }
}

#[test]
fn finds_what_the_game_finds() {
    let mut worlds: HashMap<(&str, u8), World> = HashMap::new();
    let mut wrong = HashMap::<_, [u32; 3]>::new();
    for line in include_str!("located.txt").lines() {
        let parts: Vec<_> = line.split(' ').collect();
        let [minecraft, structure, ref numbers @ ..] = parts[..] else {
            panic!("{line}");
        };
        let numbers: Vec<i32> = numbers.iter().map(|n| n.parse().unwrap()).collect();
        let [from_x, from_z, x, z] = numbers[..] else {
            panic!("{line}");
        };
        let one_kind = structure.ends_with('*');
        let structure = structure.trim_end_matches('*');
        let dimension = dimension(structure);
        let world = worlds
            .entry((minecraft, dimension as u8))
            .or_insert_with(|| {
                World::new(Version::of(minecraft).unwrap(), false, SEED, dimension)
            });
        let count = wrong.entry((minecraft, structure)).or_default();
        count[0] += 1;
        let same = |&(a, b): &(i32, i32)| a >> 4 == x >> 4 && b >> 4 == z >> 4;
        let far = |(a, b): (i32, i32)| (a - from_x).abs().max((b - from_z).abs());
        if structure == "stronghold" {
            if !world.strongholds().iter().any(same) {
                println!("missing: {line}");
                count[1] += 1;
            }
            continue;
        }
        let around = |at: i32, by: i32| (at - by, at + by);
        let here = Area {
            x: around(x, 32),
            z: around(z, 32),
        };
        if !world.structures(structure, here).iter().any(same) {
            println!("missing: {line}");
            count[1] += 1;
        }
        // The game looks at squares around the player, from near to far.
        let near = far((x, z)) - 2 * world.spacing(structure).unwrap();
        if near > 0 && !one_kind {
            let nearer = world.structures(
                structure,
                Area {
                    x: around(from_x, near),
                    z: around(from_z, near),
                },
            );
            if !nearer.is_empty() {
                println!("too many: {line} {nearer:?}");
                count[2] += nearer.len() as u32;
            }
        }
    }
    let mut bad: Vec<_> = wrong.iter().filter(|(_, n)| n[1] + n[2] > 0).collect();
    bad.sort();
    assert!(bad.is_empty(), "asked, missing, too many: {bad:#?}");
}
