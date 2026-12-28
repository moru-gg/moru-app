//! How far a game is with loading, out of what it says. A loader with a debug
//! log says there of each mod when it is made ready; the others only say when
//! they begin with them.

use std::collections::HashSet;

use super::log::Line;

/// Where a loader writes what it does not tell everybody.
pub(super) const DEBUG_LOG: &str = "logs/debug.log";

/// What a game does before it can be played.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Loading {
    pub phase: Phase,
    /// How many mods there are. A loader that counts them itself counts those
    /// that some of them bring along too.
    pub mods: u32,
    /// How many of them are ready, where the loader says so.
    pub ready: Option<u32>,
}

/// In the order it comes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Phase {
    /// Java and the loader begin.
    #[default]
    Start,
    /// Every mod gets ready.
    Mods,
    /// Pictures, sounds and words are read.
    Resources,
    /// The pictures are put together, which comes last.
    Pictures,
}

/// Finds it out line by line.
#[derive(Debug, Default)]
pub(super) struct Listener {
    now: Loading,
    /// What a loader with a debug log has made, and what is ready of that.
    made: u32,
    ready: HashSet<String>,
}

impl Listener {
    /// For a game with so many mods in its folder.
    pub(super) fn new(mods: u32) -> Self {
        Self {
            now: Loading {
                mods,
                ..Loading::default()
            },
            ..Self::default()
        }
    }

    /// What it is at now, if this line has changed that.
    pub(super) fn hear(&mut self, line: &Line) -> Option<Loading> {
        let before = self.now;
        let text = line.text.as_str();
        let first = text.lines().next().unwrap_or_default();
        if first.starts_with("Loading ") && first.ends_with(" mods:") {
            self.is_at(Phase::Mods);
        } else if text.starts_with("Reloading ResourceManager") {
            self.is_at(Phase::Resources);
        } else if text.starts_with("Created: ") && text.contains("atlas") {
            self.is_at(Phase::Pictures);
        }
        (self.now != before).then_some(self.now)
    }

    /// The same for a line of the debug log.
    pub(super) fn hear_debug(&mut self, line: &Line) -> Option<Loading> {
        let before = self.now;
        // They are all made before the first of them gets ready.
        if line.text.starts_with("Creating FMLModContainer instance") {
            self.made += 1;
            (self.now.mods, self.now.ready) = (self.made, Some(0));
            self.is_at(Phase::Mods);
        }
        let ready = "Attempting to inject @EventBusSubscriber classes into the eventbus for ";
        if let Some(name) = line.text.strip_prefix(ready)
            && self.ready.insert(name.trim().to_owned())
        {
            let ready = self.ready.len() as u32;
            self.now.ready = Some(ready);
            self.now.mods = self.now.mods.max(ready);
        }
        (self.now != before).then_some(self.now)
    }

    fn is_at(&mut self, phase: Phase) {
        self.now.phase = self.now.phase.max(phase);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::log::Reader;

    fn lines(text: &str) -> Vec<Line> {
        let mut lines = Vec::new();
        let mut reader = Reader::default();
        reader.read(text.as_bytes(), &mut |line| lines.push(line));
        reader.finish(&mut |line| lines.push(line));
        lines
    }

    #[test]
    fn fabric_says_what_it_is_at() {
        let said = "[06:31:07] [main/INFO]: Loading Minecraft 1.20.1 with Fabric Loader 0.19.5\n\
                    [06:31:08] [main/INFO]: Loading 692 mods:\n\
                    \t- aaa_particles 2.3.4\n\
                    \t- accessories 1.0.0-beta.49+1.20.1\n\
                    [06:32:11] [Render thread/INFO]: Backend library: LWJGL version 3.3.1 SNAPSHOT\n\
                    [06:32:16] [Render thread/INFO]: Reloading ResourceManager: vanilla, fabric\n\
                    [06:32:24] [Render thread/INFO]: Created: 8192x4096x0 minecraft:textures/atlas/blocks.png-atlas\n\
                    [06:32:25] [Render thread/INFO]: Reloading ResourceManager: vanilla\n";
        let mut listener = Listener::new(458);
        let heard: Vec<_> = lines(said)
            .iter()
            .filter_map(|line| listener.hear(line))
            .collect();
        let at = |phase| Loading {
            phase,
            mods: 458,
            ready: None,
        };
        let phases = [Phase::Mods, Phase::Resources, Phase::Pictures];
        assert_eq!(heard, phases.map(at));
    }

    #[test]
    fn forge_says_of_each_mod_when_it_is_ready() {
        let made = |name: &str| {
            format!(
                "[26Dec2026 19:39:06.095] [Render thread/DEBUG] [net.minecraftforge.fml.javafmlmod.FMLModContainer/LOADING]: \
                 Creating FMLModContainer instance for {name}\n"
            )
        };
        let ready = |name: &str| {
            format!(
                "[26Dec2026 19:39:06.130] [modloading-worker-0/DEBUG] \
                 [net.minecraftforge.fml.javafmlmod.AutomaticEventSubscriber/LOADING]: Attempting to inject \
                 @EventBusSubscriber classes into the eventbus for {name}\n"
            )
        };
        let said = [
            made("com.simibubi.create.Create"),
            made("mezz.jei.forge.JustEnoughItems"),
            made("mekanism.common.Mekanism"),
            ready("create"),
            ready("create"),
            ready("jei"),
        ];
        let mut listener = Listener::new(2);
        let heard: Vec<_> = lines(&said.concat())
            .iter()
            .filter_map(|line| listener.hear_debug(line))
            .collect();
        let at = |(mods, ready)| Loading {
            phase: Phase::Mods,
            mods,
            ready: Some(ready),
        };
        assert_eq!(heard, [(1, 0), (2, 0), (3, 0), (3, 1), (3, 2)].map(at));
    }
}
