//! What will come, below the picture: a line that says how far it is, and a cell for each of its parts. It is as high in every
//! state, so that nothing above it moves.

use gpui::{
    AnyElement, App, Context, Div, Hsla, IntoElement, ParentElement, RenderOnce, SharedString,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px, relative,
};
use moru_frame::{Answer, Place, ask_mangchi, closing, hammer, size as size_of, words as common};
use moru_ui::{
    Colors, Icon, Mood, Room, Text, Touch, busy, button, clear, dot, icon, pill, pressable,
    progress, spinner, text,
};

use crate::{
    Open,
    data::{Act, App as TheirApp, File, Found, Mangchi, Put, State, Translation},
    words,
};

/// What differs in a narrow window.
#[derive(Clone, Copy)]
struct Sizes {
    head: f32,
    /// Between the line and the cells: there is the bar, while something is on its way.
    slot: f32,
    cells: f32,
    gap: f32,
    sides: f32,
    ends: f32,
    /// Between the parts of a cell.
    inner: f32,
    note: f32,
    line: f32,
}

impl Sizes {
    fn of(room: Room) -> Self {
        match room.is_compact() {
            true => Self {
                head: 24.,
                slot: 10.,
                cells: 130.,
                gap: 9.,
                sides: 12.,
                ends: 10.,
                inner: 6.,
                note: 11.5,
                line: 12.,
            },
            false => Self {
                head: 28.,
                slot: 12.,
                cells: 154.,
                gap: 12.,
                sides: 16.,
                ends: 13.,
                inner: 9.,
                note: 12.,
                line: 13.,
            },
        }
    }
}

/// `.a-dock`, as wide as what stands on the picture.
fn dock_of(
    head: Div,
    bar: Option<AnyElement>,
    cells: impl IntoIterator<Item = (AnyElement, f32)>,
    room: Room,
    cx: &App,
) -> Div {
    let sizes = Sizes::of(room);
    let cells = cells.into_iter().map(|(cell, share)| {
        let mut place = div().flex_basis(px(0.)).min_w_0().h_full().child(cell);
        place.style().flex_grow = Some(share);
        place
    });
    div().flex_none().w_full().bg(cx.colors().bg).child(
        div()
            .flex()
            .flex_col()
            .w_full()
            .max_w(px(1520.))
            .mx_auto()
            .px(px(room.pick(18., 36., 48.)))
            .pt(px(room.pick(2., 4., 4.)))
            .pb(px(room.pick(14., 24., 24.)))
            .child(
                head.flex()
                    .flex_none()
                    .items_center()
                    .justify_between()
                    .gap(px(12.))
                    .h(px(sizes.head)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_none()
                    .justify_center()
                    .h(px(sizes.slot))
                    .children(bar),
            )
            .child(
                div()
                    .flex()
                    .flex_none()
                    .gap(px(sizes.gap))
                    .h(px(sizes.cells))
                    .children(cells),
            ),
    )
}

pub fn dock(found: &Found, room: Room, cx: &Context<Open>) -> impl IntoElement + use<> {
    let sizes = Sizes::of(room);
    let is_whole = found.translation.is_some() && found.mangchi.is_some();
    // What each takes of the width, `.a-shelf`.
    let (needed, spoken, asked) = match (is_whole, room.is_compact()) {
        (true, false) => (1.24, 0.9, 1.12),
        (true, true) => (1.32, 0.78, 1.18),
        (false, _) => (1.3, 1., 1.),
    };
    let translation = found.translation.as_ref();
    let cells = [
        Some((needs(found, sizes, cx).into_any_element(), needed)),
        translation.map(|translation| {
            let cell = speaks(found, translation, sizes, cx);
            (cell.into_any_element(), spoken)
        }),
        found
            .mangchi
            .map(|mangchi| (hammers(found, mangchi, sizes, cx), asked)),
    ];
    let back = button("back", common::PACKS.say(cx))
        .small()
        .ghost()
        .icon(Icon::ArrowLeft)
        .on_click(Open::goes(Place::Home, cx));
    let head = div().child(line(found, sizes, cx)).child(back);
    let bar = bar(&found.state, cx);
    dock_of(head, bar, cells.into_iter().flatten(), room, cx)
}

/// `.a-dock-head`: what is the matter, and the numbers to it.
fn line(found: &Found, sizes: Sizes, cx: &App) -> Div {
    let p = cx.colors();
    let first = |words: SharedString, color: Hsla| {
        let words = text(words).size(sizes.line).bold().tabular().color(color);
        words.into_any_element()
    };
    let detail = |words: SharedString| {
        let words = text(words).size(sizes.line - 0.5).medium().tabular();
        words.color(p.fg_muted).ellipsis().into_any_element()
    };
    let installs = || first(words::WHAT_INSTALLS.say(cx), p.fg);
    let joined = |parts: Vec<SharedString>| detail(parts.join("  ·  ").into());
    let turning = || spinner(12., p.fg_2, cx).into_any_element();
    let parts = match &found.state {
        _ if found.stays() => {
            // As long as it loads it has no menu.
            let is_loaded = !matches!(found.state, State::Starting(_));
            let leave = is_loaded.then(|| detail(closing::LEAVE_THERE.say(cx)));
            let stays = first(closing::STAYS.say(cx), p.fg);
            [turning(), stays].into_iter().chain(leave).collect()
        }
        State::Before | State::Waiting | State::App(TheirApp::Ready | TheirApp::HasIt) => {
            let what = match found.state {
                State::Waiting => first(words::IN_LINE.say(cx), p.fg),
                _ => installs(),
            };
            // How much an app will get that says nothing about it, nobody knows.
            let whole = match found.state {
                State::App(TheirApp::Ready) => None,
                _ => found.inside.whole_mb,
            };
            let whole = whole.map(|whole| {
                let size = text(size_of(whole)).size(sizes.line).semibold();
                size.tabular().color(p.fg_muted).into_any_element()
            });
            [Some(what), whole].into_iter().flatten().collect()
        }
        State::NoRoom {
            needed_mb, free_mb, ..
        } => vec![
            first(words::NO_ROOM.say(cx), p.danger),
            joined(vec![
                words::needed(*needed_mb, cx),
                words::free(*free_mb, cx),
            ]),
        ],
        State::Getting(far) => vec![
            first(words::getting(far.percent, cx), p.fg),
            detail(far.line(cx)),
        ],
        State::Paused(far) => vec![
            first(words::paused(far.percent, cx), p.warn),
            detail(words::kept(far, cx)),
        ],
        State::NoNetwork(far) => vec![
            first(words::WAITING_FOR_NETWORK.say(cx), p.warn),
            detail(words::kept(far, cx)),
        ],
        State::BadFile { file, .. } => vec![
            first(words::BAD_FILE.say(cx), p.danger),
            text(file.clone())
                .size(sizes.line - 0.5)
                .mono()
                .color(p.fg_muted)
                .ellipsis()
                .into_any_element(),
        ],
        State::Failed { why, .. } => vec![first(why.clone(), p.danger)],
        State::Here | State::Running(_) => {
            let is_on = matches!(found.state, State::Running(_));
            let words = if is_on {
                words::RUNNING
            } else {
                words::INSTALLED
            };
            vec![
                icon(Icon::Check, 14., p.ok).into_any_element(),
                first(words.say(cx), p.ok),
            ]
        }
        State::Starting(far) => {
            let far = far.as_ref().map(|far| detail(far.line(cx)));
            let game = first(words::FOR_THE_GAME.say(cx), p.fg);
            [turning(), game].into_iter().chain(far).collect()
        }
        State::App(TheirApp::Missing) => {
            vec![installs(), turning(), detail(words::FOR_THE_APP.say(cx))]
        }
        State::App(TheirApp::Getting { done, of }) => vec![
            first(words::APP_GETS_IT.say(cx), p.fg),
            detail(format!("{done} / {of}").into()),
        ],
    };
    div()
        .flex()
        .items_center()
        .gap(px(8.))
        .min_w_0()
        .children(parts)
}

/// `.a-dock-prog`
fn bar(state: &State, cx: &App) -> Option<AnyElement> {
    const THICK: f32 = 3.;
    let p = cx.colors();
    let (done, color) = match state {
        State::Getting(far) => (f32::from(far.percent) / 100., p.sage),
        State::Starting(Some(far)) if far.percent > 0 => (f32::from(far.percent) / 100., p.sage),
        State::Paused(far) | State::NoNetwork(far) => (f32::from(far.percent) / 100., p.warn),
        State::BadFile { far, .. } | State::Failed { far, .. } => {
            (f32::from(far.percent) / 100., p.danger)
        }
        State::App(TheirApp::Getting { done, of }) => (*done as f32 / (*of).max(1) as f32, p.sage),
        State::Starting(_) => {
            return Some(busy("starts", p.sage).thick(THICK).into_any_element());
        }
        _ => return None,
    };
    Some(progress(done, color, cx).h(px(THICK)).into_any_element())
}

/// `.a-plate`
fn cell(sizes: Sizes, cx: &App) -> Div {
    let p = cx.colors();
    div()
        .flex()
        .flex_col()
        .size_full()
        .overflow_hidden()
        .gap(px(sizes.inner))
        .px(px(sizes.sides))
        .py(px(sizes.ends))
        .rounded(px(8.))
        .bg(p.surface)
        .border_1()
        .border_color(p.line_soft)
}

/// `.a-plate-head`
fn cell_head(mark: Icon, words: SharedString, sizes: Sizes, cx: &App) -> Div {
    let p = cx.colors();
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_between()
        .gap(px(8.))
        .min_h(px(if sizes.note < 12. { 18. } else { 20. }))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(7.))
                .min_w_0()
                .child(icon(mark, 14., p.cream))
                .child(text(words).size(sizes.note).semibold().color(p.fg_muted)),
        )
}

/// `.a-plate-foot`
fn cell_foot(sizes: Sizes, cx: &App) -> Div {
    let is_small = sizes.note < 12.;
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_between()
        .gap(px(8.))
        .mt_auto()
        .pt(px(if is_small { 6. } else { 9. }))
        .min_h(px(if is_small { 22. } else { 26. }))
        .border_t_1()
        .border_color(cx.colors().line_soft)
}

/// `.o-state-tag`: a few words in the colour of what they say.
fn tag(mark: Option<Icon>, words: SharedString, color: Hsla, sizes: Sizes) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(5.))
        .children(mark.map(|mark| icon(mark, 13., color)))
        .child(small(words, sizes).semibold().color(color))
}

fn small(words: SharedString, sizes: Sizes) -> Text {
    text(words).size(sizes.note).tabular()
}

/// 「✓ 완료」
fn done(sizes: Sizes, cx: &App) -> AnyElement {
    let tag = tag(
        Some(Icon::Check),
        words::DONE.say(cx),
        cx.colors().ok,
        sizes,
    );
    tag.into_any_element()
}

/// The pack itself and what it runs on, each with its size.
fn needs(found: &Found, sizes: Sizes, cx: &Context<Open>) -> Div {
    let p = cx.colors();
    let inside = &found.inside;
    let is_here = matches!(
        found.state,
        State::Here | State::Starting(_) | State::Running(_)
    );
    let size = |megabytes: Option<u32>| match megabytes {
        _ if is_here => done(sizes, cx),
        // It is on the computer already.
        Some(0) => done(sizes, cx),
        Some(megabytes) => {
            let size = small(size_of(megabytes).into(), sizes).semibold();
            size.color(p.fg_2).into_any_element()
        }
        None => small("—".into(), sizes)
            .color(p.fg_faint)
            .into_any_element(),
    };
    let by_app = |words: SharedString, color: Hsla| {
        let words = small(words, sizes).semibold().color(color);
        words.into_any_element()
    };
    let pack = match found.state {
        State::App(TheirApp::Ready) => by_app(words::APP.say(cx), p.fg_2),
        State::App(TheirApp::Missing) => by_app(words::NO_APP.say(cx), p.warn),
        State::App(TheirApp::HasIt) => by_app(words::APP_HAS_IT.say(cx), p.ok),
        State::App(TheirApp::Getting { .. }) => by_app(words::COMING.say(cx), p.ok),
        _ => size(inside.pack_mb),
    };
    // Which one it is can only be chosen before anything has come.
    let versions = found
        .versions
        .as_ref()
        .filter(|_| matches!(found.state, State::Before | State::NoRoom { .. }));
    let versions = versions.map(|versions| {
        let options = versions.iter().map(|version| Version {
            does: Box::new(Open::does(Act::Choose(version.clone()), cx)),
            is_chosen: *version == found.version,
            name: version.clone(),
            is_small: sizes.note < 12.,
        });
        div()
            .flex()
            .flex_none()
            .gap(px(2.))
            .p(px(1.))
            .rounded(px(6.))
            .bg(p.bg_deep)
            .border_1()
            .border_color(p.line_soft)
            .children(options)
    });
    let mods = inside.mods.map(|count| words::mods(count, cx));
    let java = inside.java.map(|java| words::java(java, cx));
    let is_small = sizes.note < 12.;
    let row = |at: usize, name: SharedString, about: Option<SharedString>, right: Div| {
        let (first, last) = (at == 0, at == 2);
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(10.))
            .h(px(match (first || last, is_small) {
                (true, true) => 22.,
                (true, false) => 26.,
                (false, true) => 27.,
                (false, false) => 33.,
            }))
            .when(first, |row| row.pb(px(if is_small { 5. } else { 7. })))
            .when(last, |row| row.pt(px(if is_small { 5. } else { 7. })))
            .when(!first, |row| row.border_t_1().border_color(p.line_soft))
            .child(
                div()
                    .flex()
                    .items_baseline()
                    .gap(px(if is_small { 5. } else { 8. }))
                    .min_w_0()
                    .child(text(name).size(sizes.line).semibold().color(match is_here {
                        true => p.fg_muted,
                        false => p.fg,
                    }))
                    .children(about.map(|about| {
                        let about = text(about).size(sizes.note).tabular();
                        about.color(p.fg_muted).ellipsis()
                    })),
            )
            .child(right.flex().flex_none().items_center().gap(px(8.)))
    };
    let runs_on = Some(inside.runs_on.clone()).filter(|runs_on| !runs_on.is_empty());
    let rows = [
        Some(row(
            0,
            words::PACK.say(cx),
            mods,
            div().children(versions).child(pack),
        )),
        Some(row(
            1,
            words::GAME_AND_LOADER.say(cx),
            runs_on,
            div().child(size(inside.game_mb)),
        )),
        java.map(|java| row(2, java, None, div().child(size(inside.java_mb)))),
    ];
    cell(sizes, cx)
        .child(cell_head(
            Icon::Package,
            words::WHAT_IT_NEEDS.say(cx),
            sizes,
            cx,
        ))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .justify_center()
                .children(rows.into_iter().flatten()),
        )
}

type Does = Box<dyn Fn(&gpui::ClickEvent, &mut Window, &mut App)>;

/// `.o-ver-btn`
#[derive(IntoElement)]
struct Version {
    name: SharedString,
    is_chosen: bool,
    is_small: bool,
    does: Does,
}

impl RenderOnce for Version {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let id = SharedString::from(format!("version-{}", self.name));
        let touch = Touch::on(id.clone(), window, cx);
        let p = cx.colors();
        let (ground, edge, color) = match self.is_chosen {
            true => (p.surface_2, p.line, p.fg),
            false => (clear(), clear(), touch.shade(p.fg_muted, p.fg)),
        };
        pressable(id, self.name.clone(), &touch, cx)
            .aria_selected(self.is_chosen)
            .on_click(self.does)
            .relative()
            .flex()
            .items_center()
            .h(px(if self.is_small { 17. } else { 19. }))
            .px(px(if self.is_small { 5. } else { 7. }))
            .rounded(px(4.))
            .bg(ground)
            .border_1()
            .border_color(edge)
            .child(
                text(self.name)
                    .size(if self.is_small { 10.5 } else { 11. })
                    .semibold()
                    .tabular()
                    .color(color),
            )
            .children(touch.ring(4., cx))
    }
}

/// How the translation stands with the pack.
fn put(found: &Found, put: Put, sizes: Sizes, cx: &Context<Open>) -> Option<AnyElement> {
    let p = cx.colors();
    let is_coming = matches!(
        found.state,
        State::Waiting
            | State::Getting { .. }
            | State::Paused(_)
            | State::NoNetwork(_)
            | State::BadFile { .. }
            | State::Failed { .. }
            | State::App(TheirApp::Getting { .. })
    );
    Some(match put {
        Put::Done => {
            let is_in = words::IS_IN.say(cx);
            tag(Some(Icon::Check), is_in, p.ok, sizes).into_any_element()
        }
        Put::Failed => {
            let again = button("put-again", common::RETRY.say(cx)).small().ghost();
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(4.))
                .child(tag(None, words::NOT_IN.say(cx), p.danger, sizes))
                .child(again.on_click(Open::does(Act::PutTranslation, cx)))
                .into_any_element()
        }
        Put::NotYet if is_coming => {
            tag(None, words::IN_LINE.say(cx), p.fg_subtle, sizes).into_any_element()
        }
        Put::NotYet => return None,
    })
}

/// The translation that was meant: whose it is, whether it works, and what of it goes into the pack.
fn speaks(found: &Found, translation: &Translation, sizes: Sizes, cx: &Context<Open>) -> Div {
    let p = cx.colors();
    let is_small = sizes.note < 12.;
    let by = match translation.is_by_hand {
        true => pill(words::BY_HAND.say(cx), Mood::Good),
        false => pill(words::BY_AI.say(cx), Mood::Plain),
    };
    let name = match &translation.by {
        Some(name) => text(name.clone()).color(p.fg),
        None => text(words::NOBODY.say(cx)).color(p.fg_muted),
    };
    let files = translation.files.iter().map(|file| {
        let mark = match file {
            File::ResourcePack => Icon::Layers,
            File::Overrides => Icon::Archive,
        };
        div()
            .flex()
            .items_center()
            .gap(px(5.))
            .h(px(if is_small { 22. } else { 24. }))
            .px(px(if is_small { 7. } else { 9. }))
            .rounded(px(6.))
            .bg(p.bg_deep)
            .border_1()
            .border_color(p.line_soft)
            .child(icon(mark, 12., p.fg_muted))
            .child(
                text(words::file(*file).say(cx))
                    .size(if is_small { 11. } else { 11.5 })
                    .semibold()
                    .color(p.fg_2),
            )
    });
    let works = match translation.works {
        Some((percent, count)) => {
            let color = if percent < 60 { p.warn } else { p.ok };
            div()
                .flex()
                .items_center()
                .gap(px(5.))
                .min_w_0()
                .child(dot(color))
                .child(
                    small(words::works(percent, cx), sizes)
                        .semibold()
                        .color(color),
                )
                .child(
                    small(words::reviews(count, cx), sizes)
                        .medium()
                        .color(p.fg_muted),
                )
        }
        None => div()
            .flex()
            .items_center()
            .gap(px(5.))
            .child(dot(p.ok))
            .child(
                small(words::BY_ITSELF.say(cx), sizes)
                    .semibold()
                    .color(p.ok),
            ),
    };
    // Side by side they do not fit into the smallest window.
    let foot = cell_foot(sizes, cx)
        .flex_wrap()
        .gap_y(px(2.))
        .child(works)
        .children(put(found, translation.put, sizes, cx));
    cell(sizes, cx)
        .child(cell_head(Icon::Languages, words::TRANSLATION.say(cx), sizes, cx).child(by))
        .child(
            div()
                .flex()
                .items_baseline()
                .gap(px(8.))
                .min_w_0()
                .child(
                    name.size(if is_small { 14. } else { 16. })
                        .bold()
                        .tracking(-0.01)
                        .ellipsis(),
                )
                .children(translation.made_for.as_ref().map(|version| {
                    small(words::made_for(version, cx), sizes)
                        .semibold()
                        .color(p.warn)
                })),
        )
        .when(!translation.files.is_empty(), |cell| {
            cell.child(div().flex().flex_wrap().gap(px(6.)).children(files))
        })
        .child(foot)
}

/// Whether the mod goes in: asked as everywhere, and once that is decided only said.
fn hammers(found: &Found, mangchi: Mangchi, sizes: Sizes, cx: &Context<Open>) -> AnyElement {
    let answer = mangchi.answer;
    let is_open = matches!(
        found.state,
        State::Before | State::NoRoom { .. } | State::App(_)
    ) && !matches!(found.state, State::App(TheirApp::Getting { .. }));
    if mangchi.asks && is_open {
        let say = cx.listener(|open: &mut Open, answer: &Answer, _, cx| {
            open.act(Act::Mangchi(*answer), cx)
        });
        return ask_mangchi(answer, None, move |answer, window, cx| {
            say(&answer, window, cx)
        })
        .cell()
        .into_any_element();
    }
    let p = cx.colors();
    let words = if answer.put {
        words::PUT
    } else {
        words::LEFT_OUT
    };
    let turned = Answer {
        put: !answer.put,
        always: false,
    };
    let is_here = matches!(
        found.state,
        State::Here | State::Starting(_) | State::Running(_)
    );
    let stands = answer.put.then(|| {
        let stands = if is_here { Put::Done } else { Put::NotYet };
        put(found, stands, sizes, cx)
    });
    let can_change = !matches!(found.state, State::Starting { .. } | State::Running(_));
    cell(sizes, cx)
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(9.))
                .child(hammer(answer.put, 24., cx))
                .child(
                    div()
                        .flex()
                        .flex_1()
                        .items_baseline()
                        .gap(px(5.))
                        .child(text(words::MANGCHI.say(cx)).size(sizes.line).bold())
                        .child(text("·").size(sizes.line).color(p.fg_faint))
                        .child(text(words.say(cx)).size(sizes.line).bold()),
                )
                .when(can_change, |row| {
                    let change = button("change-mangchi", words::CHANGE.say(cx)).small();
                    row.child(change.on_click(Open::does(Act::Mangchi(turned), cx)))
                }),
        )
        .children(
            stands
                .flatten()
                .map(|stands| cell_foot(sizes, cx).child(stands)),
        )
        .into_any_element()
}

/// Where the name will stand and what is to be done with the pack.
pub fn faint_name(room: Room, cx: &App) -> Vec<AnyElement> {
    let p = cx.colors();
    let bar = |width: f32, height: f32, radius: f32, color: Hsla| {
        div()
            .w(px(width))
            .h(px(height))
            .rounded(px(radius))
            .bg(color)
    };
    let side = room.pick(44., 56., 64.);
    let name = div()
        .flex()
        .items_center()
        .gap(px(room.pick(12., 16., 16.)))
        .child(
            bar(side, side, room.pick(9., 12., 12.), p.surface)
                .border_1()
                .border_color(p.line_soft),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(room.pick(8., 11., 13.)))
                .child(bar(
                    room.pick(250., 296., 330.),
                    room.pick(21., 28., 32.),
                    6.,
                    p.surface_2,
                ))
                .child(bar(room.pick(150., 176., 190.), 13., 5., p.surface)),
        );
    let button = |width: f32, share: f32| {
        bar(width, 44., 8., p.surface)
            .border_1()
            .border_color(p.line_soft)
            .opacity(share)
    };
    let buttons = div()
        .flex()
        .gap(px(10.))
        .child(button(146., 1.))
        .child(button(118., 0.62));
    vec![name.into_any_element(), buttons.into_any_element()]
}

/// What will come, before anybody knows what that is.
pub fn faint_dock(room: Room, cx: &Context<Open>) -> impl IntoElement + use<> {
    let sizes = Sizes::of(room);
    let p = cx.colors();
    let bar = |share: f32, height: f32, color: Hsla| {
        div()
            .w(relative(share))
            .h(px(height))
            .rounded(px(5.))
            .bg(color)
    };
    let cell = |lines: Vec<Div>| {
        cell(sizes, cx)
            .gap(px(sizes.inner + 5.))
            .children(lines)
            .into_any_element()
    };
    let first = cell(vec![
        bar(0.17, 11., p.surface_2),
        div().h(px(6.)),
        bar(0.76, 12., p.surface_2),
        bar(0.64, 12., p.surface_2),
        bar(0.41, 12., p.surface_2),
    ]);
    let second = cell(vec![
        bar(0.19, 11., p.surface_2),
        bar(0.26, 17., p.surface_2),
    ]);
    let head = div()
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(spinner(12., p.fg_muted, cx))
                .child(
                    text(words::LOOKING.say(cx))
                        .size(sizes.line)
                        .medium()
                        .color(p.fg_muted),
                ),
        )
        .child(
            button("back", common::PACKS.say(cx))
                .small()
                .ghost()
                .icon(Icon::ArrowLeft)
                .on_click(Open::goes(Place::Home, cx)),
        );
    dock_of(head, None, [(first, 1.3), (second, 1.)], room, cx)
}
