//! The versions the design has drawn, and what its buttons do to them.

use std::path::Path;

use gpui::SharedString;
use moru_frame::{Far, NoCurseForge};
use serde::Deserialize;

use super::data::*;
use crate::data::{Act, Pack};

#[derive(Deserialize)]
struct Drawn {
    versions: Vec<Version>,
    up: Plan,
    minecraft: Plan,
    down: Plan,
    other: Other,
}

/// What stands for a pack whose versions change.
pub struct Sample {
    drawn: Drawn,
    pub state: State,
    pub unanswered: Option<NoCurseForge>,
    /// How far it is until somebody knows what a version would change.
    pub looking: Option<Far>,
    pub change: Change,
    pub way_back: Option<WayBack>,
    pub file: Option<Dropped>,
}

impl Default for Sample {
    fn default() -> Self {
        let drawn = include_str!("../../fixtures/versions.json");
        Self {
            drawn: serde_json::from_str(drawn).expect("the fixture is checked in"),
            state: State::default(),
            unanswered: None,
            looking: None,
            change: Change::default(),
            way_back: None,
            file: None,
        }
    }
}

impl Sample {
    /// Nobody says which versions there are.
    pub fn go_unanswered(&mut self, why: NoCurseForge) {
        (self.state, self.unanswered) = (State::Failed, Some(why));
    }

    /// What their makers write, and what is in them, is still on its way.
    pub fn go_unread(&mut self) {
        for version in &mut self.drawn.versions {
            version.notes.clear();
            (version.difference, version.size_mb) = (None, None);
            version.read = State::Looking;
        }
    }

    /// How much is translated after a change isn't counted yet, or can't be.
    pub fn go_uncounted(&mut self, state: State) {
        for plan in [&mut self.drawn.up, &mut self.drawn.down] {
            (plan.translated, plan.counted) = (None, state);
            (plan.new_lines, plan.my_lines, plan.estimate) = (0, 0, None);
        }
    }

    pub fn up(&self) -> Plan {
        self.drawn.up.clone()
    }

    pub fn other(&self) -> Other {
        self.drawn.other.clone()
    }

    pub fn running(&self) -> Change {
        let running = Running {
            step: Step::Fetch,
            done: 19,
            of: 29,
            file: "Prominent-GLOBAL-4.3.0.jar".into(),
            percent: 64,
            done_mb: 43.8,
            total_mb: 68.4,
            speed: Some(18.4),
            left: Some(2),
            reused: 605,
        };
        Change::Running(Box::new(self.up()), running)
    }

    pub fn done(&self) -> Change {
        Change::Done {
            plan: Box::new(self.up()),
            backup: Some("2026-12-26 06:30".into()),
            restored: false,
        }
    }

    /// The one the drawing asks about: the world played last was opened since.
    pub fn after_a_world(&self, pack: &Pack) -> WayBack {
        WayBack {
            to: "v4.2.0".into(),
            since: Some(Since {
                worlds: pack.worlds[..1].to_vec(),
                backup: Some("2026-12-26 16:30".into()),
                has_files: true,
            }),
        }
    }

    pub fn failed(&self) -> Change {
        Change::Failed {
            plan: Box::new(self.up()),
            why: Why::BadFile,
            kept: 18,
            details: "SHA-1 mismatch: effect-limiter-fabric-1.0.2-1.20.1.jar\n\
                      expected 8e4f91a2c3d7b901..., got 1a09bc44e210...\n\
                      pack root untouched (atomic swap skipped): Prominence II v4.2.0"
                .into(),
        }
    }

    fn is_drawn(&self, pack: &Pack) -> bool {
        let versions = &self.drawn.versions;
        versions.iter().any(|version| version.name == pack.version)
    }

    pub fn versions(&self, pack: &Pack) -> Versions {
        // Of the others the design only has the version they are at.
        let present = || Version {
            name: pack.version.clone(),
            minecraft: pack.minecraft.clone(),
            loader: format!("{} {}", pack.loader_name, pack.loader_version).into(),
            translated: pack.percent(),
            difference: None,
            ..self.drawn.versions[1].clone()
        };
        let next = &self.drawn.minecraft;
        let list = match (self.is_drawn(pack), self.state) {
            (_, State::Looking | State::Failed) => Vec::new(),
            (true, State::Here) => self.drawn.versions.clone(),
            (false, State::Here) if pack.version == next.from => {
                let newer = Version {
                    name: next.to.clone(),
                    date: "2026-12-19".into(),
                    minecraft: next.minecraft.1.clone(),
                    ..present()
                };
                vec![newer, present()]
            }
            (false, State::Here) => vec![present()],
        };
        Versions {
            list,
            state: self.state,
            unanswered: self.unanswered,
            from: "Modrinth".into(),
            change: self.change.clone(),
            way_back: self.way_back.clone(),
            beside: None,
            file: self.file.clone(),
        }
    }

    pub fn plan(&self, pack: &Pack, to: &str) -> Option<Plan> {
        if self.drawn.minecraft.to == to {
            return Some(self.drawn.minecraft.clone());
        }
        let place = |name: &str| {
            let mut versions = self.drawn.versions.iter();
            versions.position(|version| version.name == name)
        };
        let (from, wanted) = (place(&pack.version)?, place(to)?);
        let drawn = if wanted > from {
            &self.drawn.down
        } else {
            &self.drawn.up
        };
        Some(Plan {
            from: pack.version.clone(),
            to: self.drawn.versions[wanted].name.clone(),
            loader: self.drawn.versions[wanted].loader.clone(),
            ..drawn.clone()
        })
    }

    fn look_at(&mut self, file: &Path) {
        let name = file.file_name().unwrap_or_default().to_string_lossy();
        let holds_a_pack = file.extension().is_some_and(|ending| {
            ending.eq_ignore_ascii_case("mrpack") || ending.eq_ignore_ascii_case("zip")
        });
        let file = SharedString::from(name.to_string());
        self.file = Some(match (holds_a_pack, name.contains("Prominence")) {
            (false, _) => Dropped::Unknown { file },
            (true, true) => Dropped::Version {
                file,
                version: self.drawn.up.to.clone(),
            },
            (true, false) => Dropped::Other(Box::new(Other {
                file,
                ..self.other()
            })),
        });
    }

    pub fn act(&mut self, pack: &mut Pack, act: Act) -> Option<SharedString> {
        match act {
            Act::ChangeVersion { to, down, .. } => {
                let plan = Box::new(self.plan(pack, &to)?);
                pack.version = to;
                self.file = None;
                self.way_back = Some(WayBack {
                    to: plan.from.clone(),
                    since: None,
                });
                self.change = Change::Done {
                    plan,
                    backup: Some("2026-12-26 06:30".into()),
                    restored: down == Some(Down::Restore),
                };
                None
            }
            Act::RetryChange => {
                self.change = self.running();
                None
            }
            Act::TakeBackChange(_) => {
                self.change = Change::None;
                let before = self.way_back.as_ref()?.to.clone();
                let left = std::mem::replace(&mut pack.version, before.clone());
                self.way_back = Some(WayBack {
                    to: left,
                    since: None,
                });
                Some(format!("{before} 버전으로 되돌렸어요").into())
            }
            Act::StopPlanning => None,
            Act::CancelChange | Act::EndChange => {
                self.change = Change::None;
                None
            }
            Act::LookAtFile(file) => {
                self.look_at(&file);
                None
            }
            Act::ForgetFile => {
                self.file = None;
                None
            }
            Act::InstallFile => {
                let file = self.file.take();
                let Some(Dropped::Other(other)) = file else {
                    return None;
                };
                Some(format!("{} 새 팩으로 만들어요", other.name).into())
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        data::{Planned, Source},
        sample::{PROMINENCE, Sample as Packs},
    };

    #[test]
    fn a_change_can_be_taken_back() {
        let mut packs = Packs::default();
        let version = |packs: &Packs| packs.pack(PROMINENCE).version.clone();
        assert_eq!(version(&packs), "v4.2.0");
        packs.act(
            PROMINENCE,
            Act::ChangeVersion {
                to: "v4.3.0".into(),
                down: None,
                translate: false,
            },
        );
        assert_eq!(version(&packs), "v4.3.0");
        let Planned::Here(plan) = packs.plan(PROMINENCE, "v4.2.0") else {
            panic!("the way back is in the fixture");
        };
        assert!(plan.down && plan.played.is_some());
        packs.act(PROMINENCE, Act::TakeBackChange(Back::Pack));
        assert_eq!(version(&packs), "v4.2.0");
    }

    #[test]
    fn a_dropped_file_is_this_pack_or_another() {
        let mut packs = Packs::default();
        let mut look = |file: &str| {
            packs.act(PROMINENCE, Act::LookAtFile(file.into()));
            packs.versions(PROMINENCE).file.clone().unwrap()
        };
        let version = look("/tmp/Prominence™ II Hasturian Era v4.3.0.mrpack");
        assert!(matches!(version, Dropped::Version { version, .. } if version == "v4.3.0"));
        assert!(matches!(
            look("/tmp/All the Mods 10 - 2.41.mrpack"),
            Dropped::Other(_)
        ));
        assert!(matches!(look("/tmp/notes.txt"), Dropped::Unknown { .. }));
    }
}
