//! One out of several, `.c-select`: a field that shows what is chosen, and under it a list that opens over everything.

use std::{
    rc::Rc,
    time::{Duration, Instant},
};

use gpui::{
    AnyElement, App, AvailableSpace, Bounds, ElementId, Entity, InteractiveElement, IntoElement,
    KeyBinding, KeyDownEvent, ParentElement, Pixels, RenderOnce, ScrollHandle, SharedString, Size,
    StatefulInteractiveElement, Styled, Window, accesskit::Role, actions, canvas, div, point,
    prelude::FluentBuilder, px, size,
};

use crate::{
    color::Colors,
    drawer::{covers, shadow},
    icon::{Icon, icon},
    page::scroll,
    text::{Type, text},
    touch::Touch,
};

actions!(select, [Up, Down, First, Last, Take, Close]);

pub(crate) fn init(cx: &mut App) {
    let (on, open) = (Some("Select"), Some("Select && open"));
    cx.bind_keys([
        KeyBinding::new("up", Up, on),
        KeyBinding::new("down", Down, on),
        KeyBinding::new("home", First, open),
        KeyBinding::new("end", Last, open),
        KeyBinding::new("enter", Take, open),
        KeyBinding::new("space", Take, open),
        KeyBinding::new("escape", Close, open),
    ]);
}

type Choose = Rc<dyn Fn(usize, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct Select {
    id: ElementId,
    name: SharedString,
    options: Rc<[SharedString]>,
    chosen: Option<usize>,
    hint: SharedString,
    width: Option<f32>,
    height: f32,
    style: Type,
    large: bool,
    disabled: bool,
    choose: Option<Choose>,
}

/// `name` is what a screen reader says; `chosen` is a place among the options.
pub fn select(
    id: impl Into<ElementId>,
    name: impl Into<SharedString>,
    options: Vec<SharedString>,
    chosen: Option<usize>,
) -> Select {
    Select {
        id: id.into(),
        name: name.into(),
        options: options.into(),
        chosen,
        hint: SharedString::default(),
        width: None,
        height: HEIGHT,
        style: LABEL,
        large: false,
        disabled: false,
        choose: None,
    }
}

impl Select {
    /// Without one it is as wide as its widest option, as in a browser.
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }
    /// On a form, under a field of the same kind and like it.
    pub fn large(mut self) -> Self {
        self.height = 42.;
        self.style = Type {
            tabular: true,
            ..Type::BODY
        };
        self.large = true;
        self
    }
    /// Smaller than most, where a narrow window leaves less room.
    pub fn lettering(mut self, size: f32) -> Self {
        self.style = Type {
            tabular: true,
            ..Type::of(size, LABEL.weight, 20.)
        };
        self
    }
    /// Shown while nothing is chosen.
    pub fn hint(mut self, hint: impl Into<SharedString>) -> Self {
        self.hint = hint.into();
        self
    }
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
    pub fn on_choose(mut self, choose: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.choose = Some(Rc::new(choose));
        self
    }
}

const LABEL: Type = Type {
    tabular: true,
    ..Type::of(14., 530, 20.)
};
const HEIGHT: f32 = 34.;
const ROW: f32 = 32.;
/// Around the rows, its edge included.
const FRAME: f32 = 7.;
/// Half a row is cut off when there are more than fit, which shows that there are.
const MOST: f32 = ROW * 10.5 + FRAME;
const GAP: f32 = 4.;
/// How long a pause between two letters may be for them to belong to one word.
const PAUSE: Duration = Duration::from_millis(900);

/// The open list, or what is left of it.
#[derive(Default)]
struct List {
    open: bool,
    /// The row the keys and the pointer are at. None until there is one.
    at: Option<usize>,
    scroll: ScrollHandle,
    typed: String,
    typed_at: Option<Instant>,
}

impl List {
    fn open(&mut self, chosen: Option<usize>) {
        *self = Self {
            open: true,
            at: chosen,
            ..Self::default()
        };
        self.show();
    }

    fn go(&mut self, at: usize) {
        self.at = Some(at);
        self.show();
    }

    /// Brings the row it is at into sight.
    fn show(&mut self) {
        let top = px(self.at.unwrap_or(0) as f32 * ROW);
        let seen = self.scroll.bounds().size.height;
        let hidden = match seen > px(0.) {
            true => (-self.scroll.offset().y).min(top).max(top + px(ROW) - seen),
            // Not drawn yet: somewhere near the middle.
            false => (top - px(ROW * 4.)).max(px(0.)),
        };
        self.scroll.set_offset(point(px(0.), -hidden));
    }

    /// Goes to what begins with the letters typed one after the other.
    fn type_letter(&mut self, letter: &str, options: &[SharedString], now: Instant) {
        let goes_on = self
            .typed_at
            .is_some_and(|before| now.duration_since(before) < PAUSE);
        self.typed_at = Some(now);
        let next = self.at.map_or(0, |at| at + 1);
        let letter = letter.to_lowercase();
        let word = goes_on.then(|| format!("{}{letter}", self.typed));
        let found = word
            .and_then(|word| Some((find(options, &word, self.at.unwrap_or(0))?, word)))
            // The letter begins another word, or it is the same one again for the next row.
            .or_else(|| Some((find(options, &letter, next)?, letter)));
        if let Some((found, word)) = found {
            self.typed = word;
            self.go(found);
        }
    }
}

/// The first option from `from` on, and around from the top again, that begins with `typed`.
fn find(options: &[SharedString], typed: &str, from: usize) -> Option<usize> {
    let begins = |by: &dyn Fn(&str) -> bool| {
        (0..options.len())
            .map(|ix| (from + ix) % options.len())
            .find(|ix| by(&options[*ix].to_lowercase()))
    };
    begins(&|option| option.starts_with(typed)).or_else(|| {
        // Without an input method a Korean keyboard sends the letters printed beside its own.
        let first: Vec<_> = typed.chars().map(consonant).collect::<Option<_>>()?;
        begins(&|option| {
            let mut letters = option.chars().map(consonant_of);
            first
                .iter()
                .all(|first| letters.next() == Some(Some(*first)))
        })
    })
}

/// The consonants a syllable can begin with, in the order of the alphabet.
const CONSONANTS: [char; 19] = [
    'ㄱ', 'ㄲ', 'ㄴ', 'ㄷ', 'ㄸ', 'ㄹ', 'ㅁ', 'ㅂ', 'ㅃ', 'ㅅ', 'ㅆ', 'ㅇ', 'ㅈ', 'ㅉ', 'ㅊ', 'ㅋ',
    'ㅌ', 'ㅍ', 'ㅎ',
];

/// The consonant that is on a key.
fn consonant(key: char) -> Option<char> {
    if CONSONANTS.contains(&key) {
        return Some(key);
    }
    match key {
        'r' => Some('ㄱ'),
        's' => Some('ㄴ'),
        'e' => Some('ㄷ'),
        'f' => Some('ㄹ'),
        'a' => Some('ㅁ'),
        'q' => Some('ㅂ'),
        't' => Some('ㅅ'),
        'd' => Some('ㅇ'),
        'w' => Some('ㅈ'),
        'c' => Some('ㅊ'),
        'z' => Some('ㅋ'),
        'x' => Some('ㅌ'),
        'v' => Some('ㅍ'),
        'g' => Some('ㅎ'),
        _ => None,
    }
}

/// The consonant a syllable begins with.
fn consonant_of(letter: char) -> Option<char> {
    let place = (letter as u32).checked_sub('가' as u32)?;
    (letter <= '힣').then(|| CONSONANTS[(place / (21 * 28)) as usize])
}

/// Where a list `wanted` large opens for a field at `field`: under it, or over it where there is more room.
fn place(field: Bounds<Pixels>, wanted: Size<Pixels>, window: Size<Pixels>) -> Bounds<Pixels> {
    let (above, below) = (
        field.top() - px(GAP * 2.),
        window.height - field.bottom() - px(GAP * 2.),
    );
    let under = wanted.height <= below || below >= above;
    let height = wanted.height.min(if under { below } else { above });
    let left = field
        .left()
        .min(window.width - wanted.width - px(GAP * 2.))
        .max(px(0.));
    let top = match under {
        true => field.bottom() + px(GAP),
        false => field.top() - px(GAP) - height,
    };
    Bounds {
        origin: point(left, top),
        size: size(wanted.width, height),
    }
}

impl RenderOnce for Select {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self {
            id,
            name,
            options,
            chosen,
            hint,
            width,
            height,
            style,
            large,
            disabled,
            choose,
        } = self;
        let touch = Touch::on(id.clone(), window, cx);
        let list = window.use_keyed_state(ElementId::from((id.clone(), "list")), cx, |_, _| {
            List::default()
        });
        let focused = touch.is_focused(window, cx);
        if list.read(cx).open && !focused {
            list.update(cx, |list, _| list.open = false);
        }
        let open = list.read(cx).open;
        let last = options.len().saturating_sub(1);

        let widest = options
            .iter()
            .map(|option| text(option.clone()).style(style).width(window))
            .fold(px(0.), Pixels::max)
            .ceil();
        let label = chosen.and_then(|chosen| options.get(chosen)).cloned();
        let least = match &label {
            Some(_) => px(0.),
            None => text(hint.clone()).style(style).width(window).ceil(),
        };
        // With its edges, margins and the arrow.
        let width = width.map_or(widest.max(least) + px(40.), px);

        let p = cx.colors();
        let shown = match &label {
            Some(label) => text(label.clone()).color(p.fg),
            None => text(hint).color(p.fg_muted),
        };
        let field = div()
            .id(id)
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .w(width)
            .h(px(height))
            .gap(px(6.))
            .pl(px(if large { 16. } else { 10. }))
            .pr(px(if large { 13. } else { 10. }))
            .rounded(px(6.))
            .bg(if large { p.surface } else { p.surface_2 })
            .border_1()
            .border_color(if focused { p.cream } else { p.line_strong })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(shown.style(style).ellipsis()),
            )
            .child(icon(Icon::Caret, 12., p.fg_2));
        if disabled {
            return field
                .opacity(0.48)
                .cursor_not_allowed()
                .role(Role::ComboBox)
                .aria_label(name)
                .aria_disabled(true);
        }

        // The keys open it, or go through it once it is open.
        let step = |to: fn(Option<usize>, usize) -> usize| {
            let list = list.clone();
            move |cx: &mut App| {
                list.update(cx, |list, cx| {
                    match list.open {
                        true => list.go(to(list.at, last)),
                        false => list.open(chosen),
                    }
                    cx.notify();
                })
            }
        };
        let up = step(|at, last| at.map_or(last, |at| at.saturating_sub(1)));
        let down = step(|at, last| at.map_or(0, |at| (at + 1).min(last)));
        let (to_first, to_last) = (step(|_, _| 0), step(|_, last| last));
        let menu = Menu {
            list: list.clone(),
            options: options.clone(),
            chosen,
            choose,
        };
        let (taken, typed) = (menu.clone(), menu.clone());
        let (closed, turned) = (list.clone(), list);
        let field = field
            .key_context(if open { "Select open" } else { "Select" })
            .on_action(move |_: &Up, _, cx| up(cx))
            .on_action(move |_: &Down, _, cx| down(cx))
            .on_action(move |_: &First, _, cx| to_first(cx))
            .on_action(move |_: &Last, _, cx| to_last(cx))
            .on_action(move |_: &Take, window, cx| {
                let at = taken.list.read(cx).at;
                taken.take(at, window, cx)
            })
            .on_action(move |_: &Close, _, cx| shut(&closed, cx))
            .on_key_down(move |event, _, cx| typed.type_letter(event, cx))
            .when(open, |field| {
                // The chosen one is bold there, and has a mark behind it.
                let widest = options
                    .iter()
                    .map(|option| text(option.clone()).style(LABEL).weight(600).width(window))
                    .fold(px(0.), Pixels::max)
                    .ceil();
                let wanted = size(
                    width.max(widest + px(FRAME * 2. + 46.)),
                    px(options.len() as f32 * ROW + FRAME * 2.).min(px(MOST)),
                );
                field.child(menu.over_everything(wanted))
            });
        let turn = crate::touch::click(move |_, _, cx| {
            turned.update(cx, |list, cx| {
                match list.open {
                    true => list.open = false,
                    false => list.open(chosen),
                }
                cx.notify();
            })
        });
        touch
            .follow(field, name, Role::ComboBox, turn, cx)
            .aria_expanded(open)
            .aria_value(label.unwrap_or_default())
    }
}

fn shut(list: &Entity<List>, cx: &mut App) {
    list.update(cx, |list, cx| {
        list.open = false;
        cx.notify();
    })
}

/// What opens.
#[derive(Clone)]
struct Menu {
    list: Entity<List>,
    options: Rc<[SharedString]>,
    chosen: Option<usize>,
    choose: Option<Choose>,
}

impl Menu {
    fn take(&self, at: Option<usize>, window: &mut Window, cx: &mut App) {
        shut(&self.list, cx);
        if let (Some(at), Some(choose)) = (at.filter(|_| at != self.chosen), &self.choose) {
            choose(at, window, cx);
        }
    }

    fn type_letter(&self, event: &KeyDownEvent, cx: &mut App) {
        let stroke = &event.keystroke;
        let held = stroke.modifiers.control || stroke.modifiers.alt || stroke.modifiers.platform;
        let is_word = |letter: &&str| {
            !letter.is_empty()
                && !letter.contains(|letter: char| letter.is_control() || letter == ' ')
        };
        let Some(letter) = stroke.key_char.as_deref().filter(is_word) else {
            return;
        };
        if held || self.options.is_empty() {
            return;
        }
        let now = cx.background_executor().now();
        self.list.update(cx, |list, cx| {
            if !list.open {
                list.open(self.chosen);
            }
            list.type_letter(letter, &self.options, now);
            cx.notify();
        });
        cx.stop_propagation();
    }

    /// Draws it over all there is, once it is known where its field stands.
    fn over_everything(self, wanted: Size<Pixels>) -> impl IntoElement {
        canvas(
            move |field, window, cx| {
                let bounds = place(field, wanted, window.viewport_size());
                let mut menu = self.build(field, cx);
                let room = bounds.size.map(AvailableSpace::Definite);
                menu.layout_as_root(room, window, cx);
                window.defer_draw(menu, bounds.origin, 1, None);
            },
            |_, _, _, _| {},
        )
        .absolute()
        .inset(px(-1.))
    }

    fn build(self, field: Bounds<Pixels>, cx: &mut App) -> AnyElement {
        let p = cx.colors();
        let (at, handle) = (self.list.read(cx).at, self.list.read(cx).scroll.clone());
        let rows = (0..self.options.len()).map(|ix| {
            let (menu, list) = (self.clone(), self.list.clone());
            let (option, on) = (self.options[ix].clone(), self.chosen == Some(ix));
            div()
                .id(ix)
                .role(Role::ListBoxOption)
                .aria_label(option.clone())
                .aria_selected(on)
                .flex()
                .flex_none()
                .items_center()
                .gap(px(10.))
                .h(px(ROW))
                .px(px(10.))
                .rounded(px(6.))
                .cursor_pointer()
                .when(on, |row| row.bg(p.sage_soft))
                .when(at == Some(ix), |row| row.bg(p.surface_2))
                .on_mouse_move(move |_, _, cx| {
                    if list.read(cx).at != Some(ix) {
                        list.update(cx, |list, cx| {
                            list.at = Some(ix);
                            cx.notify();
                        })
                    }
                })
                .on_click(move |_, window, cx| {
                    cx.stop_propagation();
                    menu.take(Some(ix), window, cx)
                })
                .child(
                    div().flex_1().min_w_0().child(
                        text(option)
                            .style(LABEL)
                            .weight(if on { 600 } else { 500 })
                            .ellipsis()
                            .color(if on { p.ok } else { p.fg }),
                    ),
                )
                .when(on, |row| row.child(icon(Icon::Check, 16., p.ok)))
        });
        let rows = div().flex().flex_col().children(rows);
        let list = self.list.clone();
        div()
            .id("options")
            .role(Role::ListBox)
            .size_full()
            .p(px(FRAME - 1.))
            .rounded(px(10.))
            .bg(p.surface)
            .border_1()
            .border_color(p.line_strong)
            .shadow(shadow(p))
            .occlude()
            .children(covers())
            .on_mouse_down_out(move |event, _, cx| {
                // A press on the field itself shuts it by the click it becomes.
                if !field.contains(&event.position) {
                    shut(&list, cx)
                }
            })
            .child(scroll("rows", &handle).child(rows))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options() -> Vec<SharedString> {
        ["한국어", "English", "日本語", "Español", "한자", "eesti"]
            .map(SharedString::from)
            .to_vec()
    }

    #[test]
    fn letters_find_what_begins_with_them() {
        let mut list = List::default();
        let (options, mut now) = (options(), Instant::now());
        let mut type_letter = |letter: &str, pause: Duration| {
            now += pause;
            list.type_letter(letter, &options, now);
            list.at
        };
        let soon = PAUSE / 4;
        assert_eq!(type_letter("e", soon), Some(1));
        // A word goes on, the same letter goes round, and one that begins nothing stays where it is.
        assert_eq!(type_letter("s", soon), Some(3));
        assert_eq!(type_letter("e", PAUSE), Some(5));
        assert_eq!(type_letter("e", PAUSE), Some(1));
        assert_eq!(type_letter("x", PAUSE), Some(1));
        assert_eq!(type_letter("한", PAUSE), Some(4));
    }

    #[test]
    fn a_korean_keyboard_finds_korean() {
        let options = options();
        assert_eq!(find(&options, "g", 0), Some(0));
        assert_eq!(find(&options, "gr", 0), Some(0));
        assert_eq!(find(&options, "gw", 0), Some(4));
        assert_eq!(find(&options, "ㅎㅈ", 0), Some(4));
        assert_eq!(find(&options, "zz", 0), None);
    }

    #[test]
    fn it_opens_where_there_is_room() {
        let window = size(px(900.), px(600.));
        let field = |top: f32| Bounds {
            origin: point(px(800.), px(top)),
            size: size(px(96.), px(34.)),
        };
        let wanted = size(px(120.), px(200.));
        let under = place(field(100.), wanted, window);
        assert_eq!(under.origin, point(px(772.), px(138.)));
        let over = place(field(500.), wanted, window);
        assert_eq!((over.top(), over.bottom()), (px(296.), px(496.)));
        // Where neither side has enough, it is as high as the larger one lets it.
        let cut = place(field(300.), size(px(120.), px(900.)), window);
        assert_eq!((cut.top(), cut.bottom()), (px(4.), px(296.)));
    }
}
