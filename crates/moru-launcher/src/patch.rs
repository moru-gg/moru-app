//! Libraries that are swapped for others before anything is downloaded.
//!
//! - A font in a resource pack can run code through the FreeType of 1.20.5 to
//!   1.21.11 (Minecraft2Shell). Mojang fixed it for 26.x only; its fixed build
//!   works in the older ones as well.
//! - Until 1.18.2 nothing in the lists runs on Apple's own processors.

use std::sync::LazyLock;

use serde::Deserialize;

use crate::platform::Platform;
use crate::version::Library;

#[derive(Deserialize)]
struct Swap {
    os: Option<String>,
    arch: Option<String>,
    /// For versions with one of these. `*` at the end stands for anything.
    having: Vec<String>,
    /// What goes, where that is more than what it looks for.
    #[serde(default)]
    away: Vec<String>,
    by: Vec<Library>,
}

static SWAPS: LazyLock<Vec<Swap>> =
    LazyLock::new(|| serde_json::from_str(include_str!("patch.json")).expect("our own table"));

pub(crate) fn swap<'l>(mut libraries: Vec<&'l Library>, platform: &Platform) -> Vec<&'l Library> {
    let is_here = |swap: &&Swap| {
        swap.os.as_ref().is_none_or(|os| os == platform.os_name())
            && swap.arch.as_ref().is_none_or(|arch| platform.is_arch(arch))
    };
    for swap in SWAPS.iter().filter(is_here) {
        if !libraries
            .iter()
            .any(|library| is_one_of(&swap.having, &library.name))
        {
            continue;
        }
        let away = if swap.away.is_empty() {
            &swap.having
        } else {
            &swap.away
        };
        libraries.retain(|library| !is_one_of(away, &library.name));
        libraries.extend(&swap.by);
    }
    libraries
}

fn is_one_of(patterns: &[String], name: &str) -> bool {
    patterns
        .iter()
        .any(|pattern| match pattern.strip_suffix('*') {
            Some(start) => name.starts_with(start),
            None => name == pattern,
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::{Arch, Os};

    fn names(listed: &[&str], os: Os, arch: Arch) -> Vec<String> {
        let platform = Platform {
            os,
            arch,
            windows: None,
        };
        let listed: Vec<Library> = listed
            .iter()
            .map(|name| Library {
                name: (*name).to_owned(),
                ..Library::default()
            })
            .collect();
        let swapped = swap(listed.iter().collect(), &platform);
        swapped.iter().map(|library| library.name.clone()).collect()
    }

    #[test]
    fn the_open_font_library_is_swapped_and_its_java_side_stays() {
        let listed = [
            "org.lwjgl:lwjgl-freetype:3.3.3",
            "org.lwjgl:lwjgl-freetype:3.3.3:natives-windows",
            "org.lwjgl:lwjgl:3.3.3:natives-windows",
        ];
        assert_eq!(
            names(&listed, Os::Windows, Arch::X64),
            [
                "org.lwjgl:lwjgl-freetype:3.3.3",
                "org.lwjgl:lwjgl:3.3.3:natives-windows",
                "org.lwjgl:lwjgl-freetype:3.4.1-mojang-2.15.0.3:natives-windows",
            ]
        );
        let fixed = ["org.lwjgl:lwjgl-freetype:3.4.3-mojang-2.15.0:natives-windows"];
        assert_eq!(names(&fixed, Os::Windows, Arch::X64), fixed);
    }

    #[test]
    fn old_versions_get_natives_for_apples_processors() {
        let old = [
            "org.lwjgl.lwjgl:lwjgl:2.9.4-nightly-20150209",
            "com.google.guava:guava:21.0",
        ];
        assert_eq!(names(&old, Os::Mac, Arch::X64), old);
        let swapped = names(&old, Os::Mac, Arch::Arm64);
        assert_eq!(swapped[0], "com.google.guava:guava:21.0");
        assert!(swapped.iter().any(|name| name.ends_with("mmachina.2")));
        // 1.19 has its own.
        let new = [
            "org.lwjgl:lwjgl:3.3.1",
            "org.lwjgl:lwjgl:3.3.1:natives-macos-arm64",
        ];
        assert_eq!(names(&new, Os::Mac, Arch::Arm64), new);
    }
}
