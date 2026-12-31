//! The game, its worlds and servers, and the pictures taken in it, each called as in the design.

use moru_frame::{
    Closing, Offer, Place, Side, Tab, Word, before_start,
    shots::{Shot, shot},
    words::KOREAN,
};

use super::why;
use crate::{
    PackScreen,
    data::{Backup, Backups, Game, Kind, Opens, Pack, State, Trouble, WorldWork},
    sample::{COBBLEVERSE, PROMINENCE, Sample},
};

/// The pack from the side one plays on.
fn play(name: &'static str, change: impl Fn(&mut Pack) + 'static) -> Shot<Sample> {
    shot(name, Place::Pack(PROMINENCE.into(), Tab::Worlds))
        .side(Side::Play)
        .data(move |sample: &mut Sample| change(sample.played()))
}

/// One with a shared translation, from the same side.
fn offered(name: &'static str, by_mod: bool, game: Game) -> Shot<Sample> {
    shot(name, Place::Pack(COBBLEVERSE.into(), Tab::Worlds))
        .side(Side::Play)
        .data(move |sample: &mut Sample| sample.offered(by_mod).game = game.clone())
}

fn game(name: &'static str, game: Game) -> Shot<Sample> {
    play(name, move |pack| pack.game = game.clone())
}

fn crash(name: &'static str, trouble: Trouble) -> Shot<Sample> {
    game(name, Sample::crashed(trouble))
}

/// Why an account can't play, in the words of the accounts, and what can be done about it.
const NO_GAME: Word = Word(
    "이 계정에는 마인크래프트 자바 에디션이 없어요",
    "This account doesn’t own Minecraft: Java Edition",
);
const ANOTHER: Word = Word(
    "다른 Microsoft 계정으로 로그인해 보세요",
    "Try signing in with a different Microsoft account",
);

fn no_player(name: &'static str, why: Word, then: Option<Word>) -> Shot<Sample> {
    let trouble = Trouble::NoPlayer {
        why: why.into(),
        then: then.map(Into::into),
        signs_in: true,
    };
    game(
        name,
        Game::Crashed {
            trouble,
            log: "".into(),
            seeks: false,
        },
    )
}

/// Somebody has asked the game to close.
fn closes(name: &'static str, tab: Tab, game: Game, closing: Closing) -> Shot<Sample> {
    shot(name, Place::Pack(PROMINENCE.into(), tab))
        .side(Side::Play)
        .data(move |sample: &mut Sample| {
            let pack = sample.played();
            (pack.game, pack.closing) = (game.clone(), Some(closing));
        })
}

/// The question before a pack starts for the first time.
fn asked(name: &'static str, is_translated: bool) -> Shot<Sample> {
    play(name, |_| {}).then(move |_: &mut PackScreen, window, cx| {
        let offer = Offer {
            to: KOREAN.say(cx),
            is_translated,
        };
        // The window is still at work on its own.
        cx.defer_in(window, move |screen, window, cx| {
            let question = before_start(offer, screen.shell.clone(), |_, _| {}, cx);
            screen
                .shell
                .update(cx, |shell, cx| shell.ask(Some(question.into()), window, cx))
                .ok();
        })
    })
}

/// What the page says of the game.
pub(super) fn games() -> Vec<Shot<Sample>> {
    let (starts, runs) = (Sample::starting, Sample::running);
    let memory = Trouble::Memory {
        given: 10,
        enough: Some(12),
    };
    let missing = Trouble::Missing {
        mods: vec!["Fabric API".into()],
        can: true,
    };
    vec![
        game("play-getting", Sample::getting()),
        game("play-starting", Sample::starting()),
        game("play-running", Sample::running()),
        // The window is still at work on its own.
        game("play-stop", Sample::running())
            .then(|_: &mut PackScreen, window, cx| cx.defer_in(window, PackScreen::ask_to_stop)),
        closes("play-closing", Tab::Worlds, runs(), Closing::Asked),
        closes("play-stays", Tab::Worlds, runs(), Closing::Stays),
        closes("play-stays-elsewhere", Tab::Mods, runs(), Closing::Stays),
        closes("play-force", Tab::Worlds, runs(), Closing::Stays)
            .then(|_: &mut PackScreen, window, cx| cx.defer_in(window, PackScreen::ask_to_force)),
        closes(
            "play-starting-closing",
            Tab::Worlds,
            starts(),
            Closing::Asked,
        ),
        closes("play-starting-stays", Tab::Worlds, starts(), Closing::Stays),
        closes(
            "play-starting-stays-elsewhere",
            Tab::Mods,
            starts(),
            Closing::Stays,
        ),
        game("play-opening", Game::Opening),
        game("play-official", Game::HandedOver),
        play("play-official-first", |pack| {
            (pack.game, pack.offers_sign_in) = (Game::HandedOver, true);
        }),
        game(
            "play-sign-in",
            Game::Nobody {
                why: None,
                then: None,
            },
        ),
        game(
            "play-sign-in-refused",
            Game::Nobody {
                why: Some(NO_GAME.into()),
                then: Some(ANOTHER.into()),
            },
        ),
        play("play-no-official", |pack| {
            (pack.game, pack.offers_sign_in) = (Game::NoLauncher, true);
        }),
        asked("mangchi-launch", false),
        asked("mangchi-launch-translated", true),
        play("play-into-world", |pack| {
            pack.game = Sample::running();
            pack.place = Some("하스투리안 생존".into());
        }),
        play("play-without-mangchi", |pack| {
            pack.game = Sample::running();
            pack.without_mangchi =
                Some("mangchi-0.9.4.jar: Permission denied (os error 13)".into());
        }),
        crash("play-crash-memory", memory.clone()),
        why(crash("play-crash-memory-why", memory)),
        crash(
            "play-crash-system",
            Trouble::TooMuchMemory {
                given: 10,
                enough: Some(8),
            },
        ),
        crash("play-crash-missing", missing.clone()),
        // The same, while it is still being found out what can be done.
        crash("play-crash-seeks", missing)
            .data(|sample| {
                if let Game::Crashed { seeks, .. } = &mut sample.pack_mut(PROMINENCE).game {
                    *seeks = true;
                }
            })
            .then(|_: &mut PackScreen, _, _| {})
            .after(1_400),
        crash(
            "play-crash-duplicate",
            Trouble::Twice {
                name: "Sodium".into(),
                can: true,
            },
        ),
        crash(
            "play-crash-corrupt",
            Trouble::Broken {
                name: "BetterEnd".into(),
                can: true,
            },
        ),
        crash(
            "play-crash-loader",
            Trouble::WrongLoader {
                name: "JourneyMap".into(),
                theirs: Some("Forge".into()),
                ours: "Fabric".into(),
                can: true,
            },
        ),
        crash(
            "play-crash-java",
            Trouble::Java {
                needs: Some(17),
                can: true,
                is_here: false,
            },
        ),
        crash(
            "play-crash-driver",
            Trouble::Graphics {
                page: Some(("Intel".into(), "https://www.intel.com".into())),
            },
        ),
        crash(
            "play-crash-mod",
            Trouble::Mod {
                name: "Chipped".into(),
                can: true,
            },
        )
        .data(|sample| {
            // Of its blocks there are some in the worlds.
            let chipped = &mut sample.pack_mut(PROMINENCE).content_mut(Kind::Mods)[0];
            (chipped.name, chipped.has_things) = ("Chipped".into(), true);
        }),
        crash(
            "play-crash-arguments",
            Trouble::Arguments {
                said: "Unrecognized VM option 'UseFooGC'".into(),
                is_own: true,
            },
        ),
        crash(
            "play-crash-command",
            Trouble::Command {
                said: "backup-world: command not found".into(),
                is_own: false,
            },
        ),
        crash("play-crash-unknown", Trouble::Unknown),
        no_player(
            "play-sign-in-again",
            Word(
                "Microsoft 계정에 다시 로그인해 주세요",
                "Sign in to your Microsoft account again",
            ),
            None,
        ),
        no_player("play-refused", NO_GAME, Some(ANOTHER)),
        game(
            "play-no-start",
            Game::Crashed {
                trouble: Trouble::NoStart {
                    why: "먼저 Minecraft Launcher 창을 닫아 주세요".into(),
                },
                log: "".into(),
                seeks: false,
            },
        ),
    ]
}

pub(super) fn all_worlds() -> Vec<Shot<Sample>> {
    let failed = |name| play(name, |pack| pack.world_work = Sample::not_a_world());
    vec![
        play("pack-play", |_| {}),
        play("pack-play-none", |pack| pack.translated = Some(0)),
        offered("pack-play-shared", false, Game::Off),
        offered("pack-play-shared-playing", false, Sample::running()),
        offered("pack-play-shared-mangchi", true, Sample::running()),
        play("pack-worlds-removed", |pack| {
            pack.removed_world = Some(pack.worlds.remove(1));
        }),
        // Only its own folder, as somebody has it who has just got the pack.
        play("pack-worlds-empty", |pack| {
            pack.worlds.clear();
            pack.servers.clear();
            pack.screenshots.clear();
            (pack.played_for, pack.last_played) = (None, None);
        }),
        play("pack-worlds-reading", |pack| {
            pack.worlds.clear();
            pack.servers.clear();
            pack.reading.worlds = State::Looking;
        }),
        play("pack-worlds-no-pictures-yet", |pack| {
            pack.screenshots.clear();
            pack.reading.screenshots = State::Looking;
        }),
        play("pack-worlds-no-answer", |pack| {
            pack.servers[0].players = None
        }),
        failed("pack-worlds-failed"),
        why(failed("pack-worlds-failed-why")),
    ]
}

/// The backups of its first world.
pub(super) fn backups() -> Vec<Shot<Sample>> {
    let looked_at = |name, count, change: fn(&mut Pack, &mut Vec<Backup>)| {
        play(name, move |pack| {
            pack.worlds[0].backups = count;
            let mut all = Sample::backups(count, &pack.minecraft);
            change(pack, &mut all);
            pack.backups = Some(Backups {
                world: pack.worlds[0].id.clone(),
                all: Some(all),
            });
        })
        .then(|screen: &mut PackScreen, _, cx| screen.open_backups("w-p2-1".into(), cx))
    };
    let older = |_: &mut Pack, all: &mut Vec<Backup>| {
        for backup in &mut all[1..] {
            if let Some(was) = &mut backup.was {
                (was.game, was.opens) = (Some("1.19.2".into()), Opens::Upgraded);
            }
        }
    };
    vec![
        looked_at("pack-backups", 3, |_, _| {}),
        looked_at("pack-backups-one", 1, |_, _| {}),
        looked_at("pack-backups-none", 0, |_, _| {}),
        // One is broken, and one from a newer version.
        looked_at("pack-backups-many", 30, |_, all| {
            all[2].was = None;
            if let Some(was) = &mut all[4].was {
                (was.game, was.opens) = (Some("1.21.1".into()), Opens::MayBreak);
            }
        }),
        looked_at("pack-backups-now", 3, |_, all| all[0].is_now = true),
        looked_at("pack-backups-playing", 3, |pack, _| {
            pack.game = Sample::running()
        }),
        looked_at("pack-backups-older", 3, older),
        looked_at("pack-backup-ask", 3, older).then(|_: &mut PackScreen, window, cx| {
            let mut backup = Sample::backups(2, &"1.19.2".into()).remove(1);
            if let Some(was) = &mut backup.was {
                was.opens = Opens::Upgraded;
            }
            // The window is still at work on its own.
            cx.defer_in(window, move |screen, window, cx| {
                screen.pick_backup(&backup, window, cx)
            })
        }),
        play("pack-backup-saving", |pack| {
            pack.world_work = WorldWork::BackingUp {
                worlds: vec![pack.worlds[0].name.clone()],
                done_mb: 120,
                total_mb: 412,
            };
        }),
        play("pack-backup-restoring", |pack| {
            pack.world_work = WorldWork::Restoring {
                worlds: vec![pack.worlds[0].name.clone()],
                made: "2026-12-16 10:45".into(),
            };
        }),
    ]
}

pub(super) fn screenshots() -> Vec<Shot<Sample>> {
    let photos = |name| {
        play(name, |_| {}).then(|_: &mut PackScreen, window, cx| {
            // The window is still at work on its own.
            cx.defer_in(window, |screen, window, cx| screen.show_photos(window, cx))
        })
    };
    vec![photos("pack-photos")]
}
