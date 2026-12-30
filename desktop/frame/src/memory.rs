//! How much memory games get: the same panel for all packs and for one of them. It can be left to moru, set on the bar, or
//! typed.

mod words;

use std::rc::Rc;

use gpui::{
    App, AppContext as _, Context, Entity, Focusable as _, IntoElement, ParentElement, Render,
    SharedString, Styled, Subscription, WeakEntity, Window, div, prelude::FluentBuilder, px,
};
use moru_ui::{
    Colors, Field, FieldEvent, Icon, Room, Type, icon, is_short, one_of, plate, range, setting,
    settings, text,
};

use crate::{Shell, scope, words::KEPT};

/// What there is to know about it, in gigabytes.
#[derive(Clone, Debug, PartialEq)]
pub struct Memory {
    /// What somebody has said. None: as much as the mods need.
    pub set: Option<u32>,
    /// What the mods need: the least and the most among all packs, or twice the same for one. None as long as nobody has
    /// counted them.
    pub needs: Option<(u32, u32)>,
    /// What a game can have while everything else still runs well.
    pub enough: u32,
    /// What the computer has.
    pub whole: u32,
    /// The one pack this is about. None: all that have nothing of their own.
    pub pack: Option<OfPack>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct OfPack {
    pub name: SharedString,
    pub mods: Option<usize>,
    /// It doesn't go by what is set for all packs.
    pub is_own: bool,
}

/// What somebody wants.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wanted {
    /// As much as the mods need.
    ByMods,
    Gigabytes(u32),
    /// What is set for all packs.
    Usual,
}

type Keep = Rc<dyn Fn(Wanted, &mut Window, &mut App)>;

pub struct MemoryPanel {
    known: Memory,
    /// Where it stands while it is dragged or typed, until that is kept.
    at: Option<u32>,
    number: Entity<Field>,
    keep: Keep,
    shell: WeakEntity<Shell>,
    _watch: [Subscription; 2],
}

type Cx<'a> = Context<'a, MemoryPanel>;

impl MemoryPanel {
    pub fn new(
        known: Memory,
        shell: WeakEntity<Shell>,
        keep: impl Fn(Wanted, &mut Window, &mut App) + 'static,
        window: &mut Window,
        cx: &mut Cx,
    ) -> Self {
        let hint = words::NUMBER.say(cx);
        let number = cx.new(|cx| Field::new("memory-number", hint, window, cx).number("GB"));
        let watch = [
            cx.subscribe_in(&number, window, |panel, _, event, window, cx| match event {
                FieldEvent::Changed => panel.follow_number(cx),
                FieldEvent::Submitted => panel.keep_number(window, cx),
            }),
            cx.on_blur(&number.focus_handle(cx), window, Self::keep_number),
        ];
        let mut panel = Self {
            known,
            at: None,
            number,
            keep: Rc::new(keep),
            shell,
            _watch: watch,
        };
        panel.show_number(cx);
        panel
    }

    /// What stands in its place until it is known what the computer has.
    pub fn waiting(cx: &App) -> impl IntoElement + use<> {
        settings(vec![
            setting(words::MEMORY.say(cx)).what_for(words::BY_MODS.say(cx)),
        ])
    }

    /// Tells it how things are now.
    pub fn know(&mut self, known: Memory, cx: &mut Cx) {
        if self.known != known {
            self.known = known;
            self.at = None;
            self.show_number(cx);
            cx.notify();
        }
    }

    /// Where it stands without anybody touching it.
    fn stands(&self) -> Option<u32> {
        let needs = self.known.needs.map(|(_, most)| most);
        self.known.set.or(needs)
    }

    /// Packs that need different sizes are shown by the stretch these make up.
    fn stretch(&self) -> Option<(u32, u32)> {
        let is_by_mods = self.known.set.is_none() && self.at.is_none();
        let needs = self.known.needs.filter(|(least, most)| least < most);
        needs.filter(|_| is_by_mods)
    }

    fn show_number(&mut self, cx: &mut Cx) {
        let number = self.at.or(self.stands());
        let words = number.map(|number| number.to_string()).unwrap_or_default();
        self.number
            .update(cx, |field, cx| field.set_words(words, cx));
    }

    fn typed(&self, cx: &App) -> Option<u32> {
        let typed: u32 = self.number.read(cx).words().trim().parse().ok()?;
        (1..=self.known.whole).contains(&typed).then_some(typed)
    }

    /// The bar goes along with what is typed.
    fn follow_number(&mut self, cx: &mut Cx) {
        let typed = self.typed(cx);
        if typed.is_some() && typed != self.at.or(self.stands()) {
            self.at = typed;
            cx.notify();
        }
    }

    fn keep_number(&mut self, window: &mut Window, cx: &mut Cx) {
        let stands = self.stands();
        let is_as_before = match stands {
            Some(stands) => self.number.read(cx).words().trim() == stands.to_string(),
            None => self.number.read(cx).words().trim().is_empty(),
        };
        match self.typed(cx) {
            _ if is_as_before => {}
            Some(typed) => return self.set(typed, window, cx),
            None => {
                let whole = self.known.whole;
                self.say(words::bounds(whole, cx), cx);
            }
        }
        self.at = None;
        self.show_number(cx);
        cx.notify();
    }

    fn drag(&mut self, to: u32, cx: &mut Cx) {
        self.at = Some(to);
        self.show_number(cx);
        cx.notify();
    }

    fn set(&mut self, gigabytes: u32, window: &mut Window, cx: &mut Cx) {
        self.drag(gigabytes, cx);
        if self.known.set != Some(gigabytes) {
            let pack = self.known.pack.as_ref().map(|pack| &pack.name);
            self.say(words::kept(pack, gigabytes, cx), cx);
            self.hand_on(Wanted::Gigabytes(gigabytes), window, cx);
        }
    }

    fn turn(&mut self, by_hand: bool, window: &mut Window, cx: &mut Cx) {
        if !by_hand {
            return self.give_up(Wanted::ByMods, window, cx);
        }
        if let Some(stands) = self.stands() {
            self.set(stands, window, cx);
        }
        // The number is what one mostly goes on to.
        self.number
            .update(cx, |field, cx| field.take_all(window, cx));
    }

    fn give_up(&mut self, for_that: Wanted, window: &mut Window, cx: &mut Cx) {
        self.at = None;
        self.say(KEPT.say(cx), cx);
        self.hand_on(for_that, window, cx);
    }

    fn hand_on(&self, wanted: Wanted, window: &mut Window, cx: &mut Cx) {
        let keep = self.keep.clone();
        // It leads back here with what is known then.
        window.defer(cx, move |window, cx| keep(wanted, window, cx));
    }

    fn say(&self, words: SharedString, cx: &mut Cx) {
        let shell = self.shell.clone();
        cx.defer(move |cx| {
            shell.update(cx, |shell, cx| shell.say(words, cx)).ok();
        });
    }

    /// Why it is as much as it is.
    fn reason(&self, cx: &App) -> SharedString {
        let is_by_mods = self.known.set.is_none();
        let needs = self.known.needs.map(|(_, most)| most);
        let Some(pack) = &self.known.pack else {
            return match is_by_mods {
                true => words::BY_MODS.say(cx),
                false => words::FOR_ALL.say(cx),
            };
        };
        match (pack.mods, needs) {
            (Some(mods), Some(needs)) if is_by_mods => words::of_mods(mods, needs, cx),
            (Some(mods), Some(needs)) => words::advice(mods, needs, cx),
            _ => words::BY_MODS.say(cx),
        }
    }

    fn head(&self, window: &mut Window, cx: &mut Cx) -> impl IntoElement + use<> {
        let (is_tight, is_low) = (Room::of(window).is_compact(), is_short(window));
        let is_own = self.known.pack.as_ref().map(|pack| pack.is_own);
        let whose = is_own.map(|is_own| {
            let give_up =
                cx.listener(|panel, _, window, cx| panel.give_up(Wanted::Usual, window, cx));
            scope("memory-usual", is_own, give_up, window, cx)
        });
        let (size, height) = if is_low { (13., 18.) } else { (14., 20.) };
        let reason = text(self.reason(cx)).style(Type::of(size, 430, height));
        let about = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .gap(px(2.))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_x(px(8.))
                    .child(text(words::MEMORY.say(cx)).style(Type::ROW))
                    .children(whose),
            )
            .child(reason.wrap().color(cx.colors().fg_2));
        let shown = match self.stretch() {
            Some((least, most)) => text(words::from_to(least, most, cx))
                .style(Type::of(15., 620, 22.))
                .tabular()
                .into_any_element(),
            None => div()
                .w(px(92.))
                .child(self.number.clone())
                .into_any_element(),
        };
        let sides = vec![
            (false, words::BY_ITSELF.say(cx)),
            (true, words::BY_HAND.say(cx)),
        ];
        let is_by_hand = self.known.set.is_some() || self.at.is_some();
        let turn = cx.processor(|panel: &mut Self, by_hand: bool, window, cx| {
            panel.turn(by_hand, window, cx)
        });
        div()
            .flex()
            .items_center()
            .gap(px(if is_tight { 11. } else { 18. }))
            .px(px(if is_tight { 14. } else { 17. }))
            .pt(px(15.))
            .pb(px(if is_low { 7. } else { 11. }))
            .child(about)
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(8.))
                    .child(shown)
                    .child(one_of("memory-by", sides, is_by_hand, turn, cx)),
            )
    }

    fn axis(&self, window: &mut Window, cx: &mut Cx) -> impl IntoElement + use<> {
        let (is_tight, is_low) = (Room::of(window).is_compact(), is_short(window));
        let Memory { enough, whole, .. } = self.known;
        let marks = marks(whole).into_iter();
        let marks = marks.map(|mark| (mark, words::mark(mark, cx))).collect();
        let stands = self.at.or(self.stands()).unwrap_or(1);
        let bar = range("memory", words::MEMORY.say(cx), stands, (1, whole, 1))
            .wide()
            .enough(enough)
            .marks(marks)
            .says(words::enough(enough, cx), words::whole(whole, cx))
            .on_drag(cx.processor(|panel: &mut Self, to: u32, _, cx| panel.drag(to, cx)))
            .on_change(
                cx.processor(|panel: &mut Self, to: u32, window, cx| panel.set(to, window, cx)),
            );
        let bar = match self.stretch() {
            Some((least, most)) => bar.by_itself(least, most),
            None => bar,
        };
        div()
            // Half of its knob is beside its track.
            .mx(px(if is_tight { 17. } else { 25. }))
            .mt(px(if is_low { 0. } else { 4. }))
            .pb(px(if is_low { 7. } else { 13. }))
            .child(bar)
    }

    fn help(&self, window: &Window, cx: &App) -> impl IntoElement + use<> {
        let stands = self.at.or(self.stands());
        let is_much =
            self.stretch().is_none() && stands.is_some_and(|stands| stands > self.known.enough);
        let help = match self.known.set.is_some() || self.at.is_some() {
            true => words::WHY,
            false => words::SWITCHES,
        };
        let (top, bottom) = match is_short(window) {
            true => (6., 6.),
            false => (9., 11.),
        };
        let line = |words: SharedString| text(words).style(Type::of(14., 430, 20.)).wrap();
        let p = cx.colors();
        div()
            .flex()
            .items_center()
            .gap(px(8.))
            .px(px(17.))
            .pt(px(top))
            .pb(px(bottom))
            .border_t_1()
            .border_color(p.line)
            .child(icon(Icon::Info, 16., p.ok))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(line(help.say(cx)).color(p.fg_2)),
            )
            .when(is_much, |help| {
                help.child(line(words::MUCH.say(cx)).color(p.warn))
            })
    }
}

impl Render for MemoryPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Cx) -> impl IntoElement {
        plate(cx)
            .child(self.head(window, cx))
            .child(self.axis(window, cx))
            .child(self.help(window, cx))
    }
}

/// The numbers under the bar: closer to each other where most packs are, and never so many that one can't press them.
fn marks(whole: u32) -> Vec<u32> {
    let step = (whole.div_ceil(32) * 2).next_power_of_two();
    let small = (1..=6).map(|at| at * step);
    let large = (4..).map(|at| at * step * 2);
    let mut marks: Vec<_> = small
        .chain(large)
        .take_while(|mark| *mark < whole)
        .collect();
    // The last one is what the computer has, and needs room for itself.
    if marks.last().is_some_and(|last| whole - last < step) {
        marks.pop();
    }
    marks.push(whole);
    marks
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_computer_has_marks_that_can_be_pressed() {
        assert_eq!(marks(8), [2, 4, 6, 8]);
        assert_eq!(marks(16), [2, 4, 6, 8, 10, 12, 16]);
        assert_eq!(marks(32), [2, 4, 6, 8, 10, 12, 16, 20, 24, 28, 32]);
        assert_eq!(marks(64), [4, 8, 12, 16, 20, 24, 32, 40, 48, 56, 64]);
        // What is left where the graphics have taken some of it.
        assert_eq!(marks(15), [2, 4, 6, 8, 10, 12, 15]);
        assert_eq!(marks(13), [2, 4, 6, 8, 10, 13]);
        for whole in 2..=256 {
            let marks = marks(whole);
            let closest = marks.windows(2).map(|two| two[1] - two[0]).min();
            // Each is 32 wide, on a bar that has 640 at the least.
            let is_wide = closest.unwrap_or(whole) * 640 >= 32 * (whole - 1);
            assert!(is_wide, "{whole}: {marks:?}");
        }
    }
}
