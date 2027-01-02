//! How packs are started: what is usual, what a pack has of its own, and what goes for it in the end.

use std::{
    collections::{BTreeMap, HashMap},
    path::{Path, PathBuf},
    sync::Arc,
};

use gpui::{Context, SharedString};
use moru_frame::starting::{Frame, Rule, Variables};
use moru_launcher::{Computer, Defaults, Java, Unfit, Window};

use super::javas::called;
use crate::{Changed, Engine};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Memory {
    /// None as long as nobody has counted what its mods need.
    pub mb: Option<u32>,
    pub least_mb: Option<u32>,
    /// As much as its mods need, not as somebody said.
    pub is_auto: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct JavaShown {
    /// 「Eclipse Adoptium 21.0.4」, or 「Java 21」 for the one that goes with the game.
    pub name: SharedString,
    /// None for that one.
    pub program: Option<PathBuf>,
    pub trouble: Option<NoGood>,
}

/// Why a chosen Java doesn't start a pack.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoGood {
    /// It isn't there any more. Then it is the one that goes with the game.
    Gone,
    Unfit(Unfit),
}

/// Everything that goes for one pack.
#[derive(Clone, Debug, PartialEq)]
pub struct InForce {
    pub memory: Rule<Memory>,
    pub java: Rule<JavaShown>,
    pub java_args: Rule<Vec<String>>,
    pub window: Rule<Window>,
    pub before: Rule<String>,
    pub after: Rule<String>,
    pub variables: Rule<BTreeMap<String, String>>,
}

/// What has to be found out for all that.
#[derive(Default)]
pub(crate) struct Ways {
    computer: Option<Computer>,
    /// As much memory as its mods need, by the pack.
    enough: HashMap<String, u32>,
}

impl Engine {
    /// None as long as nobody has asked for it ([`Engine::look_into_ways`]).
    pub(crate) fn computer(&self) -> Option<Computer> {
        self.ways.computer
    }

    pub(crate) fn defaults(&self) -> Arc<Defaults> {
        self.launcher.defaults()
    }

    /// As much memory as the pack's mods need. None as long as nobody has counted them.
    pub(crate) fn enough_for(&self, id: &str) -> Option<u32> {
        self.ways.enough.get(id).copied()
    }

    /// What the packs here come to while nobody says how much memory they get: the least and the most of them.
    pub(crate) fn automatic_memory(&self) -> Option<(u32, u32)> {
        let all = || self.ways.enough.values().copied();
        Some((all().min()?, all().max()?))
    }

    /// Changes what all packs go by that have nothing of their own.
    pub(crate) fn change_defaults(
        &mut self,
        change: impl FnOnce(&mut Defaults),
        cx: &mut Context<Self>,
    ) {
        self.settings.change(|settings| change(&mut settings.packs));
        self.launcher.set_defaults(self.settings.now().packs);
        cx.emit(Changed::Settings);
    }

    /// Finds out what [`Engine::in_force`] has to know: the Javas here, and what these packs need.
    pub(crate) fn look_into_ways(&mut self, packs: Vec<String>, cx: &mut Context<Self>) {
        self.look_for_games(cx);
        self.look_for_javas(false, cx);
        self.look_into_memory(packs, cx);
    }

    /// How much memory these packs need, and how much there is.
    pub(crate) fn look_into_memory(&mut self, packs: Vec<String>, cx: &mut Context<Self>) {
        let records = packs.iter().filter_map(|id| self.pack(id));
        let records: Vec<_> = records.map(|pack| pack.record.clone()).collect();
        let launcher = self.launcher.clone();
        let look = async move || {
            let mut enough = Vec::with_capacity(records.len());
            for record in records {
                let memory = launcher.memory(&record).await;
                enough.push((record.id, memory.enough_mb));
            }
            (Computer::here().await, enough)
        };
        self.work(look, cx, |engine, (computer, enough), cx| {
            engine.ways.computer = Some(computer);
            engine.ways.enough.extend(enough);
            cx.emit(Changed::Settings);
        });
    }

    pub(crate) fn memory_in_force(&self, pack: &crate::Pack) -> Rule<Memory> {
        let (own, usual) = (&pack.record, self.defaults());
        let enough = self.enough_for(&own.id);
        Rule {
            usual: Memory {
                mb: usual.memory_mb.or(enough),
                least_mb: usual.least_memory_mb,
                is_auto: usual.memory_mb.is_none(),
            },
            own: match own.memory_mb {
                Some(mb) => Some(Memory {
                    mb: Some(mb),
                    least_mb: own.least_memory_mb,
                    is_auto: false,
                }),
                None => own.memory_by_mods.then_some(Memory {
                    mb: enough,
                    least_mb: None,
                    is_auto: true,
                }),
            },
        }
    }

    /// What goes for a pack, as its next start will have it.
    pub(crate) fn in_force(&self, pack: &crate::Pack) -> InForce {
        let (own, usual) = (&pack.record, self.defaults());
        InForce {
            memory: self.memory_in_force(pack),
            java: self.java_in_force(pack, &usual),
            java_args: Rule {
                usual: usual.java_args_for(own),
                own: own.own_java_args.clone(),
            },
            window: Rule {
                usual: usual.window,
                own: own.window,
            },
            before: Rule {
                usual: usual.before.clone(),
                own: own.before.clone(),
            },
            after: Rule {
                usual: usual.after.clone(),
                own: own.after.clone(),
            },
            variables: Rule {
                usual: usual.variables.clone(),
                own: own.variables.clone(),
            },
        }
    }

    fn java_in_force(&self, pack: &crate::Pack, usual: &Defaults) -> Rule<JavaShown> {
        let own = &pack.record;
        let game = self.games().and_then(|games| games.get(&own.game));
        let needs = game.map(moru_launcher::Game::java);
        let unfit = |java: &Java| java.unfit(needs?, &own.version());
        let goes_with_it = JavaShown {
            name: match needs {
                Some(needs) => format!("Java {needs}").into(),
                None => "Java".into(),
            },
            program: None,
            trouble: None,
        };
        // One that all packs use is none for those it doesn't fit.
        let for_all = needs.and_then(|needs| self.java_at(usual.javas.get(&needs)?));
        let for_all = for_all.filter(|java| unfit(java).is_none());
        Rule {
            usual: match for_all {
                Some(java) => shown(java, None),
                None => goes_with_it,
            },
            own: own
                .java
                .as_deref()
                .map(|program| match self.java_at(program) {
                    Some(java) => shown(java, unfit(java).map(NoGood::Unfit)),
                    None => JavaShown {
                        name: named(program),
                        program: Some(program.to_owned()),
                        // Before they have been looked for it only seems to be gone.
                        trouble: (self.knows_javas() && !self.is_unnamed_java(program))
                            .then_some(NoGood::Gone),
                    },
                }),
        }
    }
}

/// For the screens, here and below, and back.
pub(crate) fn frame_of(window: Window) -> Frame {
    match window {
        Window::Plain => Frame::Plain,
        Window::Size { width, height } => Frame::Size(width, height),
        Window::Full => Frame::Full,
    }
}

pub(crate) fn window_of(frame: Frame) -> Window {
    match frame {
        Frame::Plain => Window::Plain,
        Frame::Size(width, height) => Window::Size { width, height },
        Frame::Full => Window::Full,
    }
}

pub(crate) fn shown_variables(all: &BTreeMap<String, String>) -> Variables {
    all.iter()
        .map(|(name, value)| (name.clone().into(), value.clone().into()))
        .collect()
}

pub(crate) fn kept_variables(all: &Variables) -> BTreeMap<String, String> {
    all.iter()
        .map(|(name, value)| (name.to_string(), value.to_string()))
        .collect()
}

fn shown(java: &Java, trouble: Option<NoGood>) -> JavaShown {
    JavaShown {
        name: called(java),
        program: Some(java.program.clone()),
        trouble,
    }
}

/// 「jdk-21.0.4」 of `…/jdk-21.0.4/bin/java`: a Java that is gone, or that nobody knows more of.
pub(super) fn named(program: &Path) -> SharedString {
    let mut above = program.ancestors().skip(1);
    let home = above.find(|folder| !folder.ends_with("bin"));
    let name = home.and_then(Path::file_name).unwrap_or_default();
    name.to_string_lossy().into_owned().into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unknown_java_goes_by_its_folder() {
        let name = named(Path::new("/opt/jdk-21.0.4/bin/java"));
        assert_eq!(name, "jdk-21.0.4");
        assert_eq!(named(Path::new("java")), "");
    }
}
