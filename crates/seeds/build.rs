use std::{fs, path::Path};

fn main() {
    let mut build = cc::Build::new();
    for folder in [
        "cubiomes",
        "cubiomes/features",
        "cubiomes/loot",
        "cubiomes/loot/loot_tables/chests",
    ] {
        for file in fs::read_dir(folder).unwrap() {
            let file = file.unwrap().path();
            if file.extension().is_some_and(|e| e == "c") {
                build.file(file);
            }
        }
    }
    println!("cargo::rerun-if-changed=cubiomes");
    println!("cargo::rerun-if-changed=src/shim.c");
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        let header = Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("src/msvc.h");
        build.flag(format!("/FI{}", header.display()));
    }
    println!("cargo::rerun-if-changed=src/msvc.h");
    build
        .file("src/shim.c")
        .include(Path::new("cubiomes"))
        // A map is a lot of arithmetic, also while testing.
        .opt_level(2)
        .define("NDEBUG", None)
        .flag_if_supported("-fwrapv")
        .warnings(false)
        .compile("cubiomes");
}
