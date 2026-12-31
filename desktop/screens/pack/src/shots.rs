//! The states of a pack's page.

mod game;
mod settings;
mod translation;

use gpui::{AnyView, App, AppContext as _, Context, WeakEntity, Window};
use moru_frame::{
    Both, Desk, Far, NoCurseForge, Place, Shell, Tab,
    shots::{Shot, shot},
};
use moru_rate::{
    Rates,
    data::{Now, Pictures, UnderWay},
    sample::{IN_JAPANESE, Sample as Lines, WITH_ITS_GIFT},
};

use crate::{
    PackScreen, VersionsScreen,
    data::{Act, Down, Dropped, Game, Gift, Kind, Languages, Pack, Source as _, State, Work},
    mods::{Filter, Mods},
    sample::{CRAFT, FABULOUS, PROMINENCE, Sample},
};

pub fn open(
    sample: Sample,
    place: &Place,
    shell: WeakEntity<Shell>,
    window: &mut Window,
    cx: &mut App,
) -> AnyView {
    let lines = match place {
        Place::Pack(id, _) => lines_of(&sample.pack(id)),
        _ => Lines::default(),
    };
    let desk = cx.new(|_| Desk::new(Box::new(sample) as _));
    match place {
        Place::Pack(id, tab) => cx
            .new(|cx| {
                let rate = cx.new(|_| Desk::new(Box::new(lines) as _));
                let rates = cx.new(|cx| Rates::new(rate, shell.clone(), id.clone(), window, cx));
                PackScreen::new(desk, rates, shell, id.clone(), *tab, window, cx)
            })
            .into(),
        Place::Versions(id, to) => cx
            .new(|cx| VersionsScreen::new(desk, shell, id.clone(), to.clone(), window, cx))
            .into(),
        _ => panic!("{place:?} is not a pack's"),
    }
}

/// What the table below shows of a pack that is like this.
fn lines_of(pack: &Pack) -> Lines {
    let is_usual = pack.languages.to == Languages::default().to;
    let mut lines = Lines::of(match &pack.gift {
        _ if !is_usual => IN_JAPANESE,
        Some(Gift::In { .. }) => WITH_ITS_GIFT,
        _ => &pack.id,
    });
    match pack.lines {
        Some(counted) if counted.left() == 0 => lines.finish(),
        Some(counted) if counted.done == 0 => lines.begin(),
        _ => {}
    }
    if pack.translating.is_some() {
        lines.pictures = Pictures::ReadNow(317);
        let by_mod = pack.by_mod;
        lines.now = Now::Translating(UnderWay {
            by_mod: by_mod.then_some(pack.seen),
            recounts: by_mod,
        });
        if by_mod {
            lines.finish_first();
        }
    } else if pack.counts_again || matches!(pack.gift, Some(Gift::Working { .. })) {
        lines.now = Now::Changing;
    }
    lines
}

fn state(name: &'static str) -> Shot<Sample> {
    shot(name, Place::Pack(CRAFT.into(), Tab::Mods))
        .data(|sample: &mut Sample| sample.pack_mut(CRAFT).game = Game::Off)
}

/// Does something in the tab with the mods.
fn mods(shot: Shot<Sample>, act: impl Fn(&mut Mods, &mut Context<Mods>) + 'static) -> Shot<Sample> {
    shot.then(move |screen: &mut PackScreen, _, cx| {
        screen.mods.update(cx, |mods, cx| act(mods, cx))
    })
}

fn kind(name: &'static str, kind: Kind) -> Shot<Sample> {
    mods(state(name), move |mods, cx| mods.show_kind(kind, cx))
}

fn search(name: &'static str, words: &'static str) -> Shot<Sample> {
    mods(state(name), move |mods, cx| {
        mods.search()
            .update(cx, |field, cx| field.set_words(words, cx))
    })
}

/// The page scrolled to its end.
fn end(shot: Shot<Sample>) -> Shot<Sample> {
    shot.then(|screen: &mut PackScreen, _, cx| screen.scroll_to(f32::MAX, cx))
}

/// What is folded away, unfolded.
fn why(shot: Shot<Sample>) -> Shot<Sample> {
    shot.then(|screen: &mut PackScreen, _, cx| screen.turn_details(cx))
}

fn both(ko: &'static str, en: &'static str) -> Both {
    Both {
        ko: ko.into(),
        en: en.into(),
    }
}

/// The mods of a pack that somebody else made and one's own are in.
fn mine(name: &'static str) -> Shot<Sample> {
    shot(name, Place::Pack(PROMINENCE.into(), Tab::Mods)).data(Sample::with_my_mods)
}

fn updating(name: &'static str, id: &'static str) -> Shot<Sample> {
    mods(mine(name), move |mods, cx| {
        mods.ask_to_update(id.into(), cx)
    })
}

/// Mods go, or it is asked whether they shall.
fn letting_go(shot: Shot<Sample>, ids: &'static [&'static str], removes: bool) -> Shot<Sample> {
    shot.then(move |screen: &mut PackScreen, window, cx| {
        let mods = screen.mods.clone();
        // The window it asks in is busy with this picture.
        window.defer(cx, move |window, cx| {
            mods.update(cx, |mods, cx| {
                for id in ids {
                    mods.choose(&(*id).into(), cx);
                }
                mods.let_chosen_go(removes, window, cx)
            })
        });
    })
}

fn my_mods() -> Vec<Shot<Sample>> {
    vec![
        mine("mine"),
        mine("mine-by-moru").data(|sample| {
            let mods = &mut sample.pack_mut(PROMINENCE).mods;
            let first = &mut std::sync::Arc::make_mut(mods)[0];
            (first.mine, first.by_moru, first.update) = (false, true, None);
        }),
        updating("mine-newer-pack", "cupboard"),
        updating("mine-newer-alone", "emi"),
        letting_go(mine("mine-remove"), &["cupboard"], true),
        mods(mine("mine-only"), |mods, cx| {
            mods.show_filter(Filter::Mine, cx)
        }),
        mods(mine("mine-changed"), |mods, cx| {
            mods.show_filter(Filter::Changed, cx)
        }),
        mods(mine("mine-chosen"), |mods, cx| {
            for id in ["iris", "emi", "cupboard"] {
                mods.choose(&id.into(), cx);
            }
        }),
        shot("mine-own", Place::Pack(PROMINENCE.into(), Tab::Mods)).data(Sample::own),
    ]
}

/// The versions of a pack, or what going to one of them would change.
fn versions(name: &'static str, to: Option<&'static str>) -> Shot<Sample> {
    let place = Place::Versions(PROMINENCE.into(), to.map(Into::into));
    shot(name, place).data(|sample: &mut Sample| sample.pack_mut(PROMINENCE).translated = Some(97))
}

fn all_versions() -> Vec<Shot<Sample>> {
    type Screen = VersionsScreen;
    let page = |name| versions(name, None);
    let review = |name| versions(name, Some("v4.3.0"));
    let picked = |name, version: &'static str| {
        page(name).then(move |screen: &mut Screen, _, cx| screen.pick(version.into(), cx))
    };
    let end =
        |shot: Shot<Sample>| shot.then(|screen: &mut Screen, _, cx| screen.scroll_to(f32::MAX, cx));
    let unfold = |shot: Shot<Sample>, id: &'static str| {
        shot.then(move |screen: &mut Screen, _, cx| screen.turn_fold(id, cx))
    };
    let down = |name| {
        versions(name, Some("v4.2.0"))
            .data(|sample| sample.pack_mut(PROMINENCE).version = "v4.3.0".into())
    };
    let minecraft = |name| {
        let place = Place::Versions(FABULOUS.into(), Some("15.0.0".into()));
        shot(name, place)
            .data(|sample: &mut Sample| sample.pack_mut(FABULOUS).version = "14.2.0".into())
    };
    let failed = |name| page(name).data(|sample| sample.versions.change = sample.versions.failed());
    let file = |name, file: &'static str| {
        page(name).data(move |sample| {
            sample.act(PROMINENCE, Act::LookAtFile(file.into()));
        })
    };
    // A CurseForge ZIP, while CurseForge doesn't say what is in it.
    let unread = |name, why| {
        page(name).data(move |sample| {
            let file = "Prominence II v4.3.0.zip";
            sample.versions.file = Some(Dropped::NoAnswer {
                file: file.into(),
                why,
                from: file.into(),
            });
        })
    };
    let theirs = |sample: &mut Sample| {
        sample.pack_mut(PROMINENCE).launcher = Some("CurseForge".into());
    };
    // So long that the dots of what goes on have come.
    let a_while = |shot: Shot<Sample>| shot.then(|_: &mut Screen, _, _| {}).after(1_400);
    let uncounted =
        |shot: Shot<Sample>, state| shot.data(move |sample| sample.versions.go_uncounted(state));
    vec![
        page("versions"),
        end(page("versions-end")),
        page("versions-beta").then(|screen: &mut Screen, _, cx| {
            screen.show_betas(true, cx);
            screen.pick("v4.3.1-beta.1".into(), cx);
        }),
        picked("versions-now", "v4.2.0"),
        picked("versions-earlier", "v4.1.12"),
        a_while(page("versions-unread").data(|sample| sample.versions.go_unread())),
        page("versions-looking").data(|sample| sample.versions.state = State::Looking),
        page("versions-unanswered").data(|sample| sample.versions.state = State::Failed),
        page("versions-curseforge-closed")
            .data(|sample| sample.versions.go_unanswered(NoCurseForge::Closed)),
        page("versions-curseforge-busy")
            .data(|sample| sample.versions.go_unanswered(NoCurseForge::Busy)),
        review("versions-comparing").data(|sample| sample.versions.looking = Some(Far::default())),
        review("versions-comparing-files").data(|sample| {
            sample.versions.looking = Some(Far {
                percent: 24,
                megabytes: Some((12, 49)),
                speed: Some(8.1),
                now: Some(moru_frame::Now::Pack),
                ..Far::default()
            });
        }),
        review("versions-preview"),
        a_while(uncounted(
            review("versions-preview-counting"),
            State::Looking,
        )),
        uncounted(review("versions-preview-uncounted"), State::Failed),
        review("versions-preview-ai")
            .then(|screen: &mut Screen, _, cx| screen.translate_new(true, cx)),
        end(review("versions-preview-end")),
        unfold(review("versions-preview-mods"), "mods"),
        end(unfold(
            unfold(unfold(review("versions-preview-all"), "mods"), "settings"),
            "mine",
        )),
        minecraft("versions-preview-minecraft"),
        end(minecraft("versions-preview-minecraft-end")),
        down("versions-down"),
        uncounted(down("versions-down-counting"), State::Looking),
        down("versions-down-restore")
            .then(|screen: &mut Screen, _, cx| screen.choose_way(Down::Restore, cx)),
        page("versions-running").data(|sample| sample.versions.change = sample.versions.running()),
        page("versions-done").data(|sample| {
            sample.pack_mut(PROMINENCE).version = "v4.3.0".into();
            sample.versions.change = sample.versions.done();
        }),
        page("versions-undo")
            .data(|sample| {
                let pack = sample.pack_mut(PROMINENCE);
                pack.version = "v4.3.0".into();
                let pack = pack.clone();
                sample.versions.way_back = Some(sample.versions.after_a_world(&pack));
            })
            .then(|_: &mut Screen, window, cx| {
                let view = cx.entity();
                window.defer(cx, move |window, cx| {
                    view.update(cx, |screen, cx| screen.take_back(window, cx))
                });
            }),
        failed("versions-failed"),
        unfold(failed("versions-failed-why"), "why"),
        file(
            "versions-dropped",
            "/tmp/Prominence™ II Hasturian Era v4.3.0.mrpack",
        ),
        file("versions-other", "/tmp/All the Mods 10 - 2.41.mrpack"),
        file("versions-unknown", "/tmp/notes.txt"),
        unread("versions-dropped-closed", NoCurseForge::Closed),
        unread("versions-dropped-busy", NoCurseForge::Busy),
        // One that the CurseForge app keeps.
        page("versions-theirs").data(theirs),
        review("versions-preview-theirs").data(theirs),
    ]
}

pub fn all() -> Vec<Shot<Sample>> {
    let mut all = mods_states();
    all.extend(all_versions());
    all.extend(my_mods());
    all.extend(translation::translations());
    all.extend(game::games());
    all.extend(game::all_worlds());
    all.extend(game::backups());
    all.extend(game::screenshots());
    all.extend(settings::settings());
    all
}

/// Two of the mods have blocks that worlds lose without them.
fn in_worlds(name: &'static str) -> Shot<Sample> {
    state(name).data(|sample| {
        let mods = sample.pack_mut(CRAFT).content_mut(Kind::Mods).iter_mut();
        for content in mods.filter(|content| ["mmorpg", "emi"].contains(&&*content.id)) {
            content.has_things = true;
        }
    })
}

fn backing_up(name: &'static str, mods: &'static [&'static str]) -> Shot<Sample> {
    in_worlds(name).data(move |sample| {
        sample.pack_mut(CRAFT).work = Work::BackingUp {
            mods: mods.iter().map(|id| (*id).into()).collect(),
            done_mb: 412,
            total_mb: 1_204,
        };
    })
}

fn mods_states() -> Vec<Shot<Sample>> {
    vec![
        state("mods"),
        // The list comes first, then what is newer, and at last what is translated.
        state("mods-reading").data(|sample| {
            let pack = sample.pack_mut(CRAFT);
            pack.reading.contents[Kind::Mods as usize] = State::Looking;
            pack.reading.newer = State::Looking;
            pack.content_mut(Kind::Mods).clear();
        }),
        state("mods-listed").data(|sample| {
            let pack = sample.pack_mut(CRAFT);
            pack.reading.newer = State::Looking;
            for content in pack.content_mut(Kind::Mods) {
                (content.speech, content.update) = (None, None);
            }
        }),
        mods(
            state("mods-added").data(|sample| sample.pack_mut(CRAFT).added = Some(Sample::added())),
            |mods, cx| {
                mods.choose(&"mmorpg".into(), cx);
                mods.choose(&"emi".into(), cx);
            },
        ),
        mods(state("mods-add"), |mods, cx| mods.open_drawer(true, cx)),
        mods(
            state("mods-add-curseforge").data(|sample| sample.open_curseforge(None)),
            |mods, cx| mods.open_drawer(true, cx),
        ),
        mods(
            state("mods-add-curseforge-silent")
                .data(|sample| sample.open_curseforge(Some(NoCurseForge::Silent))),
            |mods, cx| mods.open_drawer(true, cx),
        ),
        letting_go(in_worlds("mods-disable"), &["mmorpg"], false),
        letting_go(in_worlds("mods-disable-looking"), &["mmorpg"], false).data(|sample| {
            let pack = sample.pack_mut(CRAFT);
            pack.reading.worlds = State::Looking;
            pack.worlds.clear();
        }),
        letting_go(in_worlds("mods-delete"), &["mmorpg"], true),
        letting_go(in_worlds("mods-many"), &["mmorpg", "emi"], false),
        letting_go(in_worlds("mods-disable-kept"), &["mmorpg"], false).data(|sample| {
            for world in &mut sample.pack_mut(CRAFT).worlds {
                world.is_kept = true;
            }
        }),
        backing_up("mods-backup", &["mmorpg"]),
        backing_up("mods-backup-many", &["mmorpg", "emi"]),
        mods(
            // Of the person's own, as the pack's are asked about in another way.
            state("mods-needed").data(|sample| sample.make_mine("library_of_exile")),
            |mods, cx| mods.ask_about_others("library_of_exile".into(), cx),
        ),
        state("mods-updating").data(|sample| sample.pack_mut(CRAFT).work = Sample::updating()),
        state("mods-updated").data(Sample::updated),
        state("mods-failed").data(|sample| sample.pack_mut(CRAFT).work = Sample::failed()),
        mods(
            state("mods-failed-why").data(|sample| sample.pack_mut(CRAFT).work = Sample::failed()),
            |mods, cx| mods.toggle_details(cx),
        ),
        state("mods-empty").data(Sample::empty),
        mods(state("mods-newer"), |mods, cx| {
            mods.show_filter(Filter::Newer, cx)
        }),
        mods(state("mods-trouble"), |mods, cx| {
            mods.show_filter(Filter::Trouble, cx)
        }),
        search("mods-search", "delight"),
        search("mods-search-none", "없는 모드"),
        state("mods-middle").then(|screen: &mut PackScreen, _, cx| screen.scroll_to(9_000., cx)),
        state("mods-end").then(|screen: &mut PackScreen, _, cx| screen.scroll_to(f32::MAX, cx)),
        kind("mods-shaders", Kind::Shaders),
        kind("mods-resourcepacks", Kind::ResourcePacks),
        kind("mods-datapacks", Kind::DataPacks),
        mods(kind("mods-shaders-add", Kind::Shaders), |mods, cx| {
            mods.open_drawer(true, cx)
        }),
        // The longest title there is.
        mods(
            kind("mods-resourcepacks-add-curseforge", Kind::ResourcePacks)
                .data(|sample| sample.open_curseforge(None)),
            |mods, cx| mods.open_drawer(true, cx),
        ),
        kind("mods-shaders-empty", Kind::Shaders).data(Sample::empty),
    ]
}
