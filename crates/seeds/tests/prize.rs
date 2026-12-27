//! What is worth going somewhere for.

use packyard_seeds::{Area, Dimension, Version, World};

const SEED: i64 = 4_815_162_342_108;

fn prizes(minecraft: &str, structure: &str, dimension: Dimension, reach: i32) -> Vec<u32> {
    let mut world = World::new(Version::of(minecraft).unwrap(), false, SEED, dimension);
    let area = Area {
        x: (-reach, reach),
        z: (-reach, reach),
    };
    let found = world.structures(structure, area);
    found
        .into_iter()
        .filter_map(|at| world.prize(structure, at))
        .collect()
}

#[test]
fn some_end_cities_have_a_ship_and_some_dont() {
    let all = prizes("1.21.1", "endcity", Dimension::End, 20_000);
    let ships = all.iter().sum::<u32>() as usize;
    assert!(ships > 0 && ships < all.len(), "{ships} of {}", all.len());
}

#[test]
fn a_few_desert_pyramids_have_enchanted_golden_apples() {
    for minecraft in ["1.21.1", "1.21.11", "26.3"] {
        let all = prizes(minecraft, "desert", Dimension::Overworld, 40_000);
        let with = all.iter().filter(|&&n| n > 0).count();
        // Four chests of 2 to 4 rolls, each 2 in 247, is about one pyramid in ten.
        let share = with as f64 / all.len() as f64;
        assert!(
            all.len() > 50 && (0.03..0.2).contains(&share),
            "{with} of {}",
            all.len()
        );
    }
}

#[test]
fn says_nothing_where_it_cant_be_known() {
    assert_eq!(prizes("1.19.4", "desert", Dimension::Overworld, 5_000), []);
    assert_eq!(prizes("1.21.1", "village", Dimension::Overworld, 5_000), []);
}
