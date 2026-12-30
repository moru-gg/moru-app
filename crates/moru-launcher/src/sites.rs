//! Where everything comes from.

use serde::{Deserialize, Serialize};

/// Who has packs and mods.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Site {
    Modrinth,
    CurseForge,
    Ftb,
    /// A file, with no word about a site.
    File,
}

#[derive(Clone, Debug)]
pub(crate) struct Sites {
    /// Mojang's list of all versions.
    pub games: String,
    /// Mojang's list of its Java builds.
    pub java: String,
    /// Assets, by their hash.
    pub assets: String,
    /// Mojang's Maven repository: also where old lists mean that a library
    /// is when they do not say.
    pub libraries: String,
    /// Repositories that have most libraries as well. Every file is held
    /// against the checksum of its own list, whoever sends it.
    pub mirrors: Vec<String>,
    pub zulu: String,
    pub temurin: String,
    pub fabric: String,
    /// Fabric for what is older than 1.14.
    pub legacy_fabric: String,
    pub quilt: String,
    pub forge: String,
    pub forge_promotions: String,
    pub neoforge: String,
    /// What a pack's list of files may name: Modrinth's rule for its packs.
    pub pack_hosts: Vec<String>,
    pub modrinth: String,
    pub ftb: String,
    pub curseforge: String,
    /// CurseForge's files, by their numbers.
    pub curseforge_files: String,
    /// Translations, laid out for the mod that shows them.
    pub words: String,
    pub sign_in: SignInSites,
}

/// Whom somebody who signs in is asked by, one after the other.
#[derive(Clone, Debug)]
pub(crate) struct SignInSites {
    pub microsoft: String,
    pub xbox: String,
    pub xsts: String,
    pub minecraft: String,
}

impl Default for Sites {
    fn default() -> Self {
        let site = str::to_owned;
        Self {
            games: site("https://piston-meta.mojang.com/mc/game/version_manifest_v2.json"),
            java: site(
                "https://piston-meta.mojang.com/v1/products/java-runtime/2ec0cc96c44e5a76b9c8b7c39df7210883d12871/all.json",
            ),
            assets: site("https://resources.download.minecraft.net"),
            libraries: site("https://libraries.minecraft.net"),
            mirrors: vec![
                site("https://repo1.maven.org/maven2"),
                site("https://maven.minecraftforge.net"),
            ],
            zulu: site("https://api.azul.com/metadata/v1/zulu/packages"),
            temurin: site("https://api.adoptium.net/v3/assets/latest"),
            fabric: site("https://meta.fabricmc.net/v2/versions"),
            legacy_fabric: site("https://meta.legacyfabric.net/v2/versions"),
            quilt: site("https://meta.quiltmc.org/v3/versions"),
            forge: site("https://maven.minecraftforge.net"),
            forge_promotions: site(
                "https://files.minecraftforge.net/net/minecraftforge/forge/promotions_slim.json",
            ),
            neoforge: site("https://maven.neoforged.net"),
            pack_hosts: vec![
                site("https://cdn.modrinth.com/"),
                site("https://github.com/"),
                site("https://raw.githubusercontent.com/"),
                site("https://gitlab.com/"),
            ],
            modrinth: site("https://api.modrinth.com/v2"),
            ftb: site("https://api.feed-the-beast.com/v1/modpacks"),
            curseforge: site("https://api.curseforge.com/v1"),
            curseforge_files: site(crate::catalog::FILES),
            words: site("https://files.moru.gg/mod/1"),
            sign_in: SignInSites {
                microsoft: site("https://login.microsoftonline.com/consumers/oauth2/v2.0"),
                xbox: site("https://user.auth.xboxlive.com/user/authenticate"),
                xsts: site("https://xsts.auth.xboxlive.com/xsts/authorize"),
                minecraft: site("https://api.minecraftservices.com"),
            },
        }
    }
}

impl Sites {
    /// Everything at one address, each list and repository in a folder of its own.
    pub(crate) fn at(origin: &str) -> Self {
        let site = |path: &str| format!("{origin}/{path}");
        Self {
            games: site("games.json"),
            java: site("java.json"),
            assets: site("assets"),
            libraries: site("libraries"),
            mirrors: vec![site("mirror")],
            zulu: site("zulu"),
            temurin: site("temurin"),
            fabric: site("fabric"),
            legacy_fabric: site("legacy-fabric"),
            quilt: site("quilt"),
            forge: site("forge"),
            forge_promotions: site("promotions.json"),
            neoforge: site("neoforge"),
            pack_hosts: vec![format!("{origin}/")],
            modrinth: site("modrinth"),
            ftb: site("ftb"),
            curseforge: site("curseforge"),
            curseforge_files: site("forgecdn/files"),
            words: site("words"),
            sign_in: SignInSites {
                microsoft: site("microsoft"),
                xbox: site("xbox"),
                xsts: site("xsts"),
                minecraft: site("minecraft"),
            },
        }
    }
}
