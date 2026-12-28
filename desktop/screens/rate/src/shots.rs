//! The states of a count, on a page by itself.

use gpui::{
    AnyView, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    ScrollHandle, WeakEntity, Window,
};
use moru_frame::{
    Desk, Place, Seen, Shell, Tab,
    shots::{Shot, shot},
};
use moru_ui::page;

use crate::{
    Rates,
    data::{Count, Kind, Line, Lines, Now, Part, Price, Purpose, Stands, UnderWay},
    sample::{IN_JAPANESE, PROMINENCE, Sample},
};

/// What it stands on.
pub struct Stand {
    rates: Entity<Rates>,
    scroll: ScrollHandle,
}

impl Render for Stand {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        page("rate", &self.scroll).child(self.rates.clone())
    }
}

pub fn open(
    sample: Sample,
    _: &Place,
    shell: WeakEntity<Shell>,
    window: &mut Window,
    cx: &mut App,
) -> AnyView {
    let desk = cx.new(|_| Desk::new(Box::new(sample) as _));
    let rates = cx.new(|cx| Rates::new(desk, shell, PROMINENCE.into(), window, cx));
    let scroll = ScrollHandle::new();
    rates.update(cx, |rates, _| rates.scrolls_with(&scroll));
    cx.new(|_| Stand { rates, scroll }).into()
}

fn state(name: &'static str) -> Shot<Sample> {
    shot(name, Place::Pack(PROMINENCE.into(), Tab::Translation))
}

fn then(
    shot: Shot<Sample>,
    act: impl Fn(&mut Rates, &mut Window, &mut Context<Rates>) + 'static,
) -> Shot<Sample> {
    shot.then(move |stand: &mut Stand, window, cx| {
        stand.rates.update(cx, |rates, cx| act(rates, window, cx))
    })
}

fn named(rates: &Rates, name: &str) -> Part {
    let parts = rates.rate.iter().flat_map(|rate| &rate.parts);
    let mut parts = parts.filter(|part| part.name == name);
    parts.next().expect("it is in there").clone()
}

/// Picks the mods of these names.
pub fn pick(rates: &mut Rates, names: &[&str], cx: &mut Context<Rates>) {
    for name in names {
        let part = named(rates, name);
        rates.pick(&part.of, cx);
    }
}

/// Has the lines of the mod of this name on the page.
pub fn open_lines(rates: &mut Rates, name: &str, cx: &mut Context<Rates>) {
    let part = named(rates, name);
    rates.open(&part, cx);
}

fn picked(name: &'static str) -> Shot<Sample> {
    then(state(name), |rates, _, cx| {
        pick(rates, &["Simply Swords", "Applied Energistics 2"], cx);
    })
}

/// Those that are still to translate.
fn lines(name: &'static str) -> Shot<Sample> {
    then(state(name), |rates, _, cx| {
        open_lines(rates, "Simply Swords", cx);
    })
}

/// These and those that can be read already.
fn all_lines(name: &'static str) -> Shot<Sample> {
    then(lines(name), |rates, _, cx| rates.show_only_left(false, cx))
}

fn under_way(name: &'static str, by_mod: Option<Seen>, recounts: bool) -> Shot<Sample> {
    state(name).data(move |sample| sample.now = Now::Translating(UnderWay { by_mod, recounts }))
}

fn kind(name: &'static str, purpose: Purpose) -> Shot<Sample> {
    then(state(name), move |rates, window, cx| {
        let rate = rates.rate.clone().expect("it was counted");
        let rates = cx.entity();
        // It asks the window around it, which is busy with this picture.
        window.defer(cx, move |window, cx| {
            let kind = rate.kinds.iter().find(|kind| kind.purpose == purpose);
            let kind = kind.expect("there is one");
            rates.update(cx, |rates, cx| {
                rates.show_kind(kind, &rate.languages, Now::Nothing, window, cx);
            });
        });
    })
}

/// As many of these lines as a large mod has.
fn many(sample: &mut Sample) {
    if let Lines::Here(few) = &sample.lines {
        let all: Vec<Line> = few.iter().cycle().take(2_703).cloned().collect();
        sample.lines = Lines::Here(all.into());
    }
}

pub fn all() -> Vec<Shot<Sample>> {
    vec![
        state("rate"),
        state("rate-code").data(|sample| {
            sample.rate_mut().kinds.push(Kind {
                purpose: Purpose::Code,
                count: Count { done: 0, all: 3873 },
                example: Some("Up to 8 RF".into()),
            });
        }),
        state("rate-done").data(|sample| {
            sample.finish();
        }),
        state("rate-needs-mangchi").data(|sample| {
            sample.finish();
            sample.rate_mut().needs_mangchi = 675;
        }),
        state("rate-long").data(|sample| {
            let part = &mut sample.rate_mut().parts[0];
            part.name =
                "[1.20.1] Moog's Ocean Structures and everything that swims around them (Fabric & Forge)"
                    .into();
            part.example = Some(
                "While a Galethorn stands in the ground, every swing of yours sends a gust to all who come near it."
                    .into(),
            );
        }),
        state("rate-in-japanese").data(|sample| *sample = Sample::of(IN_JAPANESE)),
        state("rate-changing").data(|sample| sample.now = Now::Changing),
        under_way("rate-under-way", None, false),
        under_way("rate-by-mod", Some(Seen::AtOnce), true),
        under_way("rate-by-mod-closed", Some(Seen::WhenPlayed), true),
        under_way("rate-by-mod-restart", Some(Seen::AfterRestart), true),
        under_way("rate-by-mod-language", Some(Seen::OnceChosen), true),
        under_way("rate-by-mod-starting", Some(Seen::Unknown), true),
        picked("rate-picked"),
        picked("rate-picked-counting").data(|sample| sample.price = Price::Counting),
        picked("rate-picked-unknown").data(|sample| sample.price = Price::Unknown),
        kind("rate-kind", Purpose::Quests),
        lines("rate-lines"),
        all_lines("rate-lines-all"),
        all_lines("rate-lines-many").data(many),
        then(all_lines("rate-lines-last").data(many), |rates, _, cx| rates.turn_to(54, cx)),
        then(all_lines("rate-lines-found"), |rates, _, cx| {
            rates.search.update(cx, |field, cx| field.set_words("storm", cx));
        }),
        then(lines("rate-lines-none"), |rates, _, cx| {
            rates.search.update(cx, |field, cx| field.set_words("nothing like it", cx));
        }),
        all_lines("rate-lines-offered").data(|sample| {
            if let Lines::Here(lines) = &sample.lines {
                let mut lines = lines.to_vec();
                for line in &mut lines[3..9] {
                    line.stands = Stands::Offered;
                }
                // A page somebody has translated as a whole.
                lines[0].translation = None;
                sample.lines = Lines::Here(lines.into());
            }
        }),
        lines("rate-lines-looking").data(|sample| sample.lines = Lines::Looking),
        lines("rate-lines-failed").data(|sample| sample.lines = Lines::Failed),
        lines("rate-lines-under-way").data(|sample| {
            sample.now = Now::Translating(UnderWay {
                by_mod: Some(Seen::AtOnce),
                recounts: true,
            });
        }),
    ]
}
