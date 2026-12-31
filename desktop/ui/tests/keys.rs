//! What a person does with only a keyboard, and what an input method does to a field.

use std::time::Duration;

use gpui::{
    AppContext as _, Context, Entity, FocusHandle, Focusable as _, InteractiveElement as _,
    IntoElement, KeyBinding, ParentElement, Render, ScrollDelta, ScrollEvent, ScrollHandle, Styled,
    TestAppContext, VisualTestContext, Window, actions, div, point, px,
};
use moru_ui::{
    Field, FieldEvent, Tone, button, checkbox, drawer, range, rows, scroll, select, toggle,
};

actions!(keys, [Next, Previous]);

struct Form {
    field: Entity<Field>,
    done: Vec<&'static str>,
}

impl Render for Form {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let note = |what: &'static str| {
            cx.listener(move |form: &mut Self, _: &gpui::ClickEvent, _, _| form.done.push(what))
        };
        div()
            .size_full()
            .child(button("save", "Save").on_click(note("save")))
            .child(button("gone", "Gone").disabled(true).on_click(note("gone")))
            .child(self.field.clone())
            .child(checkbox("check", "Check", false).on_click(note("check")))
            .child(toggle("turn", "Turn", false).on_click(note("turn")))
    }
}

fn form(cx: &mut TestAppContext) -> (Entity<Form>, VisualTestContext) {
    cx.update(|cx| {
        moru_ui::init(Tone::Dark, cx).unwrap();
        cx.bind_keys([
            KeyBinding::new("tab", Next, None),
            KeyBinding::new("shift-tab", Previous, None),
        ]);
    });
    cx.add_window_view(|window, cx| Form {
        field: cx.new(|cx| Field::new("name", "", window, cx)),
        done: Vec::new(),
    })
}

#[gpui::test]
fn tab_reaches_what_can_be_pressed_and_keys_press_it(cx: &mut TestAppContext) {
    let (form, mut cx) = form(cx);
    let next = |cx: &mut VisualTestContext| cx.update(|window, cx| window.focus_next(cx));
    next(&mut cx);
    cx.simulate_keystrokes("enter");
    next(&mut cx);
    cx.simulate_input("ab c");
    next(&mut cx);
    cx.simulate_keystrokes("space");
    next(&mut cx);
    cx.simulate_keystrokes("space");
    form.read_with(&cx, |form, cx| {
        assert_eq!(form.done, ["save", "check", "turn"]);
        assert_eq!(form.field.read(cx).words(), "ab c");
    });
}

/// Presses one key after the other, as a person does: what the last one changed is on the screen by then.
fn press(keys: &str, cx: &mut VisualTestContext) {
    for key in keys.split(' ') {
        cx.simulate_keystrokes(key);
        cx.update(|window, cx| window.draw(cx).clear(cx));
    }
}

fn focused<View>(window: &mut Window, cx: &mut Context<View>) -> FocusHandle {
    let focus = cx.focus_handle();
    window.focus(&focus, cx);
    focus
}

const ROW: f32 = 50.;
/// How high the button in it is.
const BUTTON: f32 = 36.;

/// More rows than the window shows, each with something to press.
struct List {
    /// The window's own, without which no key arrives as long as nothing else has the focus.
    focus: FocusHandle,
    handle: ScrollHandle,
    pressed: Vec<usize>,
}

impl Render for List {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let list = cx.entity();
        div()
            .size_full()
            .track_focus(&self.focus)
            .on_action(|_: &Next, window, cx| window.focus_next(cx))
            .on_action(|_: &Previous, window, cx| window.focus_prev(cx))
            .child(scroll("list", &self.handle).child(rows(
                "rows",
                500,
                0,
                |_| px(ROW),
                move |ix, _, _| {
                    let list = list.clone();
                    let press = button(ix, ix.to_string())
                        .on_click(move |_, _, cx| list.update(cx, |list, _| list.pressed.push(ix)));
                    div().h(px(ROW)).child(press).into_any_element()
                },
            )))
    }
}

#[gpui::test]
fn a_long_list_follows_the_keyboard_row_by_row(cx: &mut TestAppContext) {
    cx.update(|cx| {
        moru_ui::init(Tone::Dark, cx).unwrap();
        cx.bind_keys([
            KeyBinding::new("tab", Next, None),
            KeyBinding::new("shift-tab", Previous, None),
        ]);
    });
    let (list, mut cx) = cx.add_window_view(|window, cx| List {
        focus: focused(window, cx),
        handle: ScrollHandle::new(),
        pressed: Vec::new(),
    });
    let seen = |ix: usize, cx: &VisualTestContext| {
        let handle = list.read_with(cx, |list, _| list.handle.clone());
        let top = ix as f32 * ROW + f32::from(handle.offset().y);
        0. <= top && top + BUTTON <= f32::from(handle.bounds().size.height)
    };
    const FAR: usize = 80;
    for ix in 0..=FAR {
        press("tab enter", &mut cx);
        assert!(seen(ix, &cx), "row {ix} is out of sight");
    }
    for ix in (0..FAR).rev() {
        press("shift-tab enter", &mut cx);
        assert!(seen(ix, &cx), "row {ix} is out of sight");
    }
    let pressed: Vec<_> = (0..=FAR).chain((0..FAR).rev()).collect();
    assert_eq!(list.read_with(&cx, |list, _| list.pressed.clone()), pressed);
}

/// Something to choose from, and a number to set.
struct Choices {
    focus: FocusHandle,
    chosen: Option<usize>,
    number: u32,
}

impl Render for Choices {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let options = ["Fabric", "NeoForge", "Forge", "Quilt"]
            .map(gpui::SharedString::from)
            .to_vec();
        div()
            .size_full()
            .track_focus(&self.focus)
            .on_action(|_: &Next, window, cx| window.focus_next(cx))
            .child(
                select("loader", "Loader", options, self.chosen).on_choose(cx.processor(
                    |choices, ix, _, cx| {
                        choices.chosen = Some(ix);
                        cx.notify();
                    },
                )),
            )
            .child(
                range("memory", "Memory", self.number, (4, 16, 2)).on_change(cx.processor(
                    |choices, number, _, cx| {
                        choices.number = number;
                        cx.notify();
                    },
                )),
            )
    }
}

#[gpui::test]
fn a_choice_and_a_number_are_set_with_keys(cx: &mut TestAppContext) {
    cx.update(|cx| {
        moru_ui::init(Tone::Dark, cx).unwrap();
        cx.bind_keys([KeyBinding::new("tab", Next, None)]);
    });
    let (choices, mut cx) = cx.add_window_view(|window, cx| Choices {
        focus: focused(window, cx),
        chosen: Some(0),
        number: 8,
    });
    let chosen = |cx: &VisualTestContext| choices.read_with(cx, |choices, _| choices.chosen);
    // Opened, two down, taken.
    press("tab enter down down enter", &mut cx);
    assert_eq!(chosen(&cx), Some(2));
    // Going away from it takes nothing.
    press("down down escape", &mut cx);
    assert_eq!(chosen(&cx), Some(2));
    // A letter opens it at what begins with it.
    press("n enter", &mut cx);
    assert_eq!(chosen(&cx), Some(1));

    let number = |cx: &VisualTestContext| choices.read_with(cx, |choices, _| choices.number);
    press("tab right right", &mut cx);
    assert_eq!(number(&cx), 12);
    press("end right", &mut cx);
    assert_eq!(number(&cx), 16);
    press("home left", &mut cx);
    assert_eq!(number(&cx), 4);
}

/// Something to choose from on a page that is longer than the window.
struct Long {
    page: ScrollHandle,
}

impl Render for Long {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let options = (0..60)
            .map(|n| n.to_string().into())
            .collect::<Vec<gpui::SharedString>>();
        div().size_full().child(
            scroll("page", &self.page)
                .child(select("number", "Number", options, None))
                .child(div().h(px(5000.))),
        )
    }
}

#[gpui::test]
fn a_list_shut_while_it_glides_leaves_the_page_alone(cx: &mut TestAppContext) {
    cx.update(|cx| {
        moru_ui::init(Tone::Dark, cx).unwrap();
        cx.set_reduce_motion(false);
    });
    let (long, mut cx) = cx.add_window_view(|_, _| Long {
        page: ScrollHandle::new(),
    });
    let wheel = |cx: &mut VisualTestContext| {
        cx.simulate_event(ScrollEvent {
            position: point(px(20.), px(100.)),
            delta: ScrollDelta::Lines(point(0., -15.)),
            ..ScrollEvent::default()
        })
    };
    let pictures = |count: usize, cx: &mut VisualTestContext| {
        for _ in 0..count {
            cx.advance_clock(Duration::from_millis(10));
            cx.run_until_parked_with_frame();
        }
        long.read_with(cx, |long, _| -f32::from(long.page.offset().y))
    };
    cx.update(|window, cx| window.focus_next(cx));
    press("enter", &mut cx);
    pictures(1, &mut cx);
    wheel(&mut cx);
    assert_eq!(pictures(2, &mut cx), 0.);
    press("escape", &mut cx);
    assert_eq!(pictures(20, &mut cx), 0.);
    // Without the list it is the page that the wheel is turned over.
    wheel(&mut cx);
    assert!(pictures(20, &mut cx) > 400.);
}

struct Beside {
    focus: FocusHandle,
    search: Entity<Field>,
    open: bool,
}

impl Render for Beside {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let turn = |open| {
            move |view: &mut Self, cx: &mut Context<Self>| {
                view.open = open;
                cx.notify();
            }
        };
        let (open, close) = (turn(true), turn(false));
        div()
            .size_full()
            .track_focus(&self.focus)
            .on_action(|_: &Next, window, cx| window.focus_next(cx))
            .child(
                button("open", "Open").on_click(cx.listener(move |view, _, _, cx| open(view, cx))),
            )
            .child(button("page", "Page"))
            .child(
                drawer("beside", 200., self.open)
                    .on_close(cx.listener(move |view, _, _, cx| close(view, cx)))
                    .child(self.search.clone()),
            )
    }
}

#[gpui::test]
fn a_drawer_takes_the_keyboard_and_gives_it_back(cx: &mut TestAppContext) {
    cx.update(|cx| {
        moru_ui::init(Tone::Dark, cx).unwrap();
        cx.set_reduce_motion(true);
        cx.bind_keys([KeyBinding::new("tab", Next, None)]);
    });
    let (view, mut cx) = cx.add_window_view(|window, cx| Beside {
        focus: focused(window, cx),
        search: cx.new(|cx| Field::new("search", "", window, cx)),
        open: false,
    });
    let is_open = |cx: &VisualTestContext| view.read_with(cx, |view, _| view.open);
    // What is in it comes before what is left of the page.
    press("tab enter tab", &mut cx);
    cx.simulate_input("ab");
    view.read_with(&cx, |view, cx| {
        assert_eq!(view.search.read(cx).words(), "ab")
    });
    // First what was typed goes, then the drawer.
    press("escape", &mut cx);
    view.read_with(&cx, |view, cx| assert_eq!(view.search.read(cx).words(), ""));
    assert!(is_open(&cx));
    press("escape", &mut cx);
    assert!(!is_open(&cx));
    // The keyboard is back on what had opened it.
    press("enter", &mut cx);
    assert!(is_open(&cx));
}

/// 「안녕」 as an input method hands it over: every syllable grows, moves its last letter on, and is then put for good.
#[gpui::test]
fn syllables_arrive_as_they_are_composed(cx: &mut TestAppContext) {
    let (form, mut cx) = form(cx);
    let field = form.read_with(&cx, |form, _| form.field.clone());
    let seen = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let _watch = cx.update(|window, cx| {
        window.focus(&field.focus_handle(cx), cx);
        let seen = seen.clone();
        cx.subscribe(&field, move |field, event: &FieldEvent, cx| {
            if *event == FieldEvent::Changed {
                seen.borrow_mut().push((
                    field.read(cx).words().to_owned(),
                    field.read(cx).is_composing(),
                ));
            }
        })
    });
    let compose = |words: &str, cx: &mut VisualTestContext| {
        field.update_in(cx, |field, window, cx| {
            gpui::EntityInputHandler::replace_and_mark_text_in_range(
                field, None, words, None, window, cx,
            )
        })
    };
    let put = |words: &str, cx: &mut VisualTestContext| {
        field.update_in(cx, |field, window, cx| {
            gpui::EntityInputHandler::replace_text_in_range(field, None, words, window, cx)
        })
    };
    for words in ["ㅇ", "아", "안"] {
        compose(words, &mut cx);
    }
    put("안", &mut cx);
    for words in ["ㄴ", "녀", "녕"] {
        compose(words, &mut cx);
    }
    put("녕", &mut cx);
    let expected = [
        ("ㅇ", true),
        ("아", true),
        ("안", true),
        ("안", false),
        ("안ㄴ", true),
        ("안녀", true),
        ("안녕", true),
        ("안녕", false),
    ];
    assert_eq!(
        *seen.borrow(),
        expected.map(|(words, composing)| (words.to_owned(), composing))
    );
}

/// A field of several lines, narrow enough that long ones break.
struct Page {
    field: Entity<Field>,
    left: bool,
}

impl Render for Page {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .key_context("Page")
            .on_action(cx.listener(|page, _: &Previous, _, _| page.left = true))
            .child(div().w(px(120.)).child(self.field.clone()))
    }
}

#[gpui::test]
fn a_field_of_several_lines_breaks_and_climbs(cx: &mut TestAppContext) {
    cx.update(|cx| {
        moru_ui::init(Tone::Dark, cx).unwrap();
        cx.bind_keys([KeyBinding::new("escape", Previous, Some("Page"))]);
    });
    let (page, mut cx) = cx.add_window_view(|window, cx| Page {
        field: cx.new(|cx| Field::new("text", "", window, cx).tall(60.)),
        left: false,
    });
    let field = page.read_with(&cx, |page, _| page.field.clone());
    let submitted = std::rc::Rc::new(std::cell::Cell::new(0));
    let _watch = cx.update(|window, cx| {
        window.focus(&field.focus_handle(cx), cx);
        let submitted = submitted.clone();
        cx.subscribe(&field, move |_, event: &FieldEvent, _| {
            if *event == FieldEvent::Submitted {
                submitted.set(submitted.get() + 1);
            }
        })
    });
    let words = |cx: &VisualTestContext| field.read_with(cx, |field, _| field.words().to_owned());
    cx.simulate_input("one");
    press("enter", &mut cx);
    cx.simulate_input("two");
    assert_eq!(words(&cx), "one\ntwo");
    // Up from the end of the second line is the end of the first, and home is where that begins.
    press("up", &mut cx);
    cx.simulate_input("!");
    press("home", &mut cx);
    cx.simulate_input("<");
    press("down end", &mut cx);
    cx.simulate_input(">");
    assert_eq!(words(&cx), "<one!\ntwo>");
    assert_eq!(submitted.get(), 0);
    press("ctrl-enter", &mut cx);
    assert_eq!(submitted.get(), 1);
    // Escape keeps the words and is for what the field stands in.
    press("escape", &mut cx);
    assert!(page.read_with(&cx, |page, _| page.left));
    assert_eq!(words(&cx), "<one!\ntwo>");

    // The caret goes through a line that is broken in two as if it were two.
    field.update(&mut cx, |field, cx| {
        field.set_words("aaaa bbbb cccc dddd eeee ffff", cx)
    });
    press("home", &mut cx);
    cx.simulate_input("|");
    let words = words(&cx);
    assert!(!words.starts_with('|') && !words.ends_with('|'), "{words}");
}
