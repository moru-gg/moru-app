//! The tab with the translation, and what can be done from the head of the page.

use gpui::{
    Context, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, PlatformInput, Window, point, px,
};
use moru_frame::{Bar, Going, Need, Place, Seen, Tab, Translating, Wait, shots::Shot, shots::shot};
use moru_rate::Rates;

use super::both;
use crate::{
    PackScreen,
    data::{
        ByName, Counted, Game, Gift, Given, Kind, Language, Obstacle, OtherAi, Pack, Reading, State,
    },
    sample::{ATM10, BACKROOMS, COBBLEVERSE, HASTURIAN, Sample},
};

/// A pack as somebody finds it who comes to translate it.
fn page(name: &'static str, pack: &'static str) -> Shot<Sample> {
    shot(name, Place::Pack(pack.into(), Tab::Translation))
}

/// The same, once something with it is different.
fn with(name: &'static str, pack: &'static str, change: fn(&mut Pack)) -> Shot<Sample> {
    page(name, pack).data(move |sample| change(sample.pack_mut(pack)))
}

/// With a translation somebody has shared.
fn gift(name: &'static str, gift: fn(Given) -> Gift) -> Shot<Sample> {
    page(name, COBBLEVERSE).data(move |sample| {
        let pack = sample.pack_mut(COBBLEVERSE);
        let gift = gift(Given {
            by: None,
            version: "1.8.1".into(),
            fits: true,
            lines: Some(40_446),
            works: None,
            by_mod: false,
        });
        if matches!(gift, Gift::In { .. }) {
            pack.lines = Some(Counted {
                done: 39_579,
                all: 40_175,
            });
            pack.chosen = Some("dalbit".into());
        }
        pack.gift = Some(gift);
    })
}

/// Just now, and somebody has counted what it brought.
fn is_in(given: Given) -> Gift {
    Gift::In {
        given,
        is_new: true,
        lines: Some(21_507),
        before: Some(44),
        after: Some(98),
    }
}

fn playing() -> Game {
    Game::Running {
        since: "03:07".into(),
        memory: Some((6.4, 10)),
    }
}

/// The game runs, and moru's own mod shows what is translated of it.
fn by_the_mod(shot: Shot<Sample>, pack: &'static str) -> Shot<Sample> {
    shot.data(move |sample| {
        let pack = sample.pack_mut(pack);
        pack.by_mod = true;
        pack.seen = Seen::AtOnce;
        pack.game = playing();
        if let Some(Gift::Offered(given) | Gift::In { given, .. }) = &mut pack.gift {
            given.by_mod = true;
        }
    })
}

/// The same, but the game is in another language.
fn away(shot: Shot<Sample>, pack: &'static str, seen: Seen) -> Shot<Sample> {
    by_the_mod(shot, pack).data(move |sample| sample.pack_mut(pack).seen = seen)
}

/// While the person's own AI translates it.
fn job(name: &'static str, now: Going, left: Option<u32>) -> Shot<Sample> {
    let on_the_way = page(name, HASTURIAN).data(move |sample| {
        sample.pack_mut(HASTURIAN).translating = Some(Translating {
            percent: Some(62),
            now,
            left,
            ai: "Google".into(),
        });
    });
    on_the_way.bar(match now {
        Going::Needs(_) => |bar: &mut Bar| bar.translates = Some(Going::Needs(Need::SignIn)),
        Going::Waiting(_) | Going::Paused => |bar: &mut Bar| bar.translates = Some(Going::Paused),
        _ => |bar: &mut Bar| bar.translates = Some(Going::Running),
    })
}

fn whole(pack: &mut Pack) {
    if let Some(lines) = &mut pack.lines {
        lines.done = lines.all;
    }
}

/// The same, once somebody has done something in the table of its lines.
fn lines(name: &'static str, act: fn(&mut Rates, &mut Context<Rates>)) -> Shot<Sample> {
    page(name, HASTURIAN).then(move |screen: &mut PackScreen, _, cx| {
        screen.rates.update(cx, act);
    })
}

/// So long that the dots of what goes on have come.
fn a_while(shot: Shot<Sample>) -> Shot<Sample> {
    shot.then(|_: &mut PackScreen, _, _| {}).after(1_400)
}

/// Nobody could look into it from here.
fn unknown(pack: &mut Pack) {
    pack.is_uncounted = true;
    pack.reading.contents = [State::Failed; 4];
}

/// Its menu is open.
fn more(shot: Shot<Sample>) -> Shot<Sample> {
    shot.then(|_: &mut PackScreen, window, cx| {
        window.defer(cx, |window, cx| {
            for event in press(window) {
                window.dispatch_event(event, cx);
            }
        });
    })
}

/// On the last button of the band.
fn press(window: &Window) -> [PlatformInput; 2] {
    let size = window.viewport_size();
    let sides = if size.width <= px(1060.) { 17. } else { 28. };
    let high = if size.height <= px(700.) { 92. } else { 108. };
    let position = point(size.width - px(sides + 18.), px(52. + high / 2.));
    let (button, modifiers) = (MouseButton::Left, Modifiers::default());
    [
        PlatformInput::MouseDown(MouseDownEvent {
            button,
            position,
            modifiers,
            click_count: 1,
            first_mouse: false,
        }),
        PlatformInput::MouseUp(MouseUpEvent {
            button,
            position,
            modifiers,
            click_count: 1,
        }),
    ]
}

/// 「일본어」 and the rest of those the design has.
fn others() -> Vec<Language> {
    let all = [
        ("ja_jp", "일본어", "Japanese"),
        ("zh_cn", "중국어(간체)", "Simplified Chinese"),
        ("zh_tw", "중국어(번체)", "Traditional Chinese"),
        ("de_de", "독일어", "German"),
        ("es_es", "스페인어", "Spanish"),
        ("fr_fr", "프랑스어", "French"),
        ("pt_br", "포르투갈어(브라질)", "Brazilian Portuguese"),
        ("ru_ru", "러시아어", "Russian"),
    ];
    let all = all.map(|(id, ko, en)| Language {
        id: id.into(),
        name: both(ko, en),
    });
    all.to_vec()
}

fn without_mods(sample: &mut Sample) {
    let pack = sample.pack_mut(HASTURIAN);
    pack.lines = None;
    for kind in Kind::ALL {
        pack.content_mut(kind).clear();
    }
}

/// What the band says beside the other tabs.
fn beside_others() -> Vec<Shot<Sample>> {
    vec![
        shot("pack-update", Place::Pack(HASTURIAN.into(), Tab::Settings)).data(
            |sample: &mut Sample| {
                let pack = sample.pack_mut(HASTURIAN);
                (pack.version, pack.newer) = ("v4.2.0".into(), Some("v4.3.0".into()));
            },
        ),
        shot("empty-mods", Place::Pack(HASTURIAN.into(), Tab::Mods)).data(without_mods),
        page("empty-translation", HASTURIAN).data(without_mods),
    ]
}

pub(super) fn translations() -> Vec<Shot<Sample>> {
    let mut all = of_the_tab();
    all.extend(beside_others());
    all
}

fn of_the_tab() -> Vec<Shot<Sample>> {
    let nobody_counted = |pack: &mut Pack| pack.lines = None;
    vec![
        page("pack-some", HASTURIAN),
        lines("pack-mods-picked", |rates, cx| {
            moru_rate::shots::pick(rates, &["Simply Swords", "Applied Energistics 2"], cx);
        }),
        lines("pack-mod", |rates, cx| {
            moru_rate::shots::open_lines(rates, "Simply Swords", cx);
        }),
        with("pack-all", HASTURIAN, whole),
        with("pack-none", HASTURIAN, |pack| {
            pack.lines = Some(Counted {
                done: 0,
                all: 77_555,
            });
        }),
        with("pack-offline", HASTURIAN, |pack| {
            pack.reading.translations = State::Failed;
        })
        .bar(|bar| bar.offline = true),
        with("pack-ask", HASTURIAN, |pack| {
            pack.by_name = Some(ByName::Unasked);
        }),
        with("pack-ask-looking", HASTURIAN, |pack| {
            pack.by_name = Some(ByName::Asking);
        }),
        with("pack-ask-none", HASTURIAN, |pack| {
            pack.by_name = Some(ByName::Nothing);
        }),
        with("pack-ask-failed", HASTURIAN, |pack| {
            pack.by_name = Some(ByName::Unanswered);
        }),
        a_while(with("pack-counting", HASTURIAN, nobody_counted)),
        a_while(with("pack-recounting", HASTURIAN, |pack| {
            pack.counts_again = true
        })),
        a_while(with("loading-page", HASTURIAN, |pack| {
            (pack.lines, pack.mods) = (None, Default::default());
            pack.reading.contents = [State::Looking; 4];
        })),
        with("pack-overview", BACKROOMS, unknown),
        with("pack-coming", HASTURIAN, |pack| {
            (pack.coming, pack.lines) = (Some(Sample::coming()), None);
            pack.mods = Default::default();
            pack.reading = Reading {
                contents: [State::Looking; 4],
                newer: State::Looking,
                worlds: State::Looking,
                screenshots: State::Looking,
                translations: State::Looking,
                settings: State::Looking,
            };
        })
        .bar(|bar| *bar = Bar::fetching("받는 중 1개", 1, "9.4MB/s", 59)),
        with("pack-ja", HASTURIAN, |pack| {
            pack.languages.to = both("일본어", "Japanese");
            pack.lines = Some(Counted {
                done: 25_030,
                all: 77_555,
            });
        }),
        gift("pack-shared", Gift::Offered),
        gift("pack-shared-pick", Gift::Offered)
            .then(|screen: &mut PackScreen, _, cx| screen.open_picker(cx)),
        by_the_mod(gift("pack-shared-mangchi", Gift::Offered), COBBLEVERSE),
        gift("pack-shared-playing", Gift::Offered)
            .data(|sample| sample.pack_mut(COBBLEVERSE).game = playing()),
        with("pack-shared-unknown", ATM10, |pack| {
            pack.gift = Some(Gift::Offered(Given {
                by: None,
                version: "5.4".into(),
                fits: true,
                lines: None,
                works: None,
                by_mod: false,
            }));
        }),
        with("pack-shared-other", ATM10, |pack| {
            pack.gift = Some(Gift::Offered(Given {
                by: None,
                version: "5.3".into(),
                fits: false,
                lines: None,
                works: None,
                by_mod: false,
            }));
        }),
        a_while(gift("pack-putting", |given| Gift::Working {
            goes_in: true,
            given: Some(given),
        })),
        a_while(gift("pack-removing", |given| Gift::Working {
            goes_in: false,
            given: Some(given),
        })),
        gift("pack-put", is_in),
        gift("pack-put-details", is_in)
            .then(|screen: &mut PackScreen, _, cx| screen.turn_put_in(cx)),
        gift("pack-put-world", is_in)
            .data(|sample| sample.pack_mut(COBBLEVERSE).has_new_worlds = true),
        by_the_mod(gift("pack-put-mangchi", is_in), COBBLEVERSE),
        away(
            gift("pack-put-mangchi-restart", is_in),
            COBBLEVERSE,
            Seen::AfterRestart,
        ),
        away(
            gift("pack-put-mangchi-language", is_in),
            COBBLEVERSE,
            Seen::OnceChosen,
        ),
        gift("pack-put-counting", |given| Gift::In {
            given,
            is_new: true,
            lines: None,
            before: None,
            after: None,
        }),
        gift("pack-put-later", |given| Gift::In {
            given,
            is_new: false,
            lines: None,
            before: None,
            after: None,
        }),
        gift("pack-put-failed", |given| Gift::Failed {
            given,
            why: Some(Obstacle::Game),
        }),
        job("pack-running", Going::Running, Some(18)),
        by_the_mod(
            job("pack-running-mangchi", Going::Running, Some(18)),
            HASTURIAN,
        ),
        away(
            job("pack-running-mangchi-restart", Going::Running, Some(18)),
            HASTURIAN,
            Seen::AfterRestart,
        ),
        away(
            job("pack-running-mangchi-language", Going::Running, Some(18)),
            HASTURIAN,
            Seen::OnceChosen,
        ),
        job("pack-paused", Going::Paused, None),
        job("pack-waiting", Going::Waiting(Wait::Limit), Some(130)).data(|sample| {
            sample.pack_mut(HASTURIAN).other_ai = Some(OtherAi {
                id: "chatgpt".into(),
                name: "ChatGPT".into(),
            });
        }),
        job("pack-silent", Going::Waiting(Wait::Silent), Some(4)),
        job("pack-needs", Going::Needs(Need::SignIn), None),
        job("pack-placing", Going::Placing, None),
        // It got through while somebody looked on.
        with("pack-through", HASTURIAN, whole).then(|screen: &mut PackScreen, _, cx| {
            screen.slot.set(Some(px(139.)));
            screen.saw_it_end = true;
            cx.notify();
        }),
        away(
            with("pack-all-restart", HASTURIAN, whole),
            HASTURIAN,
            Seen::AfterRestart,
        ),
        away(
            with("pack-all-language", HASTURIAN, whole),
            HASTURIAN,
            Seen::OnceChosen,
        )
        .data(|sample| sample.pack_mut(HASTURIAN).game = Game::Off),
        more(with("pack-menu", BACKROOMS, unknown)),
        // The window it asks in is busy with this picture.
        with("pack-delete", BACKROOMS, unknown).then(|_: &mut PackScreen, window, cx| {
            let ask = cx.listener(|screen, _: &(), window, cx| screen.ask_to_remove(window, cx));
            window.defer(cx, move |window, cx| ask(&(), window, cx));
        }),
        more(with("pack-all-menu", HASTURIAN, whole)),
        more(job("pack-running-menu", Going::Running, Some(18))),
        with("pack-language", HASTURIAN, |pack| {
            whole(pack);
            pack.languages.others = others();
        })
        .then(|screen: &mut PackScreen, _, cx| screen.open_languages(cx)),
    ]
}
