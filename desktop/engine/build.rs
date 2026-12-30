//! Puts Mangchi, the mod that shows the translations, into the program when `MORU_MANGCHI` names its jar, and the key for
//! CurseForge when `MORU_CURSEFORGE_KEY_FILE` names a file with it. A program made without them starts games without
//! Mangchi, and doesn't open CurseForge.

use std::{env, fs, path::PathBuf};

#[path = "src/curseforge_key/mask.rs"]
mod mask;

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-changed=src/curseforge_key/mask.rs");
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("cargo names OUT_DIR"));
    let written = fs::write(out.join("mangchi.rs"), mangchi())
        .and_then(|()| fs::write(out.join("curseforge_key.rs"), curseforge_key()));
    written.expect("the files can be written");
}

/// The file that the variable `name` names.
fn named(name: &str) -> Option<PathBuf> {
    println!("cargo::rerun-if-env-changed={name}");
    let file = env::var_os(name).filter(|file| !file.is_empty())?;
    let file = PathBuf::from(file);
    println!("cargo::rerun-if-changed={}", file.display());
    Some(file)
}

/// It comes in a file because cargo writes down what is in a variable.
fn curseforge_key() -> String {
    let Some(file) = named("MORU_CURSEFORGE_KEY_FILE") else {
        return "None".to_owned();
    };
    let key = fs::read_to_string(file).expect("MORU_CURSEFORGE_KEY_FILE can be read");
    match key.trim() {
        "" => "None".to_owned(),
        key => format!("Some(&{:?})", mask::masked(key.as_bytes())),
    }
}

fn mangchi() -> String {
    match named("MORU_MANGCHI") {
        Some(jar) => {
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
    }
}
