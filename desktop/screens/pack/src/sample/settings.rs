//! The settings of the drawing.

use gpui::SharedString;
use moru_frame::{
    Wanted,
    starting::{Rule, Ways},
    words::toward,
};
use serde::Deserialize;

use crate::data::{Act, Computer, Java, Memory, Pack, Settings};

const GB: u32 = 1024;

/// The settings as the design has written them down.
#[derive(Deserialize)]
pub(super) struct Written {
    memory: u32,
    memory_is_auto: bool,
    java: SharedString,
    group: Option<SharedString>,
}

impl From<Written> for Settings {
    fn from(written: Written) -> Self {
        let memory = written.memory * GB;
        let is_own = !written.memory_is_auto;
        Self {
            memory: Memory {
                set: is_own.then_some(memory),
                is_own,
                needs: Some(if is_own { 8 * GB } else { memory }),
                computer: Some(Computer {
                    has_mb: 32 * GB,
                    spare_mb: 12 * GB,
                }),
            },
            java: Rule::of_all(Java {
                name: written.java,
                ..Java::default()
            }),
            ways: Ways {
                is_of_pack: true,
                is_official: true,
                ..Ways::default()
            },
            group: written.group,
            account: None,
        }
    }
}

pub(super) fn change_settings(pack: &mut Pack, act: Act) -> Option<SharedString> {
    let said = |words: &'static str| Some(SharedString::new_static(words));
    let settings = &mut pack.settings;
    match act {
        Act::Show(what) => {
            for backdrop in &mut pack.backdrops {
                backdrop.is_on = backdrop.what == what;
            }
            None
        }
        Act::SetMemory(wanted) => {
            settings.memory.is_own = wanted != Wanted::Usual;
            settings.memory.set = match wanted {
                Wanted::Gigabytes(gigabytes) => Some(gigabytes * GB),
                Wanted::ByMods | Wanted::Usual => None,
            };
            None
        }
        Act::SetJava(java) => {
            settings.java.own = java.map(|java| Java {
                name: java.to_string_lossy().into_owned().into(),
                program: Some(java),
                trouble: None,
            });
            None
        }
        Act::SetAccount(account) => {
            settings.account = account;
            None
        }
        Act::Start(way) => {
            settings.ways.change(way);
            None
        }
        Act::ChangeLoader(name, version) => {
            let is_other = name != pack.loader_name;
            (pack.loader_name, pack.loader_version) = (name.clone(), version);
            is_other.then(|| format!("모드 로더를 {name}{} 바꿨어요", toward(&name)).into())
        }
        Act::SetGroup(group) => {
            settings.group = Some(group).filter(|group| !group.is_empty());
            None
        }
        Act::ShowInGame(on) => {
            if let Some(mangchi) = &mut pack.mangchi {
                mangchi.is_on = Some(on);
            }
            None
        }
        Act::PutAside => {
            pack.without_mangchi = None;
            None
        }
        Act::MakeShortcut => said("바탕화면 바로가기를 만들었어요"),
        Act::RemovePack => Some(format!("{}을(를) 휴지통으로 옮겼어요", pack.name).into()),
        _ => None,
    }
}
