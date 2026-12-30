//! A map's lines as a player meets them: place by place, each beside how it looks there.

use std::{collections::HashMap, sync::Arc};

use gpui::{
    AnyElement, App, AppContext, Context, Entity, IntoElement, ParentElement, Styled, Window, div,
    prelude::FluentBuilder, px,
};
use moru_ui::{
    Colors, Field, FieldEvent, Icon, Margins, Mood, Room, Type, chip, icon, pill, plate, rows,
    sticky, text,
};

use super::{
    Cx, Reviewing, View,
    index::{Head, Ix, Sheet},
    look::{self, Fits},
    parts,
    typed::{self, About},
    words as say,
};
use crate::{
    data::{
        Kind, Letters,
        look::{Found, Look},
        review::{Review, RowId, RowStatus},
    },
    figures::count,
    words::counted,
};

/// Lines that stand on the same thing: the four of a sign, the title of a screen and what is under it.
pub struct Card {
    rows: Vec<Ix>,
    wants: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Item {
    /// A place, and how many lines are there.
    Place(Head, usize),
    Card(usize),
}

pub struct Scenes {
    only_open: bool,
    pub search: Entity<Field>,
    cards: Arc<Vec<Card>>,
    items: Arc<Vec<Item>>,
    /// Goes up whenever others are in the list.
    order: u64,
    goal: Option<Goal>,
}

/// The line somebody came here for.
#[derive(Clone, Copy)]
struct Goal {
    line: Ix,
    /// For how many more frames the list goes there. More than one, as what is far away has the height it is expected to
    /// have until it is seen.
    frames: u8,
    /// It went there with the sign or the page, which is higher than the words alone.
    looked: bool,
}

impl Scenes {
    pub fn new(window: &mut Window, cx: &mut Cx) -> Self {
        let hint = say::SEARCH.say(cx);
        let search = cx.new(|cx| Field::new("search-scenes", hint, window, cx).search());
        cx.subscribe(&search, |review, _, event: &FieldEvent, cx| {
            if *event == FieldEvent::Changed {
                review.lay_out_scenes(cx);
                cx.notify();
            }
        })
        .detach();
        Self {
            only_open: false,
            search,
            cards: Arc::default(),
            items: Arc::default(),
            order: 0,
            goal: None,
        }
    }

    fn place_of(&self, line: Ix) -> Option<usize> {
        let has = |item: &Item| match item {
            Item::Card(card) => self.cards[*card].rows.contains(&line),
            Item::Place(..) => false,
        };
        self.items.iter().position(has)
    }
}

/// Puts lines together that a look says stand on the same thing.
fn together(rows: &[Ix], lines: &Sheet, found: impl Fn(Ix) -> Option<Arc<Found>>) -> Vec<Vec<Ix>> {
    let mut with: HashMap<Ix, Arc<[Ix]>> = HashMap::new();
    for ix in rows {
        let Some(found) = found(*ix) else { continue };
        let place = found.places.first().filter(|place| place.rows.len() > 1);
        let Some(place) = place else { continue };
        let here = |id: &RowId| lines.find(id).filter(|ix| rows.contains(ix));
        let others: Arc<[Ix]> = place.rows.iter().filter_map(here).collect();
        if others.len() > 1 {
            for other in others.iter() {
                with.entry(*other).or_insert_with(|| others.clone());
            }
        }
    }
    let mut used = std::collections::HashSet::new();
    let mut cards = Vec::new();
    for ix in rows {
        if used.contains(ix) {
            continue;
        }
        let own = [*ix];
        let of = with.get(ix).map_or(&own[..], |others| &others[..]);
        let card: Vec<_> = of.iter().copied().filter(|ix| used.insert(*ix)).collect();
        if !card.is_empty() {
            cards.push(card)
        }
    }
    cards
}

impl Reviewing {
    /// Goes by the places of a map once more: its lines, what is known of how they look, and what is looked for.
    pub(super) fn lay_out_scenes(&mut self, cx: &mut Context<Self>) {
        let Some(lines) = self.lines.clone() else {
            return;
        };
        if self.view != View::Scenes {
            return;
        }
        let of_map = self.of(cx).map;
        // Place by place as a player gets to them, and what is in none of them at the end.
        let mut places: Vec<(Head, Vec<Ix>)> = Vec::new();
        let mut at: HashMap<Head, usize> = HashMap::new();
        let scenes = lines.review.scenes.iter().enumerate();
        for (scene, of) in scenes {
            at.insert(Head::Scene(scene as u32), places.len());
            let rows = of.rows.iter().filter_map(|row| lines.find(row)).collect();
            places.push((Head::Scene(scene as u32), rows));
        }
        for (file, of) in lines.files.iter().enumerate() {
            if of.kind == Kind::Pictures || !(of_map || of.kind == Kind::World) {
                continue;
            }
            let rows = of
                .rows
                .iter()
                .copied()
                .filter(|ix| lines.scene(*ix).is_none());
            places.push((Head::File(file as u32), rows.collect()));
        }
        let desk = self.desk.read(cx);
        let found = |ix: Ix| match desk.look(&self.pack, &lines.row(ix).id, Letters::Maps) {
            Look::Ready { found, .. } => Some(found),
            _ => None,
        };
        let query = self.scenes.search.read(cx).words().trim().to_lowercase();
        let mut cards = Vec::new();
        let mut items = Vec::new();
        for (head, rows) in places {
            let name = look::place(head, &lines, cx).name.to_lowercase();
            let named = !query.is_empty() && name.contains(&query);
            let mut here = Vec::new();
            for rows in together(&rows, &lines, found) {
                let over = || {
                    let place = found(rows[0])?.places.first().cloned()?;
                    look::over(&place, None, cx)
                };
                let status = |ix: &Ix| lines.row(*ix).status;
                let wants = rows
                    .iter()
                    .any(|ix| matches!(status(ix), RowStatus::Failed | RowStatus::Warning))
                    || over().is_some();
                let fits =
                    query.is_empty() || named || rows.iter().any(|ix| lines.has(*ix, &query));
                here.push((Card { rows, wants }, fits));
            }
            let shown: Vec<_> = here
                .iter()
                .enumerate()
                .filter(|(_, (card, fits))| *fits && (card.wants || !self.scenes.only_open))
                .map(|(ix, (card, _))| (cards.len() + ix, card.rows.len()))
                .collect();
            if !shown.is_empty() {
                items.push(Item::Place(head, shown.iter().map(|(_, rows)| rows).sum()));
                items.extend(shown.iter().map(|(ix, _)| Item::Card(*ix)));
            }
            cards.extend(here.into_iter().map(|(card, _)| card));
        }
        let scenes = &mut self.scenes;
        let same = scenes.items.len() == items.len() && *scenes.items == items;
        scenes.cards = Arc::new(cards);
        if !same {
            scenes.items = Arc::new(items);
            scenes.order += 1;
        }
    }

    /// To where the map shows a line, which goes on being written there.
    pub(super) fn go_to_scene(&mut self, ix: Ix, window: &mut Window, cx: &mut Context<Self>) {
        let Some(lines) = self.lines.clone() else {
            return;
        };
        let written = self.written(ix, cx);
        self.scenes.only_open = false;
        self.scenes
            .search
            .update(cx, |field, cx| field.set_words("", cx));
        self.scenes.goal = Some(Goal {
            line: ix,
            frames: FRAMES,
            looked: false,
        });
        self.show(View::Scenes, window, cx);
        self.write_here(ix, written, &lines, window, cx);
    }

    /// Where in the list what is seen belongs, on the way to a line.
    fn goes_to(&mut self, lines: &Sheet, window: &Window, cx: &App) -> Option<usize> {
        let goal = self.scenes.goal?;
        let comes = matches!(self.look(goal.line, lines, cx), Look::Loading);
        let next = match (goal.frames, goal.looked) {
            (0, true) => None,
            (0, false) if comes => Some(goal),
            (0, false) => Some(Goal {
                frames: FRAMES,
                looked: true,
                ..goal
            }),
            (left, _) => Some(Goal {
                frames: left - 1,
                ..goal
            }),
        };
        if next.is_some_and(|next| next.frames > 0) || goal.frames > 0 {
            window.request_animation_frame();
        }
        self.scenes.goal = next;
        (goal.frames > 0).then(|| self.scenes.place_of(goal.line))?
    }

    /// Asks anew how a line looks that is being written, with what is written beside it.
    pub(super) fn write_together(&mut self, ix: Ix, cx: &mut Context<Self>) {
        if self.view != View::Scenes {
            return;
        }
        let cards = self.scenes.cards.clone();
        if let Some(card) = cards.iter().find(|card| card.rows.contains(&ix)) {
            self.ask_look(&card.rows, cx)
        }
    }

    fn only_open(&mut self, only: bool, cx: &mut Context<Self>) {
        self.scenes.only_open = only;
        self.lay_out_scenes(cx);
        cx.notify();
    }
}

/// The look beside the words, 1.25 to 1.
fn halves(room: Room, window: &Window) -> (f32, f32) {
    let inside = f32::from(Margins::page(room).width(window)) - 2. - 32. - GAP;
    let words = (inside / 2.25).max(260.);
    (inside - words, words)
}

const GAP: f32 = 14.;
const FRAMES: u8 = 3;

pub fn view(
    screen: &mut Reviewing,
    review: &Arc<Review>,
    lines: &Arc<Sheet>,
    room: Room,
    window: &mut Window,
    cx: &mut Cx,
) -> AnyElement {
    let goes = screen.scenes.goal.filter(|goal| goal.frames > 0);
    if let Some(field) = goes.and_then(|goal| screen.typed.field(goal.line)) {
        screen.write_on(field, window, cx);
    }
    let shows = screen.goes_to(lines, window, cx);
    let scenes = &screen.scenes;
    let warn = cx.colors().warn;
    let wanting = scenes.cards.iter().filter(|card| card.wants).count();
    let only = scenes.only_open;
    let all = chip("scenes-all", say::ALL.say(cx), !only)
        .count(count(scenes.cards.len()))
        .on_click(cx.listener(|review, _, _, cx| review.only_open(false, cx)));
    let wants = (wanting > 0).then(|| {
        chip("scenes-open", say::NEEDS_ATTENTION.say(cx), only)
            .icon(Some(Icon::Alert))
            .mark(warn)
            .count(count(wanting))
            .on_click(cx.listener(|review, _, _, cx| review.only_open(true, cx)))
    });
    let bar = parts::toolbar([all].into_iter().chain(wants), &scenes.search, review, cx);
    if scenes.items.is_empty() {
        let none = parts::nothing(Icon::MapPin, say::NO_SCENES.say(cx), cx);
        return div()
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(bar)
            .child(none)
            .into_any_element();
    }
    let (view, items, cards) = (cx.entity(), scenes.items.clone(), scenes.cards.clone());
    let (of, sheet) = (items.clone(), lines.clone());
    let high = move |ix: usize| match of[ix] {
        Item::Place(..) => px(if ix == 0 { 30. } else { 40. }),
        Item::Card(card) => {
            let rows = &cards[card].rows;
            let written = |ix: &Ix| 74. + sheet.row(*ix).source.lines().count() as f32 * 36.;
            let words: f32 = rows.iter().map(written).sum();
            px(words.max(230.) + 44.)
        }
    };
    let build = move |ix: usize, window: &mut Window, cx: &mut App| {
        view.update(cx, |review, cx| match items.get(ix).copied() {
            Some(Item::Place(head, lines)) => place_of(review, head, lines, ix == 0, cx),
            Some(Item::Card(card)) => card_of(review, card, room, window, cx),
            None => div().into_any_element(),
        })
    };
    div()
        .flex()
        .flex_col()
        .gap(px(14.))
        .child(bar)
        .child(rows("scene", scenes.items.len(), scenes.order, high, build).show(shows))
        .into_any_element()
}

fn place_of(screen: &Reviewing, head: Head, number: usize, first: bool, cx: &mut Cx) -> AnyElement {
    let Some(lines) = &screen.lines else {
        return div().into_any_element();
    };
    let p = cx.colors();
    let place = look::place(head, lines, cx);
    div()
        .flex()
        .items_center()
        .gap(px(8.))
        .px(px(2.))
        .when(!first, |head| head.pt(px(8.)))
        .pb(px(10.))
        .child(icon(Icon::MapPin, 14., p.cream))
        .child(text(place.name).style(Type::ROW).color(p.fg))
        .child(pill(counted(say::ROWS, "n", number, cx), Mood::Plain))
        .into_any_element()
}

fn card_of(
    screen: &mut Reviewing,
    card: usize,
    room: Room,
    window: &mut Window,
    cx: &mut Cx,
) -> AnyElement {
    let (Some(lines), Some(review)) = (screen.lines.clone(), screen.review(cx)) else {
        return div().into_any_element();
    };
    let cards = screen.scenes.cards.clone();
    let Some(card) = cards.get(card) else {
        return div().into_any_element();
    };
    let first = card.rows[0];
    let rows = card.rows.clone();
    // Asked for once somebody gets here, and not while this is being drawn.
    let view = cx.weak_entity();
    cx.defer({
        let rows = rows.clone();
        move |cx| {
            view.update(cx, |review, cx| review.ask_look(&rows, cx))
                .ok();
        }
    });
    let found = screen.look(first, &lines, cx);
    let place = match &found {
        Look::Ready { found, .. } => found.places.first(),
        _ => None,
    };
    let at = |ix: Ix| {
        let id = &lines.row(ix).id;
        place.and_then(|place| place.rows.iter().position(|row| row == id))
    };
    let written = screen
        .typed
        .focused(window, cx)
        .filter(|ix| rows.contains(ix));
    let (visual, _) = halves(room, window);
    let fits = Fits {
        width: visual,
        height: 480.,
        small: false,
    };
    let look = look::look_card(
        screen,
        first,
        &found,
        written.and_then(at),
        fits,
        None,
        window,
        cx,
    );
    let unsaved = screen.unsaved(&rows, &lines, cx);
    let saves = (unsaved.len() > 1).then(|| typed::save_all(unsaved, &review, cx));
    let overs: Vec<_> = rows
        .iter()
        .map(|ix| look::over(place?, Some(at(*ix)?), cx))
        .collect();
    let mut fields = Vec::new();
    for (number, (ix, over)) in rows.iter().zip(&overs).enumerate() {
        let about = About {
            ix: *ix,
            number: number + 1,
            over: over.as_ref(),
            undrawn: None,
            tinted: true,
        };
        fields.push(typed::line(screen, &review, &lines, about, window, cx));
    }
    let fields = div()
        .flex()
        .flex_col()
        .gap(px(10.))
        .min_w_0()
        .children(fields)
        .children(saves.map(|saves| saves.justify_end()));
    let body = div().flex().gap(px(GAP)).px(px(16.)).py(px(14.));
    let body = match look {
        Some(look) => body
            .child(sticky(12., look).w(px(visual)).flex_none())
            .child(fields.flex_1()),
        None => body.child(fields.w_full()),
    };
    div()
        .pb(px(12.))
        .child(plate(cx).child(body))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{data::look::Place, sample::Lines};
    use moru_frame::Language;

    #[test]
    fn lines_of_one_sign_stand_together() {
        let lines = Lines::of("scenes");
        let sheet = Sheet::of(lines.review(), Language::Korean);
        let id = |ix: Ix| sheet.row(ix).id.clone();
        let sign = Arc::new(Found {
            places: vec![Place {
                rows: vec![id(1), id(2)],
                ..Place::default()
            }],
            count: 1,
        });
        let cards = |known: bool| {
            together(&[0, 1, 2, 3], &sheet, |ix| {
                (known && ix == 1).then(|| sign.clone())
            })
        };
        assert_eq!(cards(false), [vec![0], vec![1], vec![2], vec![3]]);
        assert_eq!(cards(true), [vec![0], vec![1, 2], vec![3]]);
    }
}
