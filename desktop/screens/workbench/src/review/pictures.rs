//! The pictures with words on them, each with its lines beside it.

use std::sync::Arc;

use gpui::{
    AnyElement, App, AppContext, Context, Entity, IntoElement, ParentElement, Styled, Window, div,
    prelude::FluentBuilder, px,
};
use moru_ui::{
    Colors, Field, FieldEvent, Icon, Margins, Mood, Room, chip, pill, plate, rows, sticky, text,
};

use super::{
    Cx, Reviewing,
    index::Sheet,
    look::{self, Fits},
    parts,
    text::not_drawn,
    typed::{self, About},
    words as say,
};
use crate::{
    data::review::{Picture, Review},
    figures::count,
    words::counted,
};

pub struct Pictures {
    only_open: bool,
    pub search: Entity<Field>,
}

impl Pictures {
    pub fn new(window: &mut Window, cx: &mut Cx) -> Self {
        let hint = say::SEARCH.say(cx);
        let search = cx.new(|cx| Field::new("search-pictures", hint, window, cx).search());
        cx.subscribe(&search, |_, _, event: &FieldEvent, cx| {
            if *event == FieldEvent::Changed {
                cx.notify()
            }
        })
        .detach();
        Self {
            only_open: false,
            search,
        }
    }
}

impl Reviewing {
    fn only_open_pictures(&mut self, only: bool, cx: &mut Context<Self>) {
        self.wall.only_open = only;
        cx.notify();
    }

    /// Whether something about a picture should be looked at.
    fn picture_wants(&self, ix: usize, lines: &Sheet, cx: &App) -> bool {
        let of = &lines.pictures[ix];
        of.issues > 0
            || match self.picture(&of.id, cx) {
                Picture::Ready { shown, .. } => !shown.left.is_empty(),
                Picture::Failed(_) => true,
                Picture::Loading | Picture::Waits => false,
            }
    }
}

/// How wide the picture is, and how much room there is around both.
fn picture_width(room: Room, window: &Window) -> (f32, f32, f32) {
    let whole = f32::from(Margins::page(room).width(window)) - 2.;
    let (left, right, least, gap, sides) = match room.is_compact() {
        true => (1.55, 0.82, 242., 12., 12.),
        false => (1.42, 0.9, 260., 14., 16.),
    };
    let inside = whole - 2. * sides - gap;
    let words = (inside * right / (left + right)).max(least);
    (inside - words, gap, sides)
}

pub fn view(
    screen: &mut Reviewing,
    review: &Arc<Review>,
    lines: &Arc<Sheet>,
    room: Room,
    cx: &mut Cx,
) -> AnyElement {
    let warn = cx.colors().warn;
    let wanting: Vec<usize> = (0..lines.pictures.len())
        .filter(|ix| screen.picture_wants(*ix, lines, cx))
        .collect();
    let only = screen.wall.only_open;
    let query = screen.wall.search.read(cx).words().trim().to_lowercase();
    let fits = |ix: &usize| {
        let rows = &lines.pictures[*ix].rows;
        query.is_empty() || rows.iter().any(|row| lines.has(*row, &query))
    };
    let shown: Vec<usize> = match only {
        true => wanting.iter().copied().filter(fits).collect(),
        false => (0..lines.pictures.len()).filter(fits).collect(),
    };
    let all = chip("pictures-all", say::ALL.say(cx), !only)
        .count(count(lines.pictures.len()))
        .on_click(cx.listener(|review, _, _, cx| review.only_open_pictures(false, cx)));
    let wants = (!wanting.is_empty()).then(|| {
        chip("pictures-open", say::NEEDS_ATTENTION.say(cx), only)
            .icon(Some(Icon::Alert))
            .mark(warn)
            .count(count(wanting.len()))
            .on_click(cx.listener(|review, _, _, cx| review.only_open_pictures(true, cx)))
    });
    let bar = parts::toolbar(
        [all].into_iter().chain(wants),
        &screen.wall.search,
        review,
        cx,
    );
    let page = div().flex().flex_col().gap(px(14.)).child(bar);
    if shown.is_empty() {
        return page
            .child(parts::nothing(Icon::Image, say::NO_PICTURES.say(cx), cx))
            .into_any_element();
    }
    let number = shown.len();
    // Which ones are there is what the heights belong to.
    let order = shown.iter().fold(0u64, |sum, ix| {
        sum.wrapping_mul(31).wrapping_add(*ix as u64 + 1)
    });
    let view = cx.entity();
    page.child(rows(
        "picture",
        number,
        order,
        |_| px(400.),
        move |at, window, cx| {
            view.update(cx, |review, cx| card(review, shown[at], room, window, cx))
        },
    ))
    .into_any_element()
}

fn card(
    screen: &mut Reviewing,
    ix: usize,
    room: Room,
    window: &mut Window,
    cx: &mut Cx,
) -> AnyElement {
    let (Some(lines), Some(review)) = (screen.lines.clone(), screen.review(cx)) else {
        return div().into_any_element();
    };
    let of = &lines.pictures[ix];
    let view = cx.weak_entity();
    // Asked for once somebody gets here, and not while this is being drawn.
    cx.defer(move |cx| {
        view.update(cx, |review, cx| review.ask_picture(ix, cx))
            .ok();
    });
    let (width, gap, sides) = picture_width(room, window);
    let fits = Fits {
        width,
        height: 440.,
        small: false,
    };
    let (picture, left) = look::picture_card(screen, ix, &lines, fits, window, cx);
    let unsaved = screen.unsaved(&of.rows, &lines, cx);
    let saves = (!unsaved.is_empty()).then(|| typed::save_all(unsaved, &review, cx));
    let name = look::picture_name(ix, &lines, cx);
    let p = cx.colors();
    let head = div()
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(px(10.))
        .min_h(px(52.))
        .px(px(16.))
        .py(px(10.))
        .rounded_t(px(9.))
        .bg(p.bg_deep)
        .border_b_1()
        .border_color(p.line_soft)
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(8.))
                .min_w_0()
                .child(text(name.title).size(14.5).bold().color(p.fg))
                .children(name.file.map(|file| parts::key_name(&file, p.fg_muted)))
                .child(pill(
                    counted(say::ROWS, "n", of.rows.len(), cx),
                    Mood::Plain,
                ))
                .when(of.issues > 0, |head| {
                    head.child(pill(count(of.issues), Mood::Warn).icon(Icon::Alert))
                })
                .when(!left.is_empty(), |head| {
                    head.child(pill(say::NOT_ON_PICTURE.say(cx), Mood::Warn))
                }),
        )
        .children(saves);
    let mut fields = Vec::new();
    for (number, row) in of.rows.iter().enumerate() {
        let key = &lines.row(*row).id.key;
        let why = left.iter().find(|(of, _)| of == key);
        let about = About {
            ix: *row,
            number: number + 1,
            over: None,
            undrawn: why.map(|(_, why)| not_drawn(why, cx)),
            tinted: false,
        };
        fields.push(typed::line(screen, &review, &lines, about, window, cx));
    }
    let body = div()
        .flex()
        .gap(px(gap))
        .px(px(sides))
        .py(px(if sides > 12. { 14. } else { 12. }))
        .child(sticky(14., picture).w(px(width)).flex_none())
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .gap(px(10.))
                .min_w_0()
                .children(fields),
        );
    div()
        .pb(px(16.))
        .child(plate(cx).flex().flex_col().child(head).child(body))
        .into_any_element()
}
