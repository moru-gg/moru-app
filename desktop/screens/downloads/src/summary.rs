//! The one that is looked at: how long it will still take, how far it is, and what can be done about it.

use gpui::{AnyElement, App, Div, Hsla, IntoElement, ParentElement, SharedString, Styled, div, px};
use moru_frame::{
    Closing, Now,
    closing::{self, by_force, closes},
    offer_mangchi, speed, words as common,
};
use moru_ui::{Colors, Icon, Type, button, icon, icon_button, picture, progress, text};

use crate::{
    Cx, Fit, ask, by_hand,
    data::{Act, Download, State, What},
    words,
};

impl Fit {
    /// How far a bar is below the title.
    fn below_title(self) -> f32 {
        self.pick(8., 6., 2.)
    }

    /// How far the buttons are below everything else.
    fn above_buttons(self) -> f32 {
        self.pick(15., 10., 6.)
    }
}

/// What it moves in: paler while it stands still, and as a warning where it can't go on.
pub fn color(download: &Download, cx: &App) -> Hsla {
    let p = cx.colors();
    match download.state {
        State::Paused => p.cream,
        State::Offline { .. } | State::NoRoom { .. } => p.warn,
        State::Active if download.far.now.is_some_and(Now::is_waiting) => p.warn,
        _ => p.sage,
    }
}

pub fn summary(
    download: &Download,
    opened: &[(SharedString, SharedString)],
    fit: Fit,
    cx: &mut Cx,
) -> Div {
    let style = match download.state {
        State::ByHand(_) if fit.is_compact => Type::of(23., 700, 31.),
        State::ByHand(_) => Type::of(25., 700, 34.),
        _ => fit.pick(
            Type::of(29., 700, 36.),
            Type::of(25., 700, 32.),
            Type::of(23., 700, 29.),
        ),
    };
    let style = Type {
        tracking: -0.035,
        tabular: true,
        ..style
    };
    let title = text(words::title(download, cx)).style(style).balanced();
    let title = title.color(cx.colors().fg);
    let ends = fit.pick((18., 16.), (12., 12.), (10., 10.));
    let summary = div()
        .flex()
        .flex_col()
        .flex_none()
        .px(px(20.))
        .pt(px(ends.0))
        .pb(px(ends.1))
        .child(name(download, cx))
        .child(div().mt(px(fit.pick(15., 10., 6.))).child(title));
    match &download.state {
        State::ByHand(files) => summary.children(by_hand::parts(download, files, opened, fit, cx)),
        State::Waiting => summary.children(queued(download, fit, cx)),
        State::NoRoom {
            needed_mb,
            free_mb,
            disk,
            cache_mb,
        } => {
            let short = words::too_small(disk, *free_mb, *needed_mb, cx);
            summary.children(no_room(download, short, *cache_mb, fit, cx))
        }
        State::BadFile { .. } | State::Failed { .. } => summary.children(failed(download, fit, cx)),
        State::Done => summary.children(done(download, cx)),
        State::Active | State::Paused | State::Offline { .. } => {
            summary.children(under_way(download, fit, cx))
        }
    }
}

/// Which one it is.
fn name(download: &Download, cx: &App) -> Div {
    let p = cx.colors();
    let mark = match download.what {
        What::Java => Icon::Coffee,
        What::Pack | What::Music => Icon::Package,
    };
    let art = match &download.icon {
        Some(art) => picture(art.clone())
            .round(6.)
            .size_full()
            .into_any_element(),
        None => icon(mark, 18., p.fg_muted).into_any_element(),
    };
    let name = text(download.name.clone()).style(Type::of(16., 620, 22.));
    let version = text(download.version.clone()).style(Type::SMALL).medium();
    div()
        .flex()
        .items_center()
        .gap(px(10.))
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(28.))
                .child(art),
        )
        .child(div().min_w_0().child(name.ellipsis().color(p.fg)))
        .child(div().flex_none().child(version.tabular().color(p.fg_muted)))
}

/// A paragraph of what there is to know.
pub fn says(words: SharedString, cx: &App) -> AnyElement {
    let words = text(words).style(Type::BODY).tabular().wrap();
    div()
        .mt(px(8.))
        .child(words.color(cx.colors().fg_2))
        .into_any_element()
}

/// What can be done about it: at the right what most will want.
pub fn buttons(
    left: impl IntoIterator<Item = AnyElement>,
    right: impl IntoElement,
    above: f32,
) -> AnyElement {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(10.))
        .mt(px(above))
        .child(div().flex().items_center().gap(px(8.)).children(left))
        .child(right)
        .into_any_element()
}

fn give_up(download: &Download, cx: &mut Cx) -> AnyElement {
    let one = download.clone();
    icon_button("give-up", Icon::X, words::STOP.say(cx))
        .on_click(cx.listener(move |drawer, _, window, cx| drawer.ask_to_stop(&one, window, cx)))
        .into_any_element()
}

fn detail(fit: Fit, cx: &mut Cx) -> AnyElement {
    let (words, mark) = match fit.is_unfolded {
        true => (common::LESS, Icon::ChevronUp),
        false => (common::DETAILS, Icon::ChevronDown),
    };
    button("detail", words.say(cx))
        .link()
        .after(mark)
        .on(fit.is_unfolded)
        .on_click(ask(Act::Detail(!fit.is_unfolded), cx))
        .into_any_element()
}

fn under_way(download: &Download, fit: Fit, cx: &mut Cx) -> Vec<AnyElement> {
    let far = &download.far;
    let id = download.id.clone();
    let mut parts = Vec::new();
    match far.since {
        // A game that loads can only be compared with the last time.
        Some((_, last)) => {
            parts.extend(last.map(|last| says(words::last_time(last, cx), cx)));
        }
        None => {
            if far.megabytes.is_some() || !download.is_start() {
                parts.push(meter(download, fit, cx));
            }
            parts.extend(measured(download, fit, cx));
            parts.extend(words::at(download, cx).map(|at| file(at, cx)));
        }
    }
    let p = cx.colors();
    let small = |words: SharedString, size: f32, weight: u16| {
        let words = text(words).style(Type::of(size, weight, 22.));
        words.tabular().wrap()
    };
    if let Some(why) = words::why_it_waits(download, cx) {
        let why = small(why, 14., 400).color(p.warn);
        parts.push(div().mt(px(8.)).child(why).into_any_element());
    }
    // Before its list is there nobody knows much more than that it has begun.
    if far.now == Some(Now::Pack) && download.state == State::Active {
        let since = small(words::since(download.seconds, cx), 13., 500);
        parts.push(since.color(p.fg_muted).into_any_element());
    }
    if download.stays() {
        parts.push(says(closing::STAYS.say(cx), cx));
    }
    let detail = detail(fit, cx);
    let above = fit.above_buttons();
    parts.push(match download.state {
        State::Paused => {
            let resume = fit
                .button(button("resume", words::RESUME.say(cx)))
                .primary()
                .icon(Icon::Play)
                .on_click(ask(Act::Resume(id), cx));
            buttons([detail, give_up(download, cx)], resume, above)
        }
        _ if download.is_start() => {
            let stop = match download.closing {
                Some(Closing::Asked) => closes(cx),
                Some(Closing::Stays) => {
                    by_force(cx).on_click(cx.listener(move |drawer, _, window, cx| {
                        drawer.ask_to_force(id.clone(), window, cx)
                    }))
                }
                None => {
                    button("stop-start", common::CANCEL.say(cx)).on_click(ask(Act::Cancel(id), cx))
                }
            };
            buttons([fit.button(stop).into_any_element()], detail, above)
        }
        _ => {
            // Halfway through putting a loader together there is nothing to keep of it.
            let pause = (!matches!(far.now, Some(Now::Building(..)))).then(|| {
                fit.button(button("pause", words::PAUSE.say(cx)))
                    .icon(Icon::Pause)
                    .on_click(ask(Act::Pause(id), cx))
                    .into_any_element()
            });
            let left = pause.into_iter().chain([give_up(download, cx)]);
            buttons(left, detail, above)
        }
    });
    parts
}

/// How far it is, as a bar and in percent.
fn meter(download: &Download, fit: Fit, cx: &App) -> AnyElement {
    let percent = download.far.percent;
    let bar = progress(f32::from(percent) / 100., color(download, cx), cx).h(px(9.));
    let percent = text(format!("{percent}%")).style(Type::of(15., 650, 22.));
    div()
        .flex()
        .items_center()
        .gap(px(13.))
        .mt(px(fit.below_title()))
        .child(div().flex_1().child(bar))
        .child(percent.tabular().color(cx.colors().fg))
        .into_any_element()
}

/// How much of all there is to get is here, and how fast the rest comes.
fn measured(download: &Download, fit: Fit, cx: &App) -> Option<AnyElement> {
    let have = words::megabytes(download.far.megabytes?, cx);
    // What stands still comes at no speed.
    let comes = speed(download.far.speed.unwrap_or_default(), cx);
    let (above, below) = fit.pick((4., 10.), (4., 5.), (0., 4.));
    let color = cx.colors().fg_2;
    let said = |words: SharedString, weight: u16| {
        let words = text(words).style(Type::of(14., weight, 22.));
        words.tabular().color(color)
    };
    let row = div().flex().items_center().justify_between().gap(px(16.));
    let row = row.mt(px(above)).mb(px(below));
    Some(
        row.child(said(have, 530))
            .child(said(comes, 400))
            .into_any_element(),
    )
}

/// The file that comes at the moment, or what else is done.
fn file(name: SharedString, cx: &App) -> AnyElement {
    let p = cx.colors();
    let name = text(name).style(Type::of(14., 400, 22.)).tabular();
    let name = name.ellipsis();
    div()
        .flex()
        .items_center()
        .gap(px(8.))
        .child(icon(Icon::Download, 15., p.fg_muted))
        .child(div().flex_1().min_w_0().child(name.color(p.fg_2)))
        .into_any_element()
}

fn queued(download: &Download, fit: Fit, cx: &mut Cx) -> Vec<AnyElement> {
    let id = download.id.clone();
    let size = download.far.megabytes.map(|(_, of)| words::whole(of, cx));
    let mut parts: Vec<_> = size.into_iter().map(|size| says(size, cx)).collect();
    parts.push(says(words::AFTER_OTHERS.say(cx), cx));
    let stop = fit
        .button(button("give-up", words::STOP.say(cx)))
        .ghost()
        .on_click(ask(Act::Cancel(id.clone()), cx));
    let first = fit
        .button(button("first", words::FIRST.say(cx)))
        .primary()
        .icon(Icon::ArrowRight)
        .on_click(ask(Act::First(id), cx));
    let left = [stop.into_any_element()];
    parts.push(buttons(left, first, fit.above_buttons()));
    parts
}

fn no_room(
    download: &Download,
    short: SharedString,
    cache_mb: Option<u32>,
    fit: Fit,
    cx: &mut Cx,
) -> Vec<AnyElement> {
    let done = f32::from(download.far.percent) / 100.;
    let bar = progress(done, color(download, cx), cx).h(px(7.));
    let bar = div().mt(px(fit.below_title())).child(bar);
    let mut parts = vec![bar.into_any_element(), says(short, cx)];
    let one = download.clone();
    let stop = fit
        .button(button("give-up", words::STOP.say(cx)))
        .ghost()
        .on_click(cx.listener(move |drawer, _, window, cx| drawer.ask_to_stop(&one, window, cx)));
    let folder = fit
        .button(button("folder", words::OTHER_FOLDER.say(cx)))
        .primary()
        .icon(Icon::Folder)
        .on_click(cx.listener(|drawer, _, window, cx| drawer.pick_folder(window, cx)));
    let above = fit.above_buttons();
    match cache_mb {
        Some(cache) => {
            let empty = fit
                .button(button("cache", words::empty_cache(cache, cx)))
                .on_click(ask(Act::EmptyCache, cx));
            parts.extend([
                says(common::ONLY_UNUSED.say(cx), cx),
                buttons([empty.into_any_element()], folder, above),
                buttons([], stop, 6.),
            ]);
        }
        None => parts.push(buttons([stop.into_any_element()], folder, above)),
    }
    parts
}

fn failed(download: &Download, fit: Fit, cx: &mut Cx) -> Vec<AnyElement> {
    let why = says(words::why(&download.state, cx), cx);
    let again = fit
        .button(button("again", common::RETRY.say(cx)))
        .primary()
        .icon(Icon::Refresh)
        .on_click(ask(Act::Retry(download.id.clone()), cx));
    let left = [give_up(download, cx)];
    vec![why, buttons(left, again, fit.above_buttons())]
}

fn done(download: &Download, cx: &mut Cx) -> Vec<AnyElement> {
    let id = download.id.clone();
    let play = button("play", common::PLAY.say(cx))
        .primary()
        .icon(Icon::Play)
        .wide()
        .on_click(ask(Act::Play(id.clone()), cx));
    let play = div().mt(px(18.)).child(play).into_any_element();
    let offer = download.mangchi.clone().map(|offer| {
        let drawer = cx.entity();
        let offer = offer_mangchi(offer, move |put, _, cx| {
            let answer = Act::Mangchi(id.clone(), put);
            drawer.update(cx, |drawer, cx| drawer.act(answer, cx));
        });
        div().mt(px(12.)).child(offer).into_any_element()
    });
    let took = says(words::took(download, cx), cx);
    [took, play].into_iter().chain(offer).collect()
}
