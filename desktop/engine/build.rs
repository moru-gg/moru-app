//! Puts Mangchi, the mod that shows the translations, into the program when `MORU_MANGCHI` names its jar. A program made
//! without it starts games without it.

use std::{env, fs, path::PathBuf};

fn main() {
    println!("cargo::rerun-if-env-changed=MORU_MANGCHI");
    println!("cargo::rerun-if-changed=build.rs");
    let jar = env::var_os("MORU_MANGCHI").filter(|jar| !jar.is_empty());
    let code = match jar.map(PathBuf::from) {
        Some(jar) => {
            println!("cargo::rerun-if-changed={}", jar.display());
            let jar = fs::canonicalize(jar).expect("MORU_MANGCHI names a file");
            let name = jar.file_name().unwrap_or_default().to_string_lossy();
            // By this name it is known in the folder with the mods.
            assert!(
                name.starts_with("mangchi-"),
                "{name} isn't called mangchi-<version>.jar"
            );
            // One that is older than the list knows fewer, and a game with it may not even start.
            let inside = fs::read(&jar).expect("MORU_MANGCHI can be read");
            let inside = String::from_utf8_lossy(&inside);
            for line in include_str!("../../crates/moru-core/src/mangchi/games.txt").lines() {
                let game = line.split(' ').next().unwrap_or(line);
                assert!(
                    inside.contains(&format!("gg/moru/mangchi/ui/game/{game}/")),
                    "{name} has nothing for Minecraft {game}"
                );
            }
            format!("Some(({name:?}, include_bytes!({jar:?})))")
        }
        None => "None".to_owned(),
    };
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("cargo names OUT_DIR"));
    fs::write(out.join("mangchi.rs"), code).expect("the file can be written");
}
