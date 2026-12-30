//! What playing looks like: pictures of the packs that are here, and where those are few, of some that many play.

use std::ops::Range;

use gpui::{
    AnyElement, App, Div, IntoElement, ParentElement, Pixels, SharedString, Size, Styled, Window,
    div, px, size,
};
use moru_frame::stage::{Scene, Sights};
use moru_home::data::{Face, Library, Pack};
use moru_ui::{Colors, picture};

use crate::{data::Here, found::in_order};

/// Two lines of three.
const LINE: usize = 3;
pub const COUNT: usize = LINE * 2;
const GAP: f32 = 8.;
const RADIUS: f32 = 6.;
/// How high an icon is at most that has too few pixels for a whole tile.
const EMBLEM: u32 = 96;

struct Tile {
    /// Which pack it is of.
    of: SharedString,
    shows: Shows,
}

enum Shows {
    Scene(Scene),
    /// In the middle of its own colours.
    Icon(SharedString),
}

/// The pictures that are shown. One that is stays: none turns into another under anybody's eyes.
#[derive(Default)]
pub struct Tiles([Option<Tile>; COUNT]);

impl Tiles {
    /// Fills the empty ones with what has come.
    pub fn follow(&mut self, library: &Library, here: &Here) {
        let is_full = self.0.iter().all(Option::is_some);
        // Before all are found nobody knows which was played last.
        if is_full || library.looking {
            return;
        }
        let packs = in_order(library);
        let own = packs.len().min(COUNT);
        for pack in &packs {
            if let Some(scene) = wide(pack) {
                self.add(pack.key(), Shows::Scene(scene), 0..own);
            }
        }
        // Better ones may still be on their way.
        if here.is_dressed {
            for pack in &packs {
                self.add(pack.key(), other(pack), 0..own);
            }
        }
        for art in &here.popular {
            let shows = Shows::Scene(Scene::Picture(art.clone()));
            self.add(&art.path, shows, own..COUNT);
        }
    }

    /// Into the first of these places that is empty, unless there is one of the same pack.
    fn add(&mut self, of: &SharedString, shows: Shows, among: Range<usize>) {
        if self.0.iter().flatten().any(|tile| tile.of == *of) {
            return;
        }
        if let Some(place) = self.0[among].iter_mut().find(|tile| tile.is_none()) {
            let of = of.clone();
            *place = Some(Tile { of, shows });
        }
    }

    /// `room` wide.
    pub fn draw(&self, room: f32, window: &Window, cx: &App) -> Div {
        let width = (room - GAP * (LINE - 1) as f32) / LINE as f32;
        let made = size(px(width), px(width / 1.6));
        let ground = cx.colors().surface;
        let tile = |tile: &Option<Tile>| {
            let art = tile.as_ref().map(|tile| tile.draw(made, window, cx));
            div()
                .flex_none()
                .w(made.width)
                .h(made.height)
                .rounded(px(RADIUS))
                .bg(ground)
                .children(art)
        };
        let lines = self.0.chunks(LINE);
        let lines = lines.map(|line| div().flex().gap(px(GAP)).children(line.iter().map(tile)));
        div().flex().flex_col().gap(px(GAP)).children(lines)
    }

    #[cfg(test)]
    pub fn all(&self) -> [Option<&str>; COUNT] {
        self.0.each_ref().map(|tile| Some(&*tile.as_ref()?.of))
    }
}

impl Tile {
    fn draw(&self, made: Size<Pixels>, window: &Window, cx: &App) -> AnyElement {
        let filled = |path: &SharedString| {
            picture(path.clone())
                .made_for(made)
                .round(RADIUS)
                .size_full()
        };
        match &self.shows {
            // Cut, however wide it is: small and among others, soft bands over it and under it would look like a mistake.
            Shows::Scene(Scene::Picture(art)) => filled(&art.path)
                .focus(art.focus.0, art.focus.1)
                .into_any_element(),
            Shows::Scene(scene) => scene.cover(RADIUS, made, 1., window, cx),
            Shows::Icon(path) => filled(path).grounded(EMBLEM).into_any_element(),
        }
    }
}

/// A picture that fills a tile.
fn wide(pack: &Pack) -> Option<Scene> {
    pack.faces().find_map(|face| match face {
        Face::Scene(scene) => Some(scene),
        Face::Icon(_) | Face::Name => None,
    })
}

/// What stands for a pack that has no such picture.
fn other(pack: &Pack) -> Shows {
    if let Some(icon) = &pack.icon {
        return Shows::Icon(icon.path.clone());
    }
    let name = Sights {
        name: &pack.name,
        ..Sights::default()
    };
    Shows::Scene(Scene::all(&name)[0].clone())
}
