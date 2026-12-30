//! The design's own data, and what its buttons do to it.

use std::sync::Arc;

use gpui::SharedString;
use moru_frame::{
    Answer, Far, Now,
    stage::{Art, Mark},
};

use crate::data::{
    Act, App, File, Found, Inside, Mangchi, Nowhere, Opened, Put, Source, State, Translation,
};

pub struct Sample {
    opened: Arc<Opened>,
}

impl Default for Sample {
    fn default() -> Self {
        Self::found(prominence())
    }
}

fn far(percent: u8) -> Far {
    Far {
        percent,
        megabytes: Some((1300, 2007)),
        ..Far::default()
    }
}

fn picture(name: &str, focus: (f32, f32)) -> Option<Art> {
    let path = format!("art/{name}").into();
    Some(Art { path, focus })
}

fn icon(name: &str) -> Option<Mark> {
    let path = format!("art/{name}").into();
    Some(Mark { path, clear: false })
}

fn prominence() -> Found {
    Found {
        name: "Prominence II: Hasturian Era".into(),
        author: "ElocinDev".into(),
        site: "Modrinth".into(),
        version: "v4.3.0".into(),
        icon: icon("prominence-2-fabric-icon.webp"),
        cover: picture("prominence-2-moru-hero.webp", (58., 34.)),
        pack: None,
        inside: Inside {
            mods: Some(458),
            pack_mb: Some(1720),
            runs_on: "Minecraft 1.20.1 · Fabric 0.19.5".into(),
            game_mb: Some(215),
            java: Some(17),
            java_mb: Some(72),
            whole_mb: Some(2007),
        },
        versions: None,
        translation: Some(Translation {
            by: Some("dalbit_kr".into()),
            is_by_hand: true,
            made_for: None,
            works: Some((100, 3)),
            files: Vec::new(),
            put: Put::NotYet,
        }),
        mangchi: Some(Mangchi {
            answer: Answer::default(),
            asks: true,
        }),
        plays: true,
        state: State::Before,
        closing: None,
    }
}

fn cobbleverse() -> Found {
    let prominence = prominence();
    Found {
        name: "COBBLEVERSE".into(),
        author: "LUMYVERSE".into(),
        version: "1.8.1".into(),
        icon: icon("cobbleverse-icon.png"),
        cover: picture("cobbleverse-moru-hero.webp", (56., 42.)),
        inside: Inside {
            mods: Some(137),
            pack_mb: Some(962),
            runs_on: "Minecraft 1.21.1 · Fabric 0.19.5".into(),
            game_mb: Some(230),
            java: Some(21),
            java_mb: Some(77),
            whole_mb: Some(1269),
        },
        translation: prominence
            .translation
            .clone()
            .map(|translation| Translation {
                works: Some((100, 4)),
                files: vec![File::ResourcePack, File::Overrides],
                ..translation
            }),
        mangchi: None,
        ..prominence
    }
}

fn deceased(app: App) -> Found {
    let prominence = prominence();
    Found {
        name: "DeceasedCraft - Urban Zombie Apocalypse".into(),
        author: "TqLxQuanZ".into(),
        site: "CurseForge".into(),
        version: "v5.11.23".into(),
        icon: icon("deceasedcraft-icon.png"),
        cover: picture("deceasedcraft-hero.webp", (50., 40.)),
        inside: Inside {
            mods: None,
            pack_mb: None,
            runs_on: "Minecraft 1.20.1 · Forge".into(),
            game_mb: Some(215),
            java: Some(17),
            java_mb: Some(72),
            whole_mb: Some(287),
        },
        translation: prominence
            .translation
            .clone()
            .map(|translation| Translation {
                by: Some("maru_tr".into()),
                works: None,
                ..translation
            }),
        state: State::App(app),
        ..prominence
    }
}

impl Sample {
    fn found(found: Found) -> Self {
        let opened = Arc::new(Opened::Found(Box::new(found)));
        Self { opened }
    }

    pub fn become_opened(&mut self, opened: Opened) {
        self.opened = Arc::new(opened);
    }

    pub fn become_nowhere(&mut self, why: Nowhere) {
        self.become_opened(Opened::Nowhere(why));
    }

    pub fn become_files(&mut self) {
        *self = Self::found(cobbleverse());
    }

    pub fn become_theirs(&mut self, app: App) {
        *self = Self::found(deceased(app));
    }

    /// Changes the pack that was found.
    pub fn change(&mut self, change: impl FnOnce(&mut Found)) {
        if let Opened::Found(found) = Arc::make_mut(&mut self.opened) {
            change(found);
        }
    }

    pub fn become_state(&mut self, state: State) {
        self.change(|found| {
            let is_here = matches!(
                state,
                State::Here | State::Starting { .. } | State::Running(_)
            );
            if is_here {
                found.pack = Some("prominence-2".into());
                if let Some(translation) = &mut found.translation {
                    translation.put = Put::Done;
                }
            }
            found.state = state;
        });
    }

    /// Its translation is for the version before the newest.
    pub fn grow_old(&mut self) {
        self.change(|found| {
            found.versions = Some(["v4.2.0".into(), "v4.3.0".into()]);
            found.version = "v4.2.0".into();
            if let Some(translation) = &mut found.translation {
                translation.works = Some((100, 9));
            }
        });
    }

    pub fn choose(&mut self, version: SharedString) {
        self.change(|found| {
            let own = found.versions.as_ref().map(|[own, _]| own.clone());
            found.version = version;
            if let Some(translation) = &mut found.translation {
                translation.made_for = own.filter(|own| *own != found.version);
            }
        });
    }

    pub fn getting(&mut self) {
        self.become_state(State::Getting(Far {
            speed: Some(102.),
            left: Some(7),
            now: Some(Now::Mods(312, 458)),
            ..far(64)
        }));
    }

    pub fn paused(&mut self) {
        self.become_state(State::Paused(far(64)));
    }

    pub fn without_network(&mut self) {
        self.become_state(State::NoNetwork(far(64)));
    }

    pub fn broken(&mut self) {
        self.become_state(State::BadFile {
            file: "c2me-fabric-0.2.0.jar".into(),
            far: far(71),
        });
    }

    pub fn failed(&mut self) {
        self.become_state(State::Failed {
            why: "Modrinth가 답하지 않아요".into(),
            far: far(12),
        });
    }

    pub fn without_room(&mut self) {
        self.become_state(State::NoRoom {
            needed_mb: 2007,
            free_mb: 1229,
            cache_mb: Some(340),
        });
    }

    pub fn starting(&mut self) {
        self.become_state(State::Starting(Some(Far {
            percent: 11,
            now: Some(Now::Loading(None, 458)),
            since: Some((8, Some(72))),
            ..Far::default()
        })));
    }

    /// The pack is here, and its translation isn't in it.
    pub fn without_translation(&mut self) {
        self.become_files();
        self.become_state(State::Here);
        self.change(|found| {
            if let Some(translation) = &mut found.translation {
                translation.put = Put::Failed;
            }
        });
    }
}

impl Source for Sample {
    fn opened(&self, _: &str) -> Arc<Opened> {
        self.opened.clone()
    }

    fn act(&mut self, _: &str, act: Act) -> Option<SharedString> {
        match act {
            Act::Choose(version) => self.choose(version),
            Act::PlayAfter(plays) => self.change(|found| found.plays = plays),
            Act::Mangchi(answer) => self.change(|found| {
                if let Some(mangchi) = &mut found.mangchi {
                    mangchi.answer = answer;
                }
            }),
            Act::Install | Act::Resume | Act::Link => self.getting(),
            Act::Pause => self.paused(),
            Act::Cancel | Act::FreeUp => match &*self.opened {
                Opened::Found(found) if matches!(found.state, State::App(_)) => {
                    self.become_theirs(App::Ready);
                }
                _ => self.become_state(State::Before),
            },
            Act::PutTranslation => self.change(|found| {
                if let Some(translation) = &mut found.translation {
                    translation.put = Put::Done;
                }
            }),
            Act::GetApp => self.become_theirs(App::Ready),
            Act::OpenApp => self.become_theirs(App::Getting { done: 124, of: 312 }),
            Act::Play => self.starting(),
            Act::Stop | Act::ForceStop => {
                self.become_state(State::Here);
                self.change(|found| found.closing = None);
            }
            Act::Look | Act::GetMoru | Act::OpenLog => {}
        }
        None
    }
}
