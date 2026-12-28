//! What the window shows as long as the folder with the packs isn't open: it may be on a disk that sleeps, or that isn't in.

use std::{path::Path, time::Duration};

use gpui::{
    Context, IntoElement, ParentElement, Render, SharedString, Styled, Task, Window, div, px,
};
use moru_frame::Word;
use moru_ui::{Colors, Icon, Type, button, icon, spinner, text};

const OPENING: Word = Word("모드팩 폴더를 열고 있어요", "Opening the modpack folder");
const CLOSED: Word = Word(
    "모드팩 폴더를 열지 못했어요",
    "We couldn’t open the modpack folder",
);
const AGAIN: Word = Word("모루 다시 켜기", "Restart moru");
/// What is there sooner needs no words.
const SOON: Duration = Duration::from_millis(400);

pub struct Folder {
    path: SharedString,
    state: State,
}

enum State {
    Opens(#[expect(dead_code)] Task<()>),
    TakesLong,
    Closed(SharedString),
}

impl Folder {
    pub fn new(path: &Path, cx: &mut Context<Self>) -> Self {
        let wait = cx.spawn(async move |folder, cx| {
            cx.background_executor().timer(SOON).await;
            folder.update(cx, Self::takes_long).ok();
        });
        Self {
            path: path.display().to_string().into(),
            state: State::Opens(wait),
        }
    }

    fn takes_long(&mut self, cx: &mut Context<Self>) {
        if let State::Opens(_) = self.state {
            self.state = State::TakesLong;
            cx.notify();
        }
    }

    pub fn stays_closed(&mut self, why: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.state = State::Closed(why.into());
        cx.notify();
    }
}

impl Render for Folder {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.colors();
        let middle = div().size_full().flex().items_center().justify_center();
        let column = div().flex().flex_col().max_w(px(560.)).px(px(24.));
        let note = |words: &SharedString| {
            text(words.clone())
                .style(Type::BODY)
                .size(15.)
                .wrap()
                .color(p.fg_muted)
        };
        match &self.state {
            State::Opens(_) => middle,
            State::TakesLong => {
                let title = text(OPENING.say(cx)).style(Type::SECTION).size(20.);
                let words = column.items_center().gap(px(10.));
                let words = words.child(spinner(20., p.cream, cx));
                middle.child(words.child(title.semibold()).child(note(&self.path)))
            }
            State::Closed(why) => {
                let again = button("again", AGAIN.say(cx)).primary().large();
                let title = text(CLOSED.say(cx)).style(Type::SECTION).size(28.).bold();
                let mark = icon(Icon::Folder, 35., p.warn);
                let words = column.w_full().items_start().child(mark);
                let words = words.child(div().mt(px(18.)).child(title.wrap()));
                let words = words.child(div().mt(px(7.)).child(note(&self.path)));
                let why = text(why.clone()).style(Type::SMALL).wrap();
                let words = words.child(div().mt(px(4.)).child(why.color(p.fg_subtle)));
                let again = again.on_click(|_, _, cx| cx.restart());
                middle.child(words.child(div().mt(px(24.)).child(again)))
            }
        }
    }
}
