//! What all parts of the settings have in common: the list of them at the left, and at the right the name of the one that is
//! open with what can be set in it.

use gpui::{
    AnyElement, App, InteractiveElement, IntoElement, ParentElement, RenderOnce, ScrollHandle,
    SharedString, StatefulInteractiveElement, Styled, WeakEntity, Window, accesskit::Role, div,
    prelude::FluentBuilder, px,
};
use moru_ui::{
    Breadth, Colors, Icon, RAIL, Room, Touch, Type, button, icon, is_short, pressable, scroll, text,
};

use crate::{
    Place, Shell, is_korean,
    starting::Line,
    words::{self, Word},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Section {
    /// How games start.
    #[default]
    Game,
    /// The same, at a line that a game didn't start with.
    Mend(Line),
    /// What runs them. Only somebody who knows about it looks for it.
    Java,
    /// Where everything is, and how it comes.
    Files,
    /// How new translations are made.
    Translating,
    /// What makes them.
    Ais,
    /// moru itself.
    Program,
}

const LEAVE: Word = Word("설정 나가기", "Exit settings");
const FILES: Word = Word("파일과 받기", "Files & downloads");
const AIS: Word = Word("AI 연결", "AI connections");
const ACCOUNTS: Word = Word("계정", "Accounts");

const JAVA: Word = Word("자바", "Java");

const PARTS: [(Place, Icon, Word); 7] = [
    (Place::Settings(Section::Game), Icon::Play, words::GAME),
    (Place::Settings(Section::Java), Icon::Coffee, JAVA),
    (Place::Settings(Section::Files), Icon::Folder, FILES),
    (
        Place::Settings(Section::Translating),
        Icon::Languages,
        words::TRANSLATION,
    ),
    (Place::Settings(Section::Ais), Icon::Monitor, AIS),
    (Place::Accounts, Icon::User, ACCOUNTS),
    (
        Place::Settings(Section::Program),
        Icon::Settings,
        words::GENERAL,
    ),
];

/// One part of the settings.
#[derive(IntoElement)]
pub struct AmongSettings {
    here: Place,
    shell: WeakEntity<Shell>,
    handle: ScrollHandle,
    title: SharedString,
    note: Option<SharedString>,
    beside: Option<AnyElement>,
    for_experts: bool,
    parts: Vec<AnyElement>,
}

/// The part `here`, which `title` names, as a whole screen.
pub fn among_settings(
    here: Place,
    shell: &WeakEntity<Shell>,
    handle: &ScrollHandle,
    title: impl Into<SharedString>,
) -> AmongSettings {
    AmongSettings {
        here,
        shell: shell.clone(),
        handle: handle.clone(),
        title: title.into(),
        note: None,
        beside: None,
        for_experts: false,
        parts: Vec::new(),
    }
}

impl AmongSettings {
    /// Whether what most people never need is unfolded. Then it is in the list of every part: if it went with the next one,
    /// that would jump away from under the pointer.
    pub fn for_experts(mut self, is_open: bool) -> Self {
        self.for_experts = is_open;
        self
    }
    /// What all of it goes for, under its name.
    pub fn note(mut self, words: impl Into<SharedString>) -> Self {
        self.note = Some(words.into());
        self
    }
    /// What can be done with all of it, at the other end of its name.
    pub fn beside(mut self, beside: impl IntoElement) -> Self {
        self.beside = Some(beside.into_any_element());
        self
    }
}

impl ParentElement for AmongSettings {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.parts.extend(elements);
    }
}

impl RenderOnce for AmongSettings {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let is_compact = Room::of(window).is_compact();
        let is_short = is_short(window);
        let wide = Breadth::Settings.of(window);
        // In a wide window its marks stand under the logo.
        let (width, before, behind) = match (wide, is_compact) {
            (Some(_), _) => (RAIL, 24., 12.),
            (None, false) => (192., 10., 10.),
            (None, true) => (166., 10., 10.),
        };
        let java = Place::Settings(Section::Java);
        let has_java = self.for_experts || self.here == java;
        let shown = PARTS.into_iter();
        let shown = shown.filter(|(place, ..)| has_java || *place != java);
        let entries: Vec<_> = shown
            .map(|(place, mark, word)| {
                let on = place == self.here;
                entry(place, mark, word.say(cx), on, &self.shell, window, cx).into_any_element()
            })
            .collect();
        let shell = self.shell.clone();
        let leave = button("leave-settings", LEAVE.say(cx))
            .in_row()
            .ghost()
            .icon(Icon::ArrowLeft)
            .on_click(move |_, window, cx| {
                shell.update(cx, |shell, cx| shell.back(window, cx)).ok();
            });
        let p = cx.colors();
        let rail = div()
            .id("rail")
            .role(Role::TabList)
            .aria_label(words::SETTINGS.say(cx))
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(3.))
            .w(px(width))
            .h_full()
            .pl(px(before))
            .pr(px(behind))
            .py(px(14.))
            .bg(p.bg_deep)
            .border_r_1()
            .border_color(p.line)
            .child(div().flex().mb(px(7.)).child(leave))
            .children(entries);

        let (top, sides, bottom) = match (is_compact, is_short) {
            (false, false) => (22., 26., 46.),
            (false, true) => (13., 26., 46.),
            (true, false) => (17., 18., 42.),
            (true, true) => (13., 18., 42.),
        };
        let (sides, most) = match wide {
            Some((left, width)) => (left - RAIL, width),
            None => (sides, 880.),
        };
        let (title, below, gap) = match is_short {
            true => (Type::of(22., 690, 28.), 11., 10.),
            false => (Type::of(24., 690, 31.), 17., 14.),
        };
        let head = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(16.))
            .min_h(px(45.))
            .mb(px(below))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        text(self.title)
                            .style(Type {
                                tracking: -0.02,
                                ..title
                            })
                            .wrap()
                            .color(p.fg),
                    )
                    .children(self.note.map(|note| {
                        div().mt(px(4.)).child(
                            text(note)
                                .style(Type::of(14., 400, 20.))
                                .wrap()
                                .color(p.fg_2),
                        )
                    })),
            )
            .children(self.beside.map(|beside| div().flex_none().child(beside)));
        let page = scroll("part", &self.handle).child(
            div()
                .flex()
                .flex_col()
                .w_full()
                .max_w(px(most + sides * 2.))
                .px(px(sides))
                .pt(px(top))
                .pb(px(bottom))
                .child(head)
                .child(div().flex().flex_col().gap(px(gap)).children(self.parts)),
        );
        div()
            .flex()
            .size_full()
            .child(rail)
            .child(div().flex_1().min_w_0().h_full().child(page))
    }
}

fn entry(
    place: Place,
    mark: Icon,
    word: SharedString,
    on: bool,
    shell: &WeakEntity<Shell>,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement + use<> {
    let id = SharedString::from(format!("to-{place:?}"));
    let touch = Touch::on(id.clone(), window, cx);
    let shell = shell.clone();
    let p = cx.colors();
    let (ground, color) = match on {
        true => (p.surface_2, p.fg),
        false => (touch.shade(p.bg_deep, p.surface), touch.shade(p.fg_2, p.fg)),
    };
    // English takes more room for the same.
    let (letters, line, sides, gap) = match (Room::of(window).is_compact(), is_korean(cx)) {
        (false, true) => (15., 22., 12., 10.),
        (false, false) => (14., 22., 10., 8.),
        (true, true) => (14., 18., 8., 7.),
        (true, false) => (13., 18., 6., 6.),
    };
    pressable(id, word.clone(), &touch, cx)
        .role(Role::Tab)
        .aria_selected(on)
        .on_click(move |_, window, cx| {
            let place = place.clone();
            shell
                .update(cx, |shell, cx| shell.go(place, window, cx))
                .ok();
        })
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(gap))
        .min_h(px(37.))
        .px(px(sides))
        .rounded(px(6.))
        .bg(ground)
        .when(on, |entry| {
            entry.child(
                div()
                    .absolute()
                    .left_0()
                    .top(px(9.))
                    .bottom(px(9.))
                    .w(px(3.))
                    .rounded(px(3.))
                    .bg(p.cream),
            )
        })
        .child(icon(mark, 16., color))
        .child(
            div().flex_1().min_w_0().child(
                text(word)
                    .style(Type::of(letters, if on { 660 } else { 550 }, line))
                    .wrap()
                    .color(color),
            ),
        )
        .children(touch.ring_inside(6., cx))
}
