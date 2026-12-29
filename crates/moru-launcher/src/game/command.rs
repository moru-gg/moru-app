//! The command that starts a version, out of what its files say.

use std::path::Path;

use crate::account::Player;
use crate::defaults::Window;
use crate::platform::{Os, Platform};
use crate::setup::{Setup, log4j};
use crate::version::{VersionFile, compare, words};

/// As Mojang's launcher sets Java up for all versions until 26.1, which
/// bring their own.
const COLLECTOR: [&str; 6] = [
    "-XX:+UnlockExperimentalVMOptions",
    "-XX:+UseG1GC",
    "-XX:G1NewSizePercent=20",
    "-XX:G1ReservePercent=20",
    "-XX:MaxGCPauseMillis=50",
    "-XX:G1HeapRegionSize=32M",
];

/// Where the game opens.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Door {
    #[default]
    Title,
    /// By the name of its folder. Since 1.20.
    World(String),
    /// `play.example.net`, with a port or without.
    Server(String),
}

/// What a start is made of, beside the version itself.
pub(crate) struct Start<'s> {
    pub setup: &'s Setup,
    pub player: &'s Player,
    pub door: &'s Door,
    pub window: Window,
    pub game: &'s Path,
    pub store: &'s Path,
    pub assets: &'s Path,
    pub libraries: &'s Path,
    /// None lets the version have its way.
    pub memory_mb: Option<u32>,
    /// What Java takes right away. None leaves it to Java.
    pub least_mb: Option<u32>,
    pub java_args: &'s [String],
    pub platform: &'s Platform,
}

impl Start<'_> {
    pub(crate) fn arguments(&self) -> Vec<String> {
        let setup = self.setup;
        let files: Vec<&VersionFile> = std::iter::once(&setup.game).chain(&setup.loader).collect();
        let class_path = self.class_path();
        let fill = |text: &str| fill(text, |name| self.value(name, &class_path));

        let mut all = self.memory();
        // Until 2.15 a line of chat could run code. What Mojang gives old
        // versions against it is a file for their logging, and the loaders
        // that have their own only listen to this.
        if log4j(&setup.class_path).is_some_and(|version| {
            compare(version, "2.10").is_ge() && compare(version, "2.15").is_lt()
        }) {
            all.push("-Dlog4j2.formatMsgNoLookups=true".to_owned());
        }
        let jvm: Vec<String> = files
            .iter()
            .filter_map(|file| file.arguments.as_ref())
            .flat_map(|arguments| words(&arguments.jvm, self.platform, &[]))
            .map(fill)
            .collect();
        if jvm.iter().any(|arg| arg == "-cp") {
            all.extend(jvm);
        } else {
            if self.platform.os == Os::Windows {
                // Intel's driver looks for this name and works faster then.
                all.push("-XX:HeapDumpPath=MojangTricksIntelDriversForPerformance_javaw.exe_minecraft.exe.heapdump".to_owned());
            }
            all.push(fill("-Djava.library.path=${natives_directory}"));
            all.push(fill("-Dminecraft.launcher.brand=${launcher_name}"));
            all.push(fill("-Dminecraft.launcher.version=${launcher_version}"));
            all.extend(jvm);
            all.extend(["-cp".to_owned(), class_path.clone()]);
        }
        // The loader would open a window with what is wrong and wait. We read
        // it in the log and say it ourselves.
        all.extend(["-Dfabric.noGui=true", "-Dloader.noGui=true"].map(str::to_owned));
        all.extend(setup.logging.clone());
        // These words stand in a file as long as Java runs, and stay there when
        // it is ended by force.
        all.push("-XX:-UsePerfData".to_owned());
        all.extend(self.java_args.iter().cloned());
        let main = files.iter().rev().find_map(|file| file.main_class.clone());
        all.push(main.unwrap_or_default());

        let mut features = Vec::new();
        if matches!(self.window, Window::Size { .. }) {
            features.push("has_custom_resolution");
        }
        match self.door {
            Door::Title => {}
            Door::World(_) => features.push("is_quick_play_singleplayer"),
            Door::Server(_) => features.push("is_quick_play_multiplayer"),
        }
        let old = files
            .iter()
            .rev()
            .find_map(|file| file.minecraft_arguments.as_ref());
        if let Some(old) = old {
            all.extend(old.split(' ').filter(|word| !word.is_empty()).map(fill));
            if let Window::Size { width, height } = self.window {
                let size = ["--width".to_owned(), width.to_string()];
                all.extend(size);
                all.extend(["--height".to_owned(), height.to_string()]);
            }
        }
        all.extend(
            files
                .iter()
                .filter_map(|file| file.arguments.as_ref())
                .flat_map(|arguments| words(&arguments.game, self.platform, &features))
                .map(fill),
        );
        // No list of Mojang's has it, but the game does, since 1.6.
        if self.window == Window::Full && old.is_none_or(|old| old.contains("--username")) {
            all.push("--fullscreen".to_owned());
        }
        if let Door::Server(address) = self.door
            && !setup.game.knows("is_quick_play_multiplayer")
        {
            let (host, port) = address.rsplit_once(':').unwrap_or((address, "25565"));
            all.extend(["--server", host, "--port", port].map(str::to_owned));
        }
        all
    }

    /// How much memory Java takes, and how it cleans up in it.
    fn memory(&self) -> Vec<String> {
        let arguments = self.setup.game.arguments.iter();
        let own: Vec<&str> = arguments
            .flat_map(|arguments| words(&arguments.default_user_jvm, self.platform, &[]))
            .collect();
        let has_own_collector = self
            .java_args
            .iter()
            .any(|arg| arg.starts_with("-XX:+Use") && arg.ends_with("GC"));
        let is_wanted = |word: &&str| !(has_own_collector && word.ends_with("GC"));
        match self.memory_mb {
            None if !own.is_empty() => own
                .into_iter()
                .filter(is_wanted)
                .map(str::to_owned)
                .collect(),
            None => vec!["-Xmx2048M".to_owned()],
            Some(mb) => {
                let limits = ["-Xmx", "-Xms", "-XX:ErgoHeapSizeLimit", "-XX:MaxRAM"];
                let is_limit = |word: &str| limits.iter().any(|limit| word.starts_with(limit));
                let cleaning: Vec<&str> = if !own.is_empty() {
                    own.into_iter().filter(|word| !is_limit(word)).collect()
                } else if has_own_collector {
                    Vec::new()
                } else {
                    COLLECTOR.to_vec()
                };
                let cleaning = cleaning.into_iter().filter(is_wanted).map(str::to_owned);
                let least = self.least_mb.map(|least| least.min(mb));
                std::iter::once(format!("-Xmx{mb}M"))
                    .chain(least.map(|least| format!("-Xms{least}M")))
                    .chain(cleaning)
                    .collect()
            }
        }
    }

    fn class_path(&self) -> String {
        let mut all = String::new();
        for path in &self.setup.class_path {
            if !all.is_empty() {
                all.push_str(self.separator());
            }
            all.push_str(&path.to_string_lossy());
        }
        all
    }

    fn separator(&self) -> &'static str {
        if self.platform.os == Os::Windows {
            ";"
        } else {
            ":"
        }
    }

    fn value(&self, name: &str, class_path: &str) -> Option<String> {
        let shown = |path: &Path| path.to_string_lossy().into_owned();
        Some(match name {
            "natives_directory" => shown(&self.setup.natives),
            "launcher_name" => "moru".to_owned(),
            "launcher_version" => env!("CARGO_PKG_VERSION").to_owned(),
            "classpath" => class_path.to_owned(),
            "classpath_separator" => self.separator().to_owned(),
            "library_directory" => shown(self.libraries),
            "version_name" => self.setup.id.clone(),
            "version_type" => self.setup.game.kind.clone().unwrap_or_default(),
            "game_directory" => shown(self.game),
            "assets_root" => shown(&self.store.join("assets")),
            "game_assets" => shown(self.assets),
            "assets_index_name" => self
                .setup
                .assets
                .as_ref()
                .map(|(id, _)| id.clone())
                .unwrap_or_default(),
            "auth_player_name" => self.player.name.clone(),
            "auth_uuid" => self.player.uuid.clone(),
            "auth_access_token" => self.player.token.clone(),
            "auth_session" => format!("token:{}:{}", self.player.token, self.player.uuid),
            "auth_xuid" => self.player.xuid.clone(),
            "clientid" => self.player.client_id.clone(),
            "user_type" => "msa".to_owned(),
            "user_properties" | "profile_properties" => "{}".to_owned(),
            "resolution_width" => match self.window {
                Window::Size { width, .. } => width.to_string(),
                _ => return None,
            },
            "resolution_height" => match self.window {
                Window::Size { height, .. } => height.to_string(),
                _ => return None,
            },
            "quickPlaySingleplayer" => match self.door {
                Door::World(folder) => folder.clone(),
                _ => return None,
            },
            "quickPlayMultiplayer" => match self.door {
                Door::Server(address) => address.clone(),
                _ => return None,
            },
            _ => return None,
        })
    }
}

/// Puts values in the place of `${name}`. What nobody knows stays.
fn fill(text: &str, value: impl Fn(&str) -> Option<String>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((before, after)) = rest.split_once("${") {
        out.push_str(before);
        let Some((name, after)) = after.split_once('}') else {
            out.push_str("${");
            rest = after;
            break;
        };
        match value(name) {
            Some(value) => out.push_str(&value),
            None => {
                out.push_str("${");
                out.push_str(name);
                out.push('}');
            }
        }
        rest = after;
    }
    out.push_str(rest);
    out
}
