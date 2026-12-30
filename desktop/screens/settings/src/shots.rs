//! The states of this screen.

use gpui::{AnyView, App, AppContext as _, WeakEntity, Window};
use moru_frame::{
    Desk, Place, Section, Shell, Side,
    shots::{Shot, shot},
    starting::{Frame, Line},
};

use crate::{
    Settings,
    data::{Act, Files, Game, Java, Settings as Known, Source as _, Trash},
    sample::Sample,
};

pub fn open(
    sample: Sample,
    place: &Place,
    shell: WeakEntity<Shell>,
    window: &mut Window,
    cx: &mut App,
) -> AnyView {
    let section = match place {
        Place::Settings(section) => *section,
        _ => Section::default(),
    };
    let desk = cx.new(|_| Desk::new(Box::new(sample) as _));
    cx.new(|cx| Settings::new(desk, shell, section, window, cx))
        .into()
}

fn state(name: &'static str, section: Section) -> Shot<Sample> {
    shot(name, Place::Settings(section)).side(Side::Translate)
}

fn changed(
    name: &'static str,
    section: Section,
    change: impl Fn(&mut Known) + 'static,
) -> Shot<Sample> {
    state(name, section).data(move |sample| sample.change(&change))
}

fn translating(
    name: &'static str,
    change: impl Fn(&mut crate::data::Translating) + 'static,
) -> Shot<Sample> {
    changed(name, Section::Translating, move |settings| {
        change(settings.translating.as_mut().expect("the sample has it"))
    })
}

/// To the end of the part that is open.
fn down(screen: &mut Settings, _: &mut Window, cx: &mut gpui::Context<Settings>) {
    let most = screen.scroll.max_offset();
    screen.scroll.set_offset(gpui::point(gpui::px(0.), -most.y));
    cx.notify();
}

pub fn all() -> Vec<Shot<Sample>> {
    use Section::{Files as InFiles, Game as InGame, Java as InJava, Program, Translating};
    vec![
        state("settings", InGame),
        state("settings-end", InGame).then(down),
        changed("settings-by-hand", InGame, |settings| {
            settings.game.memory = Some(8 * 1024)
        }),
        changed("settings-too-much", InGame, |settings| {
            settings.game.memory = Some(24 * 1024)
        }),
        changed("settings-sized", InGame, |settings| {
            settings.game.ways.window.usual = Frame::Size(1600, 900)
        }),
        changed("settings-full", InGame, |settings| {
            settings.game.ways.window.usual = Frame::Full
        }),
        changed("settings-unknown", InGame, |settings| {
            settings.game = Game::default();
        }),
        changed("settings-mangchi-unasked", InGame, |settings| {
            settings.game.puts_mangchi = Some(true);
        }),
        state("settings-expert", InGame).data(Sample::unfold),
        state("settings-expert-end", InGame)
            .data(Sample::unfold)
            .then(down),
        state("settings-expert-set", InGame)
            .data(Sample::set_all)
            .then(down),
        state("settings-refused", InGame)
            .data(|sample| {
                sample.unfold();
                sample.change(|settings| {
                    let ways = &mut settings.game.ways;
                    ways.java_args.usual = "-XX:+UseZGCC -XX:+ZGenerational".into();
                    ways.args_trouble = Some("Unrecognized VM option 'UseZGCC'".into());
                });
            })
            .then(down),
        // Where a game that didn't start with these leads.
        state("settings-mend", Section::Mend(Line::JavaArgs)),
        state("settings-java", InJava),
        changed("settings-java-looking", InJava, |settings| {
            settings.java = Java {
                is_looking: true,
                ..settings.java.clone()
            }
        }),
        state("settings-java-tried", InJava).data(|sample| {
            sample.try_two();
            sample.act(Act::GetJava(25));
        }),
        state("settings-files", InFiles),
        // The window it asks in is busy with this picture.
        state("settings-files-empty", InFiles).then(|_: &mut Settings, window, cx| {
            let ask = cx.listener(|screen, _: &(), window, cx| screen.ask_to_empty(window, cx));
            window.defer(cx, move |window, cx| ask(&(), window, cx));
        }),
        changed("settings-files-none", InFiles, |settings| {
            settings.files.trash = Some(Trash::default());
        }),
        changed("settings-files-much-thrown", InFiles, |settings| {
            if let Some(trash) = &mut settings.files.trash {
                let all = trash.things.iter().cycle().take(14).cloned();
                trash.things = all.collect();
            }
        }),
        changed("settings-files-counting", InFiles, |settings| {
            settings.files = Files {
                folder: settings.files.folder.clone(),
                ..Files::default()
            };
        }),
        changed("settings-files-pointed-out", InFiles, |settings| {
            let mut all = settings.files.launchers.to_vec();
            all.push(crate::data::Elsewhere {
                folder: r"E:\게임\마인크래프트\모드팩 모음\2024년에 하던 것\instances".into(),
                pointed_out: Some(r"E:\게임".into()),
                ..Default::default()
            });
            settings.files.launchers = all.into();
            settings.files.limits.speed = Some(3);
        }),
        changed("settings-files-locked", InFiles, |settings| {
            settings.files.is_locked = true;
        }),
        changed("settings-files-not-moved", InFiles, |settings| {
            settings.files.not_moved = Some(moru_frame::Both {
                ko: "그 디스크에는 4.1GB만 남았어요. 12.3GB가 들어갈 곳을 골라 주세요.".into(),
                en: "That disk has 4.1GB left. Pick a place for 12.3GB.".into(),
            });
        }),
        state("settings-files-moving", InFiles).then(|screen: &mut Settings, _, cx| {
            screen.act(Act::MoveFolder(r"D:\Games\moru".into()), cx)
        }),
        state("settings-advanced", Translating)
            .then(|screen: &mut Settings, window, cx| screen.open_advanced(true, window, cx)),
        state("settings-advanced-changed", Translating)
            .data(|sample| {
                sample.act(Act::SetRole(
                    crate::data::Role::Terms,
                    Some("google/gemini-3.8-flash".into()),
                ));
                sample.act(Act::SetRoleEffort(
                    crate::data::Role::Terms,
                    Some("high".into()),
                ));
                sample.act(Act::SetFallbacks(
                    crate::data::Role::Terms,
                    vec!["openai-codex/gpt-6.1-terra".into()],
                ));
            })
            .then(|screen: &mut Settings, window, cx| screen.open_advanced(true, window, cx)),
        state("settings-advanced-missing", Translating)
            .data(|sample| {
                sample.act(Act::SetRole(
                    crate::data::Role::Terms,
                    Some("google/gemini-3.8-flash".into()),
                ));
                sample.change(|settings| {
                    for role in std::sync::Arc::make_mut(&mut settings.advanced.roles) {
                        if role.role == crate::data::Role::Terms {
                            role.missing = true;
                        }
                    }
                    for model in std::sync::Arc::make_mut(&mut settings.advanced.models) {
                        if model.id == "google/gemini-3.8-flash" {
                            model.connected = false;
                        }
                    }
                });
            })
            .then(|screen: &mut Settings, window, cx| screen.open_advanced(true, window, cx)),
        state("settings-advanced-reset", Translating)
            .data(|sample| {
                sample.act(Act::SetRole(
                    crate::data::Role::Terms,
                    Some("google/gemini-3.8-flash".into()),
                ));
                sample.act(Act::SetRoleEffort(
                    crate::data::Role::Terms,
                    Some("high".into()),
                ));
                sample.act(Act::ResetRoles);
            })
            .then(|screen: &mut Settings, window, cx| screen.open_advanced(true, window, cx)),
        changed("settings-advanced-saving", Translating, |known| {
            known.advanced.saving = true
        })
        .then(|screen: &mut Settings, window, cx| screen.open_advanced(true, window, cx)),
        changed("settings-advanced-loading", Translating, |known| {
            known.advanced.loading = true
        })
        .then(|screen: &mut Settings, window, cx| screen.open_advanced(true, window, cx)),
        changed("settings-advanced-error", Translating, |known| {
            known.advanced.problem = Some(
                moru_frame::Word("설정을 저장하지 못했어요", "Could not save settings").into(),
            );
        })
        .then(|screen: &mut Settings, window, cx| screen.open_advanced(true, window, cx)),
        changed("settings-advanced-empty", Translating, |known| {
            known.advanced.models = std::sync::Arc::default();
            for role in std::sync::Arc::make_mut(&mut known.advanced.roles) {
                role.default = None;
            }
        })
        .then(|screen: &mut Settings, window, cx| screen.open_advanced(true, window, cx)),
        state("settings-advanced-details", Translating)
            .then(|screen: &mut Settings, window, cx| screen.open_advanced(true, window, cx))
            .then(down),
        state("settings-translate", Translating),
        state("settings-translate-end", Translating).then(down),
        translating("settings-translate-set", |now| {
            now.budget.limit = Some(5_000);
            (now.shares, now.is_named) = (true, true);
            now.speech = Some(crate::data::Speech::Polite);
            now.skips = ["jade", "modernfix", "craftpresence", "entityculling"]
                .map(Into::into)
                .into();
        })
        .then(down),
        translating("settings-translate-limit", |now| {
            now.budget.limit = Some(5_000);
            now.ai = None;
        }),
        changed("settings-translate-waking", Translating, |settings| {
            settings.translating = None;
        }),
        state("settings-general", Program),
        changed("settings-general-newest", Program, |settings| {
            (settings.program.newest, settings.program.is_newest) = (None, true);
        }),
        // Nobody has asked, or got an answer.
        changed("settings-general-unasked", Program, |settings| {
            settings.program.newest = None;
        }),
        changed("settings-general-renewing", Program, |settings| {
            settings.program.is_renewing = true;
        }),
    ]
}
