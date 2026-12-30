//! The tab with the settings.

use moru_frame::{
    Place, Tab,
    shots::{Shot, shot},
    starting::{Frame, Line},
};

use super::{both, end};
use crate::{
    PackScreen,
    data::{Java, Mangchi, Pack, Source as _},
    sample::{HASTURIAN, PROMINENCE, Sample},
};

/// A pack nobody has set anything for, with moru's own mod in it.
fn state(name: &'static str) -> Shot<Sample> {
    changed(name, |_| {})
}

fn changed(name: &'static str, change: impl Fn(&mut Pack) + 'static) -> Shot<Sample> {
    shot(name, Place::Pack(HASTURIAN.into(), Tab::Settings)).data(move |sample: &mut Sample| {
        let pack = sample.pack_mut(HASTURIAN);
        pack.mangchi = Some(Mangchi {
            is_on: Some(true),
            version: Some("0.1.0 · 17b0edf".into()),
        });
        change(pack);
    })
}

fn own(pack: &mut Pack) {
    let settings = &mut pack.settings;
    (settings.memory.set, settings.memory.is_own) = (Some(20 * 1024), true);
    settings.group = Some("RPG".into());
    settings.java.own = Some(Java {
        name: "Eclipse Adoptium 8u421".into(),
        program: Some("/java/8/bin/java".into()),
        trouble: Some(both(
            "자바 8로는 켤 수 없어요. 자바 17부터 돼요",
            "Java 8 is too old. It needs Java 17",
        )),
    });
    let ways = &mut settings.ways;
    ways.window.own = Some(Frame::Size(1920, 1080));
    ways.java_args.own = Some("-XX:+UseZGC -Dfml.readTimeout=120".into());
    ways.before.own = Some("git -C \"$INST_MC_DIR\" pull".into());
    ways.variables.own = Some([("__GL_THREADED_OPTIMIZATIONS".into(), "1".into())].into());
}

/// Two people have signed in to play.
fn many(name: &'static str, own: Option<&'static str>) -> Shot<Sample> {
    changed(name, move |pack| {
        pack.settings.ways.is_official = false;
        pack.settings.account = own.map(Into::into);
    })
    .data(Sample::sign_in)
}

pub(super) fn settings() -> Vec<Shot<Sample>> {
    vec![
        state("pack-settings"),
        end(state("pack-settings-end")),
        many("pack-settings-many", None),
        end(many("pack-settings-many-end", Some("dalbit"))),
        changed("pack-settings-own", own),
        end(changed("pack-settings-own-end", own)),
        // Where a game that didn't start with these leads.
        changed("pack-settings-mend", |pack| {
            pack.settings.ways.java_args.own = Some("-XX:+UseZGCC".into());
        })
        // It tells the window where it is, and that is busy with this picture.
        .then(|_: &mut PackScreen, window, cx| {
            let go = cx.listener(|screen, _: &(), window, cx| {
                screen.go_to_line(Line::JavaArgs, true, window, cx)
            });
            window.defer(cx, move |window, cx| go(&(), window, cx));
        }),
        // The drawing asks it below what is set about the pack.
        end(state("pack-loader").data(|sample| {
            let worlds = sample.pack(PROMINENCE).worlds.clone();
            sample.pack_mut(HASTURIAN).worlds = worlds;
        }))
        .then(|_: &mut PackScreen, window, cx| {
            // The window is still at work on its own.
            cx.defer_in(window, |screen, window, cx| {
                screen.choose_loader("Forge", window, cx)
            })
        }),
        end(changed("pack-settings-mine", |pack| pack.launcher = None)),
        changed("pack-settings-unknown", |pack| {
            pack.settings.memory = Default::default();
            pack.backdrops.clear();
            pack.mangchi = None;
        }),
    ]
}
