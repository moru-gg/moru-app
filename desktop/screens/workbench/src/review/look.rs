//! How a line looks where it is used: on its picture, or in the game.

use std::sync::Arc;

use gpui::{
    AnyElement, App, Context, InteractiveElement, IntoElement, MouseButton, ParentElement,
    SharedString, Styled, Window, div, prelude::FluentBuilder, px,
};
use moru_frame::{Word, words::language};
use moru_ui::{
    Colors, Icon, Mood, Room, Type, button, icon, icon_button, pill, side, sides, spinner, text,
};

use super::{
    Cx, Reviewing, View,
    boards::Board,
    drawn::{drawn, frame, is_too_wide, lines_of},
    fonts,
    index::{Head, Ix, MAP_PICTURES, Sheet},
    pair::{self, Fit, Pair},
    parts,
    text::{message, not_drawn, reason},
    words as say,
};
use crate::{
    before_after::{self, before_after},
    data::{
        Act, Kind, Letters, Reason,
        look::{Found, Look, Named, Place as Stands, Shape},
        review::{Picture, Row, RowId, Scene},
    },
    figures::count,
    names,
    parts::raw,
    words::{self, counted, fill},
};

// --- What it is called ---

/// What lines that stand together are called.
pub struct Place {
    pub name: SharedString,
    pub of_map: bool,
}

pub fn place(head: Head, lines: &Sheet, cx: &App) -> Place {
    let of_file = |file: usize| {
        let file = &lines.files[file];
        Place {
            name: file.name.clone(),
            of_map: file.path.starts_with("level.dat!/"),
        }
    };
    match head {
        Head::File(file) => of_file(file as usize),
        Head::Picture(picture) => Place {
            name: picture_name(picture as usize, lines, cx).whole(),
            of_map: false,
        },
        Head::Scene(scene) => Place {
            name: scene_name(&lines.review.scenes[scene as usize], cx).unwrap_or_default(),
            of_map: true,
        },
    }
}

/// What the head of a single line says.
pub fn title(ix: Ix, lines: &Sheet, cx: &App) -> SharedString {
    match lines.picture(ix) {
        Some((picture, _)) => picture_name(picture, lines, cx).whole(),
        None => lines.file(ix).name.clone(),
    }
}

/// `표지판 · 120 64 -30`: where a map shows a scene.
pub fn scene_name(scene: &Scene, cx: &App) -> Option<SharedString> {
    let holder = words::holder(scene.holder.as_ref()?, cx);
    let dimension = scene
        .dimension
        .as_ref()
        .map(|name| name.trim_start_matches("minecraft:"))
        .filter(|name| *name != "overworld")
        .map(|name| words::dimension(name, language(cx)));
    let place = match (&scene.at, &scene.file) {
        (Some([x, y, z]), _) => Some(format!("{x} {y} {z}")),
        (None, Some(file)) => {
            let short = short(file);
            let end = short.rfind('.').unwrap_or(short.len());
            Some(short[..end].to_owned())
        }
        (None, None) => None,
    };
    let mut name = holder.to_string();
    for part in dimension.map(String::from).into_iter().chain(place) {
        name = format!("{name} · {part}");
    }
    Some(name.into())
}

/// The last two parts of a path.
fn short(path: &str) -> &str {
    let from = path.rmatch_indices('/').nth(1).map_or(0, |(ix, _)| ix + 1);
    &path[from..]
}

/// A picture by its number in a map, or by what it is of and its file.
pub struct PictureName {
    pub title: SharedString,
    pub file: Option<SharedString>,
}

impl PictureName {
    fn whole(self) -> SharedString {
        match self.file {
            Some(file) => format!("{} · {file}", self.title).into(),
            None => self.title,
        }
    }
}

pub fn picture_name(ix: usize, lines: &Sheet, cx: &App) -> PictureName {
    let file = &lines.files[lines.pictures[ix].file as usize];
    if *file.path == *MAP_PICTURES {
        return PictureName {
            title: counted(say::PICTURE_NUMBER, "n", ix + 1, cx),
            file: None,
        };
    }
    let own: SharedString = file
        .path
        .rsplit('/')
        .next()
        .unwrap_or(&file.path)
        .to_owned()
        .into();
    let path = file.path.to_lowercase();
    let menu = path.contains("fancymenu") || path.contains("/menu") || path.starts_with("config/");
    match &file.of {
        Some(of) => PictureName {
            title: of.clone(),
            file: Some(own),
        },
        None if menu => PictureName {
            title: say::MENU.say(cx),
            file: Some(own),
        },
        None => PictureName {
            title: names::file_name(&file.path, cx),
            file: None,
        },
    }
}

// --- What has no room ---

/// What of a line, or of all of them, doesn't fit where it is used.
pub struct Over {
    pub words: SharedString,
    pub mood: Mood,
    /// It stays as it was in a copy of the map, said apart from `words` where those say more.
    stays: Option<SharedString>,
    why: Vec<SharedString>,
}

impl Over {
    /// In one line, for over the words that are too long.
    pub fn strip(&self, cx: &App) -> gpui::Div {
        let p = cx.colors();
        let color = self.mood.color(p);
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(6.))
            .px(px(10.))
            .py(px(7.))
            .rounded(px(6.))
            .bg(self.mood.ground(p))
            .child(icon(Icon::Alert, 14., color))
            .child(
                text(self.words.clone())
                    .style(Type::NOTE)
                    .bold()
                    .color(color),
            )
            .children(self.stays.clone().map(|stays| pill(stays, Mood::Danger)))
    }
}

/// What doesn't fit of the line that is `row` there, or of everything without one.
pub fn over(place: &Stands, row: Option<usize>, cx: &App) -> Option<Over> {
    let shape = place.after.as_ref().unwrap_or(&place.before);
    let letters = |words: &str| {
        let seen = words.trim();
        if seen.is_empty() { words } else { seen }.chars().count()
    };
    let (mut lines, mut cut) = (0, 0);
    for line in lines_of(shape) {
        let of: Vec<_> = line.cut.iter().filter_map(|piece| piece.row).collect();
        if line.cut.is_empty() || row.is_some_and(|row| !of.is_empty() && !of.contains(&row)) {
            continue;
        }
        let words: String = line.cut.iter().map(|piece| piece.text.as_ref()).collect();
        lines += 1;
        cut += letters(&words);
    }
    let mut said = Vec::new();
    let many = |lines: usize, letters: usize| {
        let (lines, letters) = (count(lines), count(letters));
        fill(say::LINES_OVER, &[("lines", &lines), ("n", &letters)], cx)
    };
    match (lines, cut) {
        (_, 0) => {}
        (1, cut) => said.push(counted(say::LETTERS_OVER, "n", cut, cx)),
        (lines, cut) => said.push(many(lines, cut)),
    }
    let mut spills = false;
    if let Shape::Book { over, .. } = shape {
        let mine = over.iter().filter(|line| {
            row.is_none_or(|row| {
                let mut rows = line.pieces.iter().filter_map(|piece| piece.row);
                line.pieces.iter().all(|piece| piece.row.is_none()) || rows.any(|of| of == row)
            })
        });
        let mine: Vec<String> = mine
            .map(|line| {
                line.pieces
                    .iter()
                    .map(|piece| piece.text.as_ref())
                    .collect()
            })
            .collect();
        if !mine.is_empty() {
            spills = true;
            said.push(many(
                over.len(),
                mine.iter().map(|words| letters(words)).sum(),
            ));
        }
    }
    if let (
        true,
        None,
        Shape::Title {
            title: Some(title), ..
        },
    ) = (said.is_empty(), row, shape)
        && is_too_wide(title)
    {
        said.push(say::TITLE_TOO_WIDE.say(cx));
    }
    let mut why: Vec<SharedString> = Vec::new();
    let refused = place
        .refused
        .iter()
        .filter(|refused| row.is_none_or(|row| row == refused.row));
    for refused in refused {
        let words = message(&refused.why, "", cx).unwrap_or_else(|| refused.why.clone());
        if !why.contains(&words) {
            why.push(words)
        }
    }
    if said.is_empty() && why.is_empty() {
        return None;
    }
    let stays = (!why.is_empty()).then(|| say::STAYS_IN_MAP.say(cx));
    Some(Over {
        mood: match cut > 0 || spills || stays.is_some() {
            true => Mood::Danger,
            false => Mood::Warn,
        },
        words: match said.is_empty() {
            true => stays.clone().unwrap_or_default(),
            false => said.join(" · ").into(),
        },
        stays: stays.filter(|_| !said.is_empty()),
        why,
    })
}

// --- Asking for it ---

/// What was asked for last of a line's look: which state of it and of the map's fonts, and what was being written.
pub type Asked = (u64, u64, Vec<(RowId, SharedString)>);

impl Reviewing {
    /// Whether a line may stand somewhere in a map.
    fn is_in_map(&self, ix: Ix, lines: &Sheet, cx: &App) -> bool {
        lines.file(ix).kind == Kind::World || self.of(cx).map
    }

    /// What is written for a line right now, wherever that is.
    pub(super) fn written(&self, ix: Ix, cx: &App) -> Option<SharedString> {
        self.written_one(ix, cx)
            .or_else(|| self.written_row(ix, cx))
            .or_else(|| self.typed.written(ix, self.lines.as_deref()?, cx))
    }

    /// Asks how a line looks, once for each state of it and of what is being written.
    pub(super) fn look_at(&mut self, ix: Ix, cx: &mut Context<Self>) {
        let Some(lines) = self.lines.clone() else {
            return;
        };
        if let Some((picture, _)) = lines.picture(ix) {
            return self.ask_picture(picture, cx);
        }
        self.ask_look(&[ix], cx)
    }

    /// The same for lines that stand together, of which the first is asked for.
    pub(super) fn ask_look(&mut self, rows: &[Ix], cx: &mut Context<Self>) {
        let (Some(lines), Some(first)) = (self.lines.clone(), rows.first()) else {
            return;
        };
        if !self.is_in_map(*first, &lines, cx) {
            return;
        }
        let state = rows.iter().map(|ix| lines.row(*ix).revision).sum();
        let texts: Vec<_> = rows
            .iter()
            .filter_map(|ix| Some((lines.row(*ix).id.clone(), self.written(*ix, cx)?)))
            .collect();
        let asked = (state, self.fonts.state(), texts);
        let row = &lines.row(*first).id;
        if self.looks.get(first) != Some(&asked) {
            self.looks.insert(*first, asked.clone());
            self.act(Act::Look(row.clone(), asked.2.clone(), Letters::Maps), cx)
        }
        if self.fonts.has_boxes(*first) && self.plain_looks.get(first) != Some(&asked) {
            self.plain_looks.insert(*first, asked.clone());
            self.act(Act::Look(row.clone(), asked.2, Letters::Games), cx)
        }
    }

    pub(super) fn ask_picture(&mut self, picture: usize, cx: &mut Context<Self>) {
        let Some(lines) = self.lines.clone() else {
            return;
        };
        let of = &lines.pictures[picture];
        let state = of.rows.iter().map(|ix| lines.row(*ix).revision).sum();
        if self.pictures.insert(of.id.clone(), state) != Some(state) {
            self.act(Act::Picture(of.id.clone()), cx)
        }
    }

    pub(super) fn look(&self, ix: Ix, lines: &Sheet, cx: &App) -> Look {
        let desk = self.desk.read(cx);
        desk.look(&self.pack, &lines.row(ix).id, Letters::Maps)
    }

    pub(super) fn picture(&self, picture: &str, cx: &App) -> Picture {
        self.desk.read(cx).picture(&self.pack, picture)
    }
}

// --- Showing it ---

/// The room there is for it.
#[derive(Clone, Copy, Debug)]
pub struct Fits {
    pub width: f32,
    pub height: f32,
    /// It stands in a line of the table, among other things.
    pub small: bool,
}

pub struct Beside {
    pub element: AnyElement,
    pub over: Option<Over>,
    /// It is a sign or a page, which shows by itself what of a line has no room.
    pub is_pair: bool,
    /// The map can't take the line as it is written now.
    pub stays: bool,
    /// It can't, because there is no room for it.
    pub is_long: bool,
    /// What there is to know of it below.
    pub note: Option<gpui::Div>,
    /// And of the font it is in, where that has no room beside it.
    pub font: Option<gpui::Div>,
    left: Vec<(SharedString, SharedString)>,
}

impl Beside {
    /// Why this line isn't on the picture beside it.
    pub fn undrawn(&self, row: &Row, cx: &App) -> Option<SharedString> {
        let (_, why) = self.left.iter().find(|(key, _)| *key == row.id.key)?;
        Some(not_drawn(why, cx))
    }
}

impl Reviewing {
    /// Whether the original of a line and its translation stand beside each other in all the width there is, with what
    /// is written above or below them.
    pub(super) fn is_spread(&self, ix: Ix, lines: &Sheet, room: Room, cx: &App) -> bool {
        !room.is_compact() && self.is_on_map(ix, lines, cx)
    }

    /// Whether a line is written with how it looks in the map beside it.
    pub(super) fn is_on_map(&self, ix: Ix, lines: &Sheet, cx: &App) -> bool {
        self.of(cx).map && lines.picture(ix).is_none()
    }

    /// Whether it is known how a line looks.
    pub(super) fn has_look(&self, ix: Ix, lines: &Arc<Sheet>, cx: &App) -> bool {
        matches!(self.look(ix, lines, cx), Look::Ready { .. })
    }

    /// How much of a small window goes to what a line is on, and not to its words.
    pub(super) fn share_of_look(&self, ix: Ix, lines: &Arc<Sheet>, cx: &App) -> f32 {
        let board = match self.look(ix, lines, cx) {
            Look::Ready { found, .. } => {
                let place = found.places.first();
                place.and_then(|place| Board::of(&place.before))
            }
            _ => None,
        };
        match board.is_some_and(|board| board.is_page()) {
            true => 1.24 / 2.24,
            false => 1.78 / 2.78,
        }
    }

    /// Whether the map can't take a line as it is written now. While that is being looked at, nobody knows.
    pub(super) fn has_no_place(&self, ix: Ix, cx: &App) -> bool {
        let Some(lines) = &self.lines else {
            return false;
        };
        let id = &lines.row(ix).id;
        match self.look(ix, lines, cx) {
            Look::Ready {
                found,
                refreshing: false,
            } => found.places.first().is_some_and(|place| {
                let at = place.rows.iter().position(|row| row == id);
                refusal(place, at).is_some()
            }),
            _ => false,
        }
    }
}

/// How high the boards may be: a small window has other lines below them.
pub fn boards_height(window: &Window) -> f32 {
    match window.viewport_size().height < px(740.) {
        true => 232.,
        false => 290.,
    }
}

/// How the line looks, if that can be shown.
pub fn beside(
    screen: &mut Reviewing,
    ix: Ix,
    lines: &Arc<Sheet>,
    fits: Fits,
    window: &mut Window,
    cx: &mut Cx,
) -> Option<Beside> {
    if let Some((picture, _)) = lines.picture(ix) {
        let (element, left) = picture_card(screen, picture, lines, fits, window, cx);
        return Some(Beside {
            element,
            over: None,
            is_pair: false,
            stays: false,
            is_long: false,
            note: None,
            font: None,
            left,
        });
    }
    if !screen.is_in_map(ix, lines, cx) {
        return None;
    }
    let look = screen.look(ix, lines, cx);
    let place = match &look {
        Look::Ready { found, .. } => found.places.first(),
        _ => None,
    };
    let id = &lines.row(ix).id;
    let at = place.and_then(|place| place.rows.iter().position(|row| row == id));
    let over = place.and_then(|place| over(place, at, cx));
    let is_pair = place.is_some_and(|place| Board::of(&place.before).is_some());
    let stays = place.is_some_and(|place| refusal(place, at).is_some());
    let (note, is_long) = match &look {
        Look::Ready { found, .. } if is_pair => {
            let is_long = Note::of(found, at) == Some(Note::Stays);
            (note(found, at, cx), is_long)
        }
        _ => (None, false),
    };
    let font = fonts::panel(screen, ix, cx);
    let (aside, font) = match fits.width >= pair::BOTH {
        true => (font.map(|font| fonts::aside(font, cx)), None),
        false => (None, font),
    };
    let element = look_card(screen, ix, &look, at, fits, aside, window, cx)?;
    Some(Beside {
        element,
        over,
        is_pair,
        stays,
        is_long,
        note,
        font,
        left: Vec::new(),
    })
}

/// What a look or a picture stands in.
fn framed(cx: &App) -> gpui::Div {
    let p = cx.colors();
    div()
        .flex()
        .flex_col()
        .min_w_0()
        .rounded(px(10.))
        .bg(p.bg_deep)
        .border_1()
        .border_color(p.line_soft)
}

/// The frame of something that is on its way, and what it waits for unless that is said elsewhere.
fn waiting(words: Option<SharedString>, high: f32, cx: &App) -> AnyElement {
    let p = cx.colors();
    framed(cx)
        .relative()
        .items_center()
        .justify_center()
        .min_h(px(high))
        .child(
            div()
                .absolute()
                .inset(px(12.))
                .rounded(px(6.))
                .bg(p.line_soft)
                .opacity(0.5),
        )
        .children(words.map(|words| {
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(spinner(15., p.fg_muted, cx))
                .child(text(words).style(Type::NOTE).tabular().color(p.fg_muted))
        }))
        .into_any_element()
}

/// What stands in the place of a look or a picture.
fn instead(mood: Mood, mark: Icon, words: SharedString, high: f32, cx: &App) -> gpui::Div {
    let p = cx.colors();
    let (color, ground) = (mood.color(p), mood.ground(p));
    framed(cx)
        .items_center()
        .justify_center()
        .gap(px(8.))
        .min_h(px(high))
        .px(px(16.))
        .py(px(18.))
        .bg(ground)
        .child(icon(mark, 20., color))
        .child(text(words).style(Type::SMALL).semibold().wrap().centered())
}

/// Something else has its turn first.
fn waits(high: f32, cx: &App) -> AnyElement {
    let words = say::PICTURE_BUSY.say(cx);
    instead(Mood::Info, Icon::Clock, words, high, cx).into_any_element()
}

/// What there is to say of one that can't be shown.
fn failed(
    screen: &Reviewing,
    why: &SharedString,
    (gone, other): (Word, Word),
    high: f32,
    again: impl Fn(&mut Reviewing, &mut Context<Reviewing>) + 'static,
    cx: &mut Cx,
) -> AnyElement {
    let is_gone = why.starts_with("picture-gone:") || why.starts_with("look-gone:");
    let (mood, mark, words) = match is_gone {
        true => (Mood::Warn, Icon::ImageOff, gone.say(cx)),
        false => {
            let known = words::cause(why, cx).unwrap_or_else(|| other.say(cx));
            (Mood::Danger, Icon::Alert, known)
        }
    };
    let more = raw("look-why", why, screen, cx);
    let again = (!is_gone).then(|| {
        button("look-again", moru_frame::words::RETRY.say(cx))
            .small()
            .icon(Icon::Refresh)
            .on_click(cx.listener(move |review, _, _, cx| again(review, cx)))
    });
    instead(mood, mark, words, high, cx)
        .children(more)
        .children(again)
        .into_any_element()
}

/// A picture as it was and as it is, and which of its lines are not on it.
pub fn picture_card(
    screen: &Reviewing,
    ix: usize,
    lines: &Arc<Sheet>,
    fits: Fits,
    window: &mut Window,
    cx: &mut Cx,
) -> (AnyElement, Vec<(SharedString, SharedString)>) {
    let id = lines.pictures[ix].id.clone();
    let element = match screen.picture(&id, cx) {
        Picture::Loading => {
            let high = if fits.small { 156. } else { 220. };
            waiting(Some(words::PICTURE_COMES.say(cx)), high, cx)
        }
        Picture::Waits => waits(if fits.small { 140. } else { 180. }, cx),
        Picture::Failed(why) => {
            let high = if fits.small { 140. } else { 180. };
            let words = (say::PICTURE_GONE, say::PICTURE_FAILED);
            let again = move |review: &mut Reviewing, cx: &mut Context<Reviewing>| {
                review.pictures.clear();
                review.ask_picture(ix, cx)
            };
            failed(screen, &why, words, high, again, cx)
        }
        Picture::Ready {
            shown,
            redrawing,
            problem,
        } => {
            let room = before_after::Room {
                width: fits.width - 2. - 16. - 2.,
                height: fits.height,
                zoom: if fits.small { 3. } else { 4. },
                framed: true,
            };
            let zoom = (room.width / shown.width).min(room.height / shown.height);
            let zoom = zoom.floor().min(room.zoom);
            let mut size = format!("{} × {}", shown.width, shown.height);
            if shown.coarse && zoom >= 2. {
                size = format!("{size} · {zoom}×");
            }
            let about = text(size).style(Type::KEY).color(cx.colors().fg_muted);
            let picture = before_after(id, &shown, room, redrawing, about, window, cx);
            let problem = problem.map(|why| {
                let words = words::cause(&why, cx).unwrap_or_else(|| say::PICTURE_FAILED.say(cx));
                parts::strip(Mood::Danger, Icon::Alert, [words], cx).rounded_t_none()
            });
            let element = framed(cx).child(picture).children(problem);
            return (element.into_any_element(), shown.left.clone());
        }
    };
    (element, Vec::new())
}

/// In which of its places a line is seen, and whether as it was.
#[derive(Clone, Copy, Default)]
pub struct Seen {
    place: usize,
    before: bool,
    held: bool,
    /// Something had no room since the line is looked at. The place for that stays, so that nothing jumps while it is
    /// made shorter.
    was_over: bool,
}

impl Reviewing {
    fn see(&mut self, ix: Ix, change: impl FnOnce(&mut Seen), cx: &mut Context<Self>) {
        change(self.seen.entry(ix).or_default());
        cx.notify();
    }

    /// The one line that is looked at, if there is one.
    fn looked_at(&self) -> Option<Ix> {
        match self.view {
            View::One => self.one.row,
            View::All => self.table.open,
            View::Scenes | View::Pictures => None,
        }
    }

    /// To the next place the same words stand in, or the one before.
    pub(super) fn turn_place(&mut self, back: bool, cx: &mut Context<Self>) -> bool {
        let (Some(ix), Some(lines)) = (self.looked_at(), self.lines.clone()) else {
            return false;
        };
        let many = match self.look(ix, &lines, cx) {
            Look::Ready { found, .. } => found.places.len(),
            _ => 0,
        };
        if many < 2 {
            return false;
        }
        let by = if back { many - 1 } else { 1 };
        let step = |seen: &mut Seen| seen.place = (seen.place.min(many - 1) + by) % many;
        self.see(ix, step, cx);
        true
    }

    /// From the translation to the original and back, where only one of them is seen.
    pub(super) fn turn_side(&mut self, cx: &mut Context<Self>) -> bool {
        let line = self.looked_at();
        if let Some(ix) = line {
            self.see(ix, |seen| seen.before = !seen.before, cx)
        }
        line.is_some()
    }

    /// What is being written is what one wants to see.
    pub(super) fn show_written(&mut self, ix: Ix) {
        if let Some(seen) = self.seen.get_mut(&ix) {
            seen.before = false
        }
    }
}

/// Changes what is seen of a line's look.
fn turn<E: 'static>(
    ix: Ix,
    change: impl Fn(&mut Seen) + 'static,
    cx: &Cx,
) -> impl Fn(&E, &mut Window, &mut App) + 'static {
    cx.listener(move |review, _: &E, _, cx| review.see(ix, &change, cx))
}

/// How a line looks in the game, in one of the places it stands in, and what stands beside that. `None` where nothing in
/// the map shows it.
#[allow(clippy::too_many_arguments)]
pub fn look_card(
    screen: &mut Reviewing,
    ix: Ix,
    look: &Look,
    row: Option<usize>,
    fits: Fits,
    aside: Option<gpui::Div>,
    window: &mut Window,
    cx: &mut Cx,
) -> Option<AnyElement> {
    let (found, refreshing) = match look {
        Look::Gone => return None,
        Look::Loading => {
            let high = if fits.small { 88. } else { 112. };
            return Some(waiting(screen.awaited(cx), high, cx));
        }
        Look::Failed(why) => {
            let high = if fits.small { 88. } else { 112. };
            let words = (say::LOOK_OF_BEFORE, say::LOOK_FAILED);
            let again = move |review: &mut Reviewing, cx: &mut Context<Reviewing>| {
                review.looks.remove(&ix);
                review.look_at(ix, cx)
            };
            return Some(failed(screen, why, words, high, again, cx));
        }
        Look::Ready { found, refreshing } => (found.clone(), *refreshing),
    };
    let seen = screen.seen.get(&ix).copied().unwrap_or_default();
    let at = seen.place.min(found.places.len().saturating_sub(1));
    let place = found.places.get(at)?;
    let compared = screen.compared(ix, cx);
    let compared = compared.as_ref().and_then(|found| found.places.get(at));
    let compared = compared.and_then(|place| place.after.as_ref());
    let before = (seen.before || seen.held) && compared.is_none();
    if Board::of(&place.before).is_some() {
        let is_over = pair::fit(place.after.as_ref().unwrap_or(&place.before)) == Fit::Over;
        if is_over && !seen.was_over {
            screen.seen.entry(ix).or_default().was_over = true;
        }
        let on = OnBoards {
            ix,
            found: &found,
            at,
            compared,
            turned: before,
            was_over: is_over || seen.was_over,
            refreshing,
            leads_on: screen.view != View::Scenes,
        };
        return Some(pair_card(on, fits, aside, window, cx));
    }
    let original = before || place.after.is_none();
    let shape = match (compared, &place.after) {
        (Some(compared), _) => compared,
        (None, Some(after)) if !original => after,
        _ => &place.before,
    };
    // Both stand in the same frame, so that nothing moves while they take turns.
    let sides_of = if fits.small { 16. } else { 20. };
    let taken = aside.as_ref().map_or(0., |_| fonts::width(cx));
    let room = (fits.width - 2. - sides_of - taken, fits.height);
    let own = frame(shape);
    let (first, second) = (frame(&place.before), place.after.as_ref().map(frame));
    let zoom = second
        .iter()
        .fold(first.zoom(room.0, room.1), |zoom, second| {
            zoom.min(second.zoom(room.0, room.1))
        });
    let grows = matches!(place.before, Shape::Sign { .. } | Shape::Chat { .. });
    let own = match (&second, grows) {
        (Some(second), true) => own.at_least(&first).at_least(second),
        _ => own,
    };
    let high = second.map_or(first.height, |second| second.height.max(first.height)) * zoom;

    let bar = bar(ix, shape, place, zoom, refreshing, cx);
    let pager = (found.places.len() > 1 || found.count > 1).then(|| {
        let many = found.places.len();
        let step = |id: &'static str, mark: Icon, word: Word, to: usize| {
            icon_button(id, mark, word.say(cx)).small().on_click(turn(
                ix,
                move |seen| seen.place = to,
                cx,
            ))
        };
        let p = cx.colors();
        div()
            .flex()
            .items_center()
            .gap(px(2.))
            .when(many > 1, |pager| {
                pager
                    .child(step(
                        "place-before",
                        Icon::ChevronLeft,
                        say::PLACE_BEFORE,
                        (at + many - 1) % many,
                    ))
                    .child(
                        text(format!("{}/{}", count(at + 1), count(many)))
                            .style(Type::KEY)
                            .color(p.fg_2),
                    )
                    .child(step(
                        "place-after",
                        Icon::ChevronRight,
                        say::PLACE_AFTER,
                        (at + 1) % many,
                    ))
            })
            .when(found.count > many, |pager| {
                pager.child(
                    text(counted(say::PLACES, "n", found.count, cx))
                        .style(Type::NOTE)
                        .tabular()
                        .color(p.fg_muted),
                )
            })
    });
    let toggle =
        place.after.is_some().then(|| {
            let both =
                vec![
                    side(("look-after", ix), words::AFTER.say(cx), !original, true).on_click(turn(
                        ix,
                        |seen| seen.before = false,
                        cx,
                    )),
                    side(("look-before", ix), words::BEFORE.say(cx), original, false)
                        .on_click(turn(ix, |seen| seen.before = true, cx)),
                ];
            sides(both, cx)
        });
    let p = cx.colors();
    let bar = div()
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap_x(px(10.))
        .gap_y(px(6.))
        .px(px(if fits.small { 10. } else { 12. }))
        .py(px(if fits.small { 5. } else { 6. }))
        .rounded_t(px(9.))
        .bg(p.surface)
        .border_b_1()
        .border_color(p.line_soft)
        .child(bar)
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(6.))
                .children(pager)
                .children(toggle),
        );
    let canvas = drawn(shape.clone(), own, zoom, row, window, cx).into_any_element();
    let canvas = div()
        .id("look-canvas")
        .flex()
        .justify_center()
        .items_start()
        .min_h(px(high.round()))
        .when(place.after.is_some(), |canvas| {
            shows_original_while_held(canvas, ix, cx)
        })
        .child(canvas);
    let over = over(place, None, cx).map(|over| over_bar(over, original, cx));
    let mark = compared.map(|_| fonts::compared_mark(cx).pb(px(8.)));
    Some(
        framed(cx)
            .child(bar)
            .child(
                div()
                    .flex()
                    .items_center()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .items_center()
                            .px(px(if fits.small { 8. } else { 10. }))
                            .py(px(if fits.small { 8. } else { 12. }))
                            .children(mark)
                            .child(canvas),
                    )
                    .children(aside),
            )
            .children(over)
            .into_any_element(),
    )
}

fn shows_original_while_held(
    canvas: gpui::Stateful<gpui::Div>,
    ix: Ix,
    cx: &Cx,
) -> gpui::Stateful<gpui::Div> {
    canvas
        .cursor_pointer()
        .on_mouse_down(MouseButton::Left, turn(ix, |seen| seen.held = true, cx))
        .on_mouse_up(MouseButton::Left, turn(ix, |seen| seen.held = false, cx))
        .on_mouse_up_out(MouseButton::Left, turn(ix, |seen| seen.held = false, cx))
}

/// A line on a sign or a page of a book.
struct OnBoards<'a> {
    ix: Ix,
    found: &'a Found,
    /// Which of the places that is.
    at: usize,
    /// The translation in the game's letters, to be held against how it is.
    compared: Option<&'a Shape>,
    /// The original, where only one of the two is seen.
    turned: bool,
    was_over: bool,
    refreshing: bool,
    /// From the name of the place one gets to where the map shows it.
    leads_on: bool,
}

/// Both at once where there is room for them.
fn pair_card(
    on: OnBoards,
    fits: Fits,
    aside: Option<gpui::Div>,
    window: &mut Window,
    cx: &mut Cx,
) -> AnyElement {
    let OnBoards {
        ix,
        found,
        at,
        compared,
        turned,
        was_over,
        refreshing,
        leads_on,
    } = on;
    let place = &found.places[at];
    let after = place.after.as_ref();
    let space = pair::Space {
        width: fits.width - 2.,
        height: fits.height,
        large: !fits.small,
        taken: aside.as_ref().map_or(0., |_| fonts::width(cx)),
    };
    let of = Pair {
        before: &place.before,
        after,
        compared,
        was_over,
        turned,
    };
    let both = space.has_both();
    let pager = pager(ix, found, at, both, cx);
    let switch = (!both && after.is_some()).then(|| {
        let both = vec![
            side(("look-before", ix), say::SOURCE.say(cx), turned, false).on_click(turn(
                ix,
                |seen| seen.before = true,
                cx,
            )),
            side(("look-after", ix), say::TARGET.say(cx), !turned, false).on_click(turn(
                ix,
                |seen| seen.before = false,
                cx,
            )),
        ];
        sides(both, cx).into_any_element()
    });
    let p = cx.colors();
    let line = p.line;
    let head = div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(if both { 18. } else { 12. }))
        .h(px(38.))
        .px(px(if both { 18. } else { 12. }))
        .border_b_1()
        .border_color(line)
        .child(pair_names(
            place,
            both,
            refreshing,
            leads_on.then_some(ix),
            cx,
        ))
        .children(pager.map(|pager| pager.ml_auto()));
    let boards = pair::pair(&of, space, switch, window, cx).map(|boards| {
        boards
            .id("look-canvas")
            .flex_1()
            .min_w_0()
            .when(!both && after.is_some(), |canvas| {
                shows_original_while_held(canvas, ix, cx)
            })
    });
    framed(cx)
        .rounded(px(8.))
        .border_color(line)
        .child(head)
        .child(div().flex().children(boards).children(aside))
        .into_any_element()
}

/// To the place before and after this one, when the same words stand in more than one. Without `both` there is little
/// room, and where this one is stands right before it.
fn pager(ix: Ix, found: &Found, at: usize, both: bool, cx: &Cx) -> Option<gpui::Div> {
    let many = found.places.len();
    if found.count < 2 {
        return None;
    }
    let p = cx.colors();
    let step = |id: &'static str, mark: Icon, word: Word, to: usize| {
        icon_button(id, mark, word.say(cx)).small().on_click(turn(
            ix,
            move |seen| seen.place = to,
            cx,
        ))
    };
    let (before, after) = ((at + many - 1) % many, (at + 1) % many);
    let steps = (many > 1).then(|| {
        div()
            .flex()
            .items_center()
            .gap(px(2.))
            .child(step(
                "place-before",
                Icon::ChevronLeft,
                say::PLACE_BEFORE,
                before,
            ))
            .child(
                text(format!("{} / {}", count(at + 1), count(many)))
                    .style(Type::NOTE)
                    .tabular()
                    .color(p.fg_2),
            )
            .child(step(
                "place-after",
                Icon::ChevronRight,
                say::PLACE_AFTER,
                after,
            ))
    });
    let name = text(say::PLACE.say(cx)).style(Type::SMALL).medium();
    Some(
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.))
            .when(both || steps.is_none(), |pager| {
                pager.child(name.color(p.fg_2))
            })
            .children(steps),
    )
}

/// Seen only where there is room for all of it: otherwise it goes into a second line, which is cut away.
fn if_whole(words: gpui::Div) -> gpui::Div {
    div()
        .flex()
        .flex_wrap()
        .flex_1()
        .min_w_0()
        .h(px(20.))
        .overflow_hidden()
        .child(div().flex_none().w(px(1.)).h_full())
        .child(words.flex_none().h_full())
}

/// What it is, which side or page of it, and where it is, from where one gets to the scene with the line that `leads`.
fn pair_names(
    place: &Stands,
    both: bool,
    refreshing: bool,
    leads: Option<Ix>,
    cx: &Cx,
) -> gpui::Div {
    let p = cx.colors();
    let (mark, part, glows) = match &place.before {
        Shape::Book { page, pages, .. } => {
            let (page, pages) = (count(page.unwrap_or(1)), count((*pages).max(1)));
            let part = fill(say::PAGE_OF, &[("n", &page), ("of", &pages)], cx);
            (Icon::Book, part, false)
        }
        Shape::Sign {
            hanging,
            back,
            glowing,
            ..
        } => {
            let mark = if *hanging {
                Icon::SignHanging
            } else {
                Icon::Sign
            };
            let part = if *back {
                say::SIGN_BACK
            } else {
                say::SIGN_FRONT
            };
            (mark, part.say(cx), *glowing)
        }
        _ => (Icon::MapPin, SharedString::default(), false),
    };
    let name = match &place.before {
        Shape::Sign { hanging: true, .. } => say::HANGING_SIGN,
        Shape::Sign { .. } => say::SIGN,
        _ => say::BOOK,
    };
    let about = |mark: Icon, words: SharedString| {
        div()
            .flex()
            .items_center()
            .gap(px(7.))
            .min_w_0()
            .child(icon(mark, 15., p.fg_muted))
            .child(text(words).size(13.).weight(510).ellipsis().color(p.fg_2))
    };
    let at = stands(place, cx);
    div()
        .flex()
        .flex_1()
        .items_center()
        .gap(px(if both { 18. } else { 12. }))
        .h_full()
        .min_w_0()
        .overflow_hidden()
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(7.))
                .child(icon(mark, 17., p.cream))
                .child(
                    text(name.say(cx))
                        .size(if both { 15. } else { 14. })
                        .weight(640)
                        .color(p.fg),
                )
                .child(
                    text(part)
                        .size(if both { 14. } else { 13. })
                        .weight(510)
                        .color(p.fg_2),
                ),
        )
        .when(!at.is_empty(), |names| match leads {
            Some(ix) => {
                names.child(
                    button("to-scene", at)
                        .named(say::SHOW_SCENE.say(cx))
                        .small()
                        .ghost()
                        .tabular()
                        .icon(Icon::MapPin)
                        .after(Icon::ChevronRight)
                        .on_click(cx.listener(move |review, _, window, cx| {
                            review.go_to_scene(ix, window, cx)
                        })),
                )
            }
            None => names.child(about(Icon::MapPin, at.into())),
        })
        .when(glows, |names| {
            names.child(if_whole(about(Icon::Sparkles, say::GLOWING.say(cx))))
        })
        .when(refreshing, |names| {
            names.child(spinner(12., p.fg_muted, cx))
        })
}

/// Why the map keeps its own words in place of the line that is `row` there, if it does.
fn refusal(place: &Stands, row: Option<usize>) -> Option<&SharedString> {
    let mut refused = place.refused.iter();
    let own = refused.find(|refused| row.is_none_or(|row| row == refused.row));
    own.map(|refused| &refused.why)
}

/// What there is to know of a line on a sign or a page besides what is seen there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Note<'a> {
    /// It has no room, so the map keeps its own words.
    Stays,
    /// The map keeps them for another reason.
    Refused(&'a SharedString),
    /// It is no longer than what the map had there, which has no room either: it gets in, and the game leaves out the
    /// rest.
    Cut,
    /// Nobody can say whether it has room.
    Unknown,
    /// It stands in so many places.
    Places(usize),
}

impl<'a> Note<'a> {
    fn of(found: &'a Found, row: Option<usize>) -> Option<Self> {
        let place = found.places.first()?;
        let shape = place.after.as_ref()?;
        match refusal(place, row) {
            Some(why) if reason([why.as_ref()]) == Reason::Length => return Some(Self::Stays),
            Some(why) => return Some(Self::Refused(why)),
            None => {}
        }
        match pair::fit(shape) {
            _ if pair::runs_over(shape, row) => Some(Self::Cut),
            Fit::Unknown => Some(Self::Unknown),
            _ => (found.count > 1).then_some(Self::Places(found.count)),
        }
    }
}

fn note(found: &Found, row: Option<usize>, cx: &App) -> Option<gpui::Div> {
    let p = cx.colors();
    let is_page = matches!(found.places.first()?.before, Shape::Book { .. });
    let (mark, tint, color, words) = match Note::of(found, row)? {
        Note::Stays => {
            let words = say::STAYS_UNLESS_SHORTER.say(cx);
            (Icon::Info, p.fg_muted, p.fg_2, words)
        }
        Note::Refused(why) => {
            let words = message(why, "", cx).unwrap_or_else(|| why.clone());
            (Icon::Alert, p.danger, p.danger, words)
        }
        Note::Cut => {
            let words = if is_page {
                say::PAGE_CUT
            } else {
                say::SIGN_CUT
            };
            (Icon::Info, p.fg_muted, p.fg_2, words.say(cx))
        }
        Note::Unknown => {
            let words = say::WIDTH_UNKNOWN.say(cx);
            (Icon::MonitorCheck, p.info, p.info, words)
        }
        Note::Places(many) => {
            let words = counted(say::SAME_TEXT, "n", many, cx);
            (Icon::MapPin, p.fg_muted, p.fg_2, words)
        }
    };
    Some(
        div()
            .flex()
            .items_center()
            .gap(px(7.))
            .min_w_0()
            .child(icon(mark, 16., tint))
            .child(text(words).size(14.).weight(470).wrap().color(color)),
    )
}

/// What it is, where it is and how large it is drawn.
fn bar(
    ix: Ix,
    shape: &Shape,
    place: &Stands,
    zoom: f32,
    refreshing: bool,
    cx: &App,
) -> impl IntoElement + use<> {
    let p = cx.colors();
    let values = lines_of(shape).iter().any(|line| {
        line.pieces
            .iter()
            .chain(&line.cut)
            .any(|piece| piece.value.is_some())
    });
    let mut about = stands(place, cx);
    if zoom >= 2. {
        about = match about.is_empty() {
            true => format!("{zoom}×"),
            false => format!("{about} {zoom}×"),
        };
    }
    div()
        .id(("look-about", ix))
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(7.))
        .min_w_0()
        .child(
            text(kind(shape, cx))
                .style(Type::NOTE)
                .semibold()
                .color(p.fg),
        )
        .when(!about.is_empty(), |bar| {
            bar.child(text(about).style(Type::KEY).ellipsis().color(p.fg_muted))
        })
        .when(place.after.is_none(), |bar| {
            bar.child(pill(words::NOT_TRANSLATED.say(cx), Mood::Plain))
        })
        .when(values, |bar| {
            bar.child(pill(say::IN_GAME_VALUE.say(cx), Mood::Info))
        })
        .when(refreshing, |bar| bar.child(spinner(12., p.fg_muted, cx)))
}

/// What has no room, right under what shows it.
fn over_bar(over: Over, faded: bool, cx: &App) -> gpui::Div {
    let p = cx.colors();
    let color = over.mood.color(p);
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(8.))
        .px(px(12.))
        .py(px(8.))
        .rounded_b(px(9.))
        .bg(over.mood.ground(p))
        .border_t_1()
        .border_color(p.line_soft)
        .when(faded, |bar| bar.opacity(0.48))
        .child(icon(Icon::Alert, 14., color))
        .child(text(over.words).style(Type::NOTE).bold().color(color))
        .children(over.stays.map(|stays| pill(stays, Mood::Danger)))
        .when(!over.why.is_empty(), |bar| {
            bar.child(
                text(over.why.join(" · "))
                    .style(Type::NOTE)
                    .wrap()
                    .color(p.fg_2),
            )
        })
}

fn stands(place: &Stands, cx: &App) -> String {
    let world = place.dimension.as_ref().map(|name| {
        let name = name.trim_start_matches("minecraft:");
        words::dimension(name, language(cx)).to_string()
    });
    let at = place.at.map(|[x, y, z]| format!("{x} {y} {z}"));
    let parts: Vec<_> = world.into_iter().chain(at).collect();
    match (&place.file, parts.is_empty()) {
        (Some(file), true) => match place.line {
            Some(line) => format!("{}:{line}", short(file)),
            None => short(file).to_owned(),
        },
        _ => parts.join(" "),
    }
}

fn kind(shape: &Shape, cx: &App) -> SharedString {
    let word = match shape {
        Shape::Sign { hanging, back, .. } => {
            let sign = if *hanging {
                say::HANGING_SIGN
            } else {
                say::SIGN
            };
            return match back {
                true => format!("{} · {}", sign.say(cx), say::SIGN_BACK.say(cx)).into(),
                false => sign.say(cx),
            };
        }
        Shape::Book { page: None, .. } => say::BOOK_COVER,
        Shape::Book { .. } => say::BOOK,
        Shape::Item { .. } => say::ITEM,
        Shape::Display { .. } => say::DISPLAY,
        Shape::Name { of, .. } => match of {
            Named::Entity => say::ENTITY_NAME,
            Named::Container => say::CONTAINER_NAME,
            Named::Map => say::MAP_NAME,
        },
        Shape::Chat { .. } => say::CHAT,
        Shape::Title { .. } => say::TITLE,
        Shape::ActionBar { .. } => say::ACTION_BAR,
        Shape::BossBar { .. } => say::BOSS_BAR,
        Shape::Sidebar { .. } => say::SIDEBAR,
        Shape::Dialog { .. } => say::DIALOG,
        Shape::Advancement { .. } => say::ADVANCEMENT,
        Shape::Tooltip { .. } => say::TOOLTIP,
        Shape::Text { .. } => say::GAME_TEXT,
    };
    word.say(cx)
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, from_str, from_value};

    use super::*;

    /// How the sign and the page of the sample look whose translations have no room.
    fn too_long() -> [Found; 2] {
        let looks: Value = from_str(include_str!("../../fixtures/looks.json")).unwrap();
        let of = |key: &str| {
            let mut rows = looks["rows"].as_array().unwrap().iter();
            let row = rows.find(|row| row["id"]["key"] == key).unwrap();
            from_value(row["look"].clone()).unwrap()
        };
        [of("-91_42_-37.front"), of("runas_notebook.page.1")]
    }

    /// Only a line the map can't take keeps the original. One that is no longer than the original gets in, though the
    /// game cuts it too.
    #[test]
    fn what_becomes_of_a_line_without_room_is_what_the_copy_does_with_it() {
        for mut found in too_long() {
            assert_eq!(Note::of(&found, Some(0)), Some(Note::Stays));
            // It is the other line of the sign that has none.
            assert_eq!(Note::of(&found, Some(1)), None);

            let refused = std::mem::take(&mut found.places[0].refused);
            assert_eq!(Note::of(&found, Some(0)), Some(Note::Cut));
            assert_eq!(Note::of(&found, Some(1)), None);

            let why: SharedString = "text breaks the line; it must stay on one line".into();
            found.places[0].refused = refused
                .into_iter()
                .map(|refused| crate::data::look::Refused {
                    why: why.clone(),
                    ..refused
                })
                .collect();
            assert_eq!(Note::of(&found, Some(0)), Some(Note::Refused(&why)));
        }
    }

    #[test]
    fn a_line_that_has_room_says_in_how_many_places_it_stands() {
        let [mut found, _] = too_long();
        let place = &mut found.places[0];
        place.refused.clear();
        place.after = Some(place.before.clone());
        assert_eq!(Note::of(&found, Some(0)), None);
        found.count = 7;
        assert_eq!(Note::of(&found, Some(0)), Some(Note::Places(7)));
    }
}
