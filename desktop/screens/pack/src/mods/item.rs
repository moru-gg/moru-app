//! One mod, shader, resource pack or data pack in the list, and the question before one is changed that the pack or other
//! mods rely on.

use gpui::{
    AnyElement, App, ClickEvent, Context, Div, Edges, Entity, InteractiveElement, IntoElement,
    ParentElement, Pixels, SharedString, Styled, Window, div, prelude::FluentBuilder, px,
};
use moru_frame::{hammer, words as common};
use moru_ui::{
    Button, Colors, Icon, Mood, Type, button, checkbox, come_into_sight, grouped, icon,
    icon_button, page_button, picture, progress, text, toggle,
};

use super::{Asked, Mods, words};
use crate::{
    data::{Act, Content, Kind, Languages, Speech},
    words::{OFF, ON, backed_up_so_far, translated},
};

/// How large the picture of one is.
const SIDE: f32 = 25.;

/// How wide the place beside a newer version is, for what there is to say of how a mod speaks.
const SPEECH: f32 = 104.;

/// How high the question below one is when nothing in it needs another line.
pub const QUESTION: Pixels = px(58.);

/// How high a row is. In a wide window two stand beside each other, and closer to those above and below.
pub fn height(is_close: bool) -> Pixels {
    px(if is_close { 42. } else { 54. })
}

/// How the row stands in the list.
#[derive(Clone, Copy, Debug)]
pub struct At {
    pub kind: Kind,
    pub is_close: bool,
    pub is_first: bool,
    pub is_last: bool,
    /// On which sides nothing of the list stands beside it.
    pub edges: Edges<bool>,
    pub chosen: bool,
    /// The pack's maker has settled on it: a newer version is only marked, and changing it is asked about.
    pub fixed: bool,
    pub asked: Option<Asked>,
    /// Whether moru can have it translated alone.
    pub can_translate: bool,
    /// So many megabytes of the worlds are backed up, of so many, before it goes.
    pub backed_up: Option<(u32, u32)>,
}

/// The picture of a mod, or a box where it has none.
pub fn emblem(art: Option<&SharedString>, cx: &App) -> AnyElement {
    match art {
        Some(art) => picture(art.clone())
            .round(4.)
            .size(px(SIDE))
            .flex_none()
            .into_any_element(),
        None => icon(Icon::Package, SIDE, cx.colors().fg).into_any_element(),
    }
}

/// `.mod-entry`
pub fn row(
    mods: &Entity<Mods>,
    content: &Content,
    at: At,
    languages: &Languages,
    window: &Window,
    cx: &App,
) -> AnyElement {
    let p = cx.colors();
    let over = p.surface_2;
    let row = div()
        .id(content.id.clone())
        .flex()
        .items_center()
        .gap(px(12.))
        .h(height(at.is_close))
        .px(px(13.))
        .when(!at.edges.bottom, |row| {
            row.border_b_1().border_color(p.line_soft)
        });
    if let Some(far) = at.backed_up {
        let row = row.children(backing_up(mods, content, far, window, cx));
        return row.into_any_element();
    }
    // Those that can't be chosen or removed leave the place for it, so that all names and switches stand below each other.
    let choice = (at.kind == Kind::Mods).then(|| match content.by_moru {
        true => div().flex_none().size(px(16.)).into_any_element(),
        false => choice(mods, content, at.chosen).into_any_element(),
    });
    let emblem = match content.by_moru {
        true => hammer(content.enabled, SIDE, cx).into_any_element(),
        false => emblem(content.icon.as_ref(), cx),
    };
    // As round as the corner of the list it lies in.
    let round = |is_corner: bool| if is_corner { px(7.) } else { px(0.) };
    let edges = at.edges;
    row.when(at.is_close, |row| {
        row.rounded_tl(round(edges.top && edges.left))
            .rounded_tr(round(edges.top && edges.right))
            .rounded_bl(round(edges.bottom && edges.left))
            .rounded_br(round(edges.bottom && edges.right))
            .hover(move |row| row.bg(over))
    })
    .children(choice)
    .child(emblem)
    .child(about(content, at, cx))
    .children(actions(mods, content, at, languages, window, cx))
    .into_any_element()
}

fn choice(mods: &Entity<Mods>, content: &Content, chosen: bool) -> impl IntoElement + use<> {
    let (view, id) = (mods.clone(), content.id.clone());
    checkbox("choose", content.name.clone(), chosen)
        .bold()
        .on_click(move |_, _, cx| view.update(cx, |mods, cx| mods.choose(&id, cx)))
}

/// 「mcrobertx22 / 8,856KB」, and what else there is to know of it.
fn facts(content: &Content, cx: &App) -> String {
    let size = format!("{}KB", grouped(content.size_kb.into()));
    let differs = content.pack_version.as_ref();
    let facts = [
        Some(content.author.say(cx)),
        Some(size.into()),
        content.note.as_ref().map(|note| note.say(cx)),
        differs.map(|pack| words::differs(pack, cx)),
        content.by_moru.then(|| words::BY_MORU.say(cx)),
    ];
    let facts = facts.into_iter().flatten().filter(|fact| !fact.is_empty());
    facts.collect::<Vec<_>>().join(" / ")
}

fn about(content: &Content, at: At, cx: &App) -> Div {
    let p = cx.colors();
    let (line, below) = if at.is_close { (20., 17.) } else { (22., 18.) };
    let name = text(content.name.clone()).style(Type::of(15., 600, line));
    // On one line with the name, whose letters are larger.
    let version = text(content.version.clone()).style(Type::of(13., 500, line - 2.));
    let facts = text(facts(content, cx)).style(Type::of(13., 500, below));
    let facts = match &content.problem {
        Some(problem) => facts.span(format!(" / {}", problem.say(cx)), None, Some(p.danger)),
        None => facts,
    };
    div()
        .flex_1()
        .min_w_0()
        .child(
            div()
                .flex()
                .gap(px(4.))
                .child(div().min_w_0().child(name.ellipsis().color(p.fg)))
                .child(
                    div()
                        .min_w_0()
                        .mt(px(2.))
                        .child(version.tabular().ellipsis().color(p.fg_muted)),
                ),
        )
        .child(facts.tabular().ellipsis().color(p.fg_muted))
}

/// What is said and done at its end.
fn actions(
    mods: &Entity<Mods>,
    content: &Content,
    at: At,
    languages: &Languages,
    window: &Window,
    cx: &App,
) -> impl Iterator<Item = AnyElement> {
    let on = |act: fn(&mut Mods, &SharedString, &mut Window, &mut Context<Mods>)| {
        let (view, id) = (mods.clone(), content.id.clone());
        move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
            view.update(cx, |mods, cx| act(mods, &id, window, cx))
        }
    };
    let to_pack = content.pack_version.is_some().then(|| {
        page_button(button("back-to-pack", common::UNDO.say(cx)), window)
            .icon(Icon::Undo)
            .on_click(on(|mods, id, _, cx| {
                mods.act(Act::BackToPack(id.clone()), cx)
            }))
            .into_any_element()
    });
    let update = content.update.as_ref().map(|to| match at.fixed {
        true => page_button(button("newer", words::newer_version(to, cx)), window)
            .ghost()
            .on(at.asked == Some(Asked::Update))
            .on_click(on(|mods, id, _, cx| mods.ask_to_update(id.clone(), cx))),
        false => page_button(button("update", words::update_to(to, cx)), window)
            .on_click(on(|mods, id, _, cx| mods.act(Act::Update(id.clone()), cx))),
    });
    let small = |words: SharedString| {
        let words = text(words).style(Type::of(13., 500, 18.)).tabular();
        let words = words.color(cx.colors().fg_muted);
        div().flex_none().child(words).into_any_element()
    };
    let speech = content.speech.and_then(|speech| match speech {
        Speech::Translated(percent) => Some(small(translated(percent, languages, cx))),
        Speech::Untranslated if at.can_translate && at.kind == Kind::Mods => Some(
            page_button(button("translate", words::TRANSLATE_ONE.say(cx)), window)
                .icon(Icon::Languages)
                .on_click(on(|mods, id, window, cx| {
                    mods.translate(id.clone(), window, cx)
                }))
                .into_any_element(),
        ),
        Speech::Untranslated => Some(small(words::UNTRANSLATED.say(cx))),
        Speech::Wordless => None,
    });
    let order = (at.kind == Kind::ResourcePacks).then(|| {
        let up = icon_button("up", Icon::ArrowUp, words::UP.say(cx));
        let down = icon_button("down", Icon::ArrowDown, words::DOWN.say(cx));
        let up = up.disabled(at.is_first).on_click(on(|mods, id, _, cx| {
            mods.act(Act::Move(id.clone(), true), cx)
        }));
        let down = down.disabled(at.is_last).on_click(on(|mods, id, _, cx| {
            mods.act(Act::Move(id.clone(), false), cx)
        }));
        div()
            .flex()
            .flex_none()
            .child(up)
            .child(down)
            .into_any_element()
    });
    let turn = match content.enabled {
        true => on(|mods, id, window, cx| mods.turn(id, false, window, cx)),
        false => on(|mods, id, window, cx| mods.turn(id, true, window, cx)),
    };
    let says = if content.enabled { ON } else { OFF };
    let turns = toggle("on", words::IN_USE.say(cx), content.enabled)
        .says(says.say(cx))
        .on_click(turn);
    let remove = match content.by_moru {
        true => div().flex_none().size(px(32.)).into_any_element(),
        false => icon_button("remove", Icon::Trash, common::DELETE.say(cx))
            .danger()
            .on_click(on(|mods, id, window, cx| mods.remove(id, window, cx)))
            .into_any_element(),
    };
    let update = update.map(|update| update.tabular().into_any_element());
    // How it speaks may be known later than what is newer, whose button stays where it is.
    let speech = match update.is_some() {
        true => {
            let place = div().flex().flex_none().justify_end().min_w(px(SPEECH));
            Some(place.children(speech).into_any_element())
        }
        false => speech,
    };
    let before = [to_pack, update, speech, order];
    let last = [turns.into_any_element(), remove];
    before.into_iter().flatten().chain(last)
}

/// `.backup-entry`: the worlds are backed up, and then the mod goes.
fn backing_up(
    mods: &Entity<Mods>,
    content: &Content,
    (done, total): (u32, u32),
    window: &Window,
    cx: &App,
) -> [AnyElement; 4] {
    let p = cx.colors();
    let view = mods.clone();
    let stop = page_button(button("keep-mods", common::CANCEL.say(cx)), window)
        .on_click(move |_, _, cx| view.update(cx, |mods, cx| mods.act(Act::KeepMods, cx)));
    let far = done as f32 / total.max(1) as f32;
    let words = text(backed_up_so_far(done, total, cx)).style(Type::of(14., 400, 20.));
    let name = text(content.name.clone()).style(Type::of(15., 600, 22.));
    [
        emblem(content.icon.as_ref(), cx),
        div()
            .flex_1()
            .min_w_0()
            .child(name.ellipsis().color(p.fg))
            .into_any_element(),
        div()
            .flex()
            .flex_col()
            .w(px(320.))
            .gap(px(4.))
            .child(words.tabular().color(p.fg_2))
            .child(progress(far, p.sage, cx).h(px(5.)))
            .into_any_element(),
        stop.into_any_element(),
    ]
}

/// What is asked before something is done to one, below its row. `needing` are those that would have to go with it.
pub fn question(
    mods: &Entity<Mods>,
    content: &Content,
    asked: Asked,
    needing: &[SharedString],
    is_last: bool,
    window: &Window,
    cx: &App,
) -> Div {
    let question = match asked {
        Asked::Needed => needed(mods, content, needing, window, cx),
        Asked::Update => alone(mods, content, window, cx),
    };
    let question = match is_last {
        // The list's own round corners don't cut off what is in it.
        true => question.rounded_b(px(7.)),
        false => question.border_b_1().border_color(cx.colors().line_soft),
    };
    div().relative().child(question).child(come_into_sight())
}

/// This one is needed by others.
fn needed(
    mods: &Entity<Mods>,
    content: &Content,
    needing: &[SharedString],
    window: &Window,
    cx: &App,
) -> Div {
    let remove = |with_others: bool| {
        let (view, id) = (mods.clone(), content.id.clone());
        move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
            view.update(cx, |mods, cx| {
                mods.remove_needed(id.clone(), with_others, window, cx)
            })
        }
    };
    let answers = [
        button("keep", common::CLOSE.say(cx))
            .ghost()
            .on_click(answer(mods, None)),
        button("only", words::ONLY_THIS.say(cx)).on_click(remove(false)),
        button("all", words::remove_all(needing.len() + 1, cx))
            .danger()
            .on_click(remove(true)),
    ];
    let title = words::needed_warning(needing.len(), cx);
    let about = Some(words::names(needing, cx));
    warning(Mood::Danger, title, about, answers, window, cx)
}

/// The pack's maker has settled on the version there is.
fn alone(mods: &Entity<Mods>, content: &Content, window: &Window, cx: &App) -> Div {
    let update = content.update.as_ref();
    // Better than one mod alone is the version of the pack that has it.
    let pack = update.and(content.comes_with.as_ref()).map(|version| {
        let (view, version) = (mods.clone(), version.clone());
        button("update-pack", words::update_pack(&version, cx))
            .primary()
            .icon(Icon::Refresh)
            .on_click(move |_, window, cx| {
                let version = version.clone();
                view.update(cx, |mods, cx| mods.update_pack(version, window, cx))
            })
    });
    let keep = button("keep", words::KEEP.say(cx)).on_click(answer(mods, None));
    let keep = if pack.is_some() { keep } else { keep.primary() };
    let anyway = button("anyway", words::UPDATE_ANYWAY.say(cx))
        .danger()
        .on_click(answer(mods, Some(Act::Update(content.id.clone()))));
    let answers = [Some(anyway), Some(keep), pack].into_iter().flatten();
    let about = update.map(|to| words::newer(content, to, cx));
    let title = words::MAY_NOT_FIT.say(cx);
    warning(Mood::Warn, title, about, answers, window, cx)
}

fn answer(
    mods: &Entity<Mods>,
    act: Option<Act>,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    let view = mods.clone();
    move |_, _, cx| view.update(cx, |mods, cx| mods.answer(act.clone(), cx))
}

/// What may go wrong, and what can be done about it.
fn warning(
    mood: Mood,
    title: SharedString,
    about: Option<SharedString>,
    answers: impl IntoIterator<Item = Button>,
    window: &Window,
    cx: &App,
) -> Div {
    let p = cx.colors();
    let title = text(title).style(Type::of(14., 600, 20.)).wrap();
    let about = about.map(|about| {
        let about = text(about).style(Type::of(13., 500, 18.)).tabular();
        about.wrap().color(p.fg_2)
    });
    let answers = answers
        .into_iter()
        .map(|answer| page_button(answer, window));
    div()
        .flex()
        .items_center()
        .gap(px(12.))
        .px(px(13.))
        .py(px(10.))
        .bg(mood.ground(p))
        .child(icon(Icon::Alert, 16., mood.color(p)))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(title.color(p.fg))
                .children(about),
        )
        .child(div().flex().flex_none().gap(px(8.)).children(answers))
}
