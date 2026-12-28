//! How games are started, beside how much memory they get: their window, and what only experts change. The same rows for all
//! packs and for one of them.

mod words;

use std::{mem, rc::Rc, sync::Arc};

use gpui::{
    App, AppContext as _, Context, ElementId, Entity, Focusable as _, IntoElement, ParentElement,
    SharedString, Styled, Subscription, WeakEntity, Window, div, px,
};
use moru_ui::{
    Colors, Family, Field, FieldEvent, Icon, Mood, Setting, Type, button, icon_button, one_of,
    setting, text, trouble,
};

pub use self::words::{AFTER, ARGS, BEFORE, VARIABLES, WINDOW};
use crate::{Shell, Word, say_it_is_kept, scope};

/// What all packs go by, and what one of them has instead.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rule<T> {
    pub usual: T,
    pub own: Option<T>,
}

impl<T> Rule<T> {
    /// For what isn't about one pack.
    pub fn of_all(usual: T) -> Self {
        Self { usual, own: None }
    }

    /// What goes for it in the end.
    pub fn now(&self) -> &T {
        self.own.as_ref().unwrap_or(&self.usual)
    }

    pub fn is_own(&self) -> bool {
        self.own.is_some()
    }

    pub fn map<Shown>(self, shown: impl Fn(T) -> Shown) -> Rule<Shown> {
        Rule {
            usual: shown(self.usual),
            own: self.own.map(shown),
        }
    }
}

/// How the game's window opens.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Frame {
    /// As the game does it by itself.
    #[default]
    Plain,
    Size(u32, u32),
    Full,
}

/// Names and their values.
pub type Variables = Arc<[(SharedString, SharedString)]>;

/// How the games of all packs are started, or those of one.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ways {
    pub window: Rule<Frame>,
    /// More arguments for Java, in one line as they are typed.
    pub java_args: Rule<SharedString>,
    /// Commands before a start and after the end of the game.
    pub before: Rule<SharedString>,
    pub after: Rule<SharedString>,
    pub variables: Rule<Variables>,
    /// What a Java here says against those arguments.
    pub args_trouble: Option<SharedString>,
    /// Nobody has signed in, so the official launcher starts them. It knows neither the full screen, nor commands and
    /// variables.
    pub is_official: bool,
    /// They are those of one pack, and each says whether it is its own.
    pub is_of_pack: bool,
}

/// One of them as somebody wants it. None: as it is for all packs.
#[derive(Clone, Debug, PartialEq)]
pub enum Way {
    Window(Option<Frame>),
    JavaArgs(Option<SharedString>),
    Before(Option<SharedString>),
    After(Option<SharedString>),
    Variables(Option<Variables>),
}

/// One that is typed in a line, for whoever is led to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Line {
    JavaArgs,
    Before,
    After,
}

impl Ways {
    /// How it is once somebody has got what he wants.
    pub fn change(&mut self, way: Way) {
        fn put<T: Default>(rule: &mut Rule<T>, wanted: Option<T>, is_of_pack: bool) {
            match is_of_pack {
                true => rule.own = wanted,
                false => rule.usual = wanted.unwrap_or_default(),
            }
        }
        let is_of_pack = self.is_of_pack;
        match way {
            Way::Window(frame) => put(&mut self.window, frame, is_of_pack),
            Way::JavaArgs(line) => put(&mut self.java_args, line, is_of_pack),
            Way::Before(line) => put(&mut self.before, line, is_of_pack),
            Way::After(line) => put(&mut self.after, line, is_of_pack),
            Way::Variables(all) => put(&mut self.variables, all, is_of_pack),
        }
    }
}

/// What a window has that nobody has given a size yet.
const USUAL: (u32, u32) = (1280, 720);
/// The smallest window a game is any good in.
const LEAST: u32 = 320;

type Keep = Rc<dyn Fn(Way, &mut App)>;

/// What is typed about all that. It draws nothing by itself: a screen asks for its rows and puts them where it wants them.
pub struct Starting {
    known: Ways,
    keep: Keep,
    shell: WeakEntity<Shell>,
    width: Entity<Field>,
    height: Entity<Field>,
    args: Entity<Field>,
    before: Entity<Field>,
    after: Entity<Field>,
    variables: Vec<Variable>,
    /// How many of them there have been, by which they are told apart.
    lines: usize,
    /// What stands in a field has been kept, and nobody has said so.
    is_unsaid: bool,
    _watch: Vec<Subscription>,
}

/// A variable. One without a name is one that somebody has just begun.
struct Variable {
    name: Entity<Field>,
    value: Entity<Field>,
    _watch: Vec<Subscription>,
}

type Cx<'a> = Context<'a, Starting>;

const CODE: Type = Type {
    family: Family::Mono,
    tabular: true,
    ..Type::SMALL
};

fn field(
    id: impl Into<ElementId>,
    hint: SharedString,
    words: &str,
    window: &mut Window,
    cx: &mut Cx,
) -> Entity<Field> {
    let id = id.into();
    cx.new(|cx| {
        let field = Field::new(id, hint, window, cx).high(34.);
        let mut field = field.lettering(CODE).sunk();
        field.set_words(words, cx);
        field
    })
}

fn number(field: &Entity<Field>, cx: &App) -> Option<u32> {
    let number: Option<u32> = field.read(cx).words().trim().parse().ok();
    number.filter(|number| *number >= LEAST)
}

/// Puts into the field what has come to go for it, unless somebody is in the middle of typing there.
fn show(field: &Entity<Field>, words: &str, window: &Window, cx: &mut App) {
    let is_typed_in = field.focus_handle(cx).is_focused(window);
    if !is_typed_in && field.read(cx).words().trim() != words {
        field.update(cx, |field, cx| field.set_words(words, cx));
    }
}

/// Says that what stands in a field is kept: once, when somebody is through with it.
fn say_when_left(field: &Entity<Field>, window: &mut Window, cx: &mut Cx) -> [Subscription; 2] {
    fn say(starting: &mut Starting, cx: &mut Cx) {
        if mem::take(&mut starting.is_unsaid) {
            say_it_is_kept(&starting.shell, cx);
        }
    }
    let place = field.focus_handle(cx);
    [
        cx.on_blur(&place, window, |starting, _, cx| say(starting, cx)),
        cx.subscribe(field, |starting, _, event, cx| {
            if *event == FieldEvent::Submitted {
                say(starting, cx);
            }
        }),
    ]
}

impl Variable {
    fn new(ix: usize, name: &str, value: &str, window: &mut Window, cx: &mut Cx) -> Self {
        let name = field(("name", ix), words::NAME.say(cx), name, window, cx);
        let value = field(("value", ix), words::VALUE.say(cx), value, window, cx);
        let mut watch = Vec::new();
        for field in [&name, &value] {
            watch.push(cx.subscribe(field, |starting, _, event, cx| {
                if *event == FieldEvent::Changed {
                    starting.take_variables(cx);
                }
            }));
            watch.extend(say_when_left(field, window, cx));
        }
        Self {
            name,
            value,
            _watch: watch,
        }
    }

    fn is_typed_in(&self, window: &Window, cx: &App) -> bool {
        [&self.name, &self.value]
            .iter()
            .any(|field| field.focus_handle(cx).is_focused(window))
    }
}

impl Starting {
    /// `keep` is told what somebody wants. That it is kept is said here.
    pub fn new(
        known: Ways,
        shell: WeakEntity<Shell>,
        keep: impl Fn(Way, &mut App) + 'static,
        window: &mut Window,
        cx: &mut Cx,
    ) -> Self {
        let mut watch = Vec::new();
        let (wide, high) = match *known.window.now() {
            Frame::Size(wide, high) => (wide, high),
            Frame::Plain | Frame::Full => USUAL,
        };
        let mut side = |id: &'static str, name: Word, number: u32| {
            let name = name.say(cx);
            let field = cx.new(|cx| {
                let style = Type {
                    tabular: true,
                    ..Type::of(15., 400, 22.)
                };
                let field = Field::new(id, name, window, cx).high(34.);
                let mut field = field.lettering(style).sunk().figures();
                field.set_words(number.to_string(), cx);
                field
            });
            watch.push(cx.subscribe(&field, |starting: &mut Self, _, event, cx| {
                if *event == FieldEvent::Changed {
                    starting.take_size(cx);
                }
            }));
            watch.extend(say_when_left(&field, window, cx));
            field
        };
        let width = side("width", words::WIDTH, wide);
        let height = side("height", words::HEIGHT, high);
        let mut line = |id: &'static str,
                        of: fn(&Ways) -> &Rule<SharedString>,
                        way: fn(Option<SharedString>) -> Way| {
            let field = field(id, words::OPTIONAL.say(cx), of(&known).now(), window, cx);
            watch.push(
                cx.subscribe(&field, move |starting: &mut Self, field, event, cx| {
                    let words = field.read(cx).words().trim();
                    // What a field is told isn't typed.
                    if *event == FieldEvent::Changed && words != &**of(&starting.known).now() {
                        let words = SharedString::from(words.to_owned());
                        starting.keep_typed(way(Some(words)), cx);
                    }
                }),
            );
            watch.extend(say_when_left(&field, window, cx));
            field
        };
        let args = line("args", |ways| &ways.java_args, Way::JavaArgs);
        let before = line("before", |ways| &ways.before, Way::Before);
        let after = line("after", |ways| &ways.after, Way::After);
        let mut starting = Self {
            known,
            keep: Rc::new(keep),
            shell,
            width,
            height,
            args,
            before,
            after,
            variables: Vec::new(),
            lines: 0,
            is_unsaid: false,
            _watch: watch,
        };
        starting.show_variables(window, cx);
        starting
    }

    /// Tells it how things are now.
    pub fn know(&mut self, known: Ways, window: &mut Window, cx: &mut Cx) {
        if self.known == known {
            return;
        }
        let was = mem::replace(&mut self.known, known);
        let now = self.known.clone();
        if let Frame::Size(wide, high) = *now.window.now()
            && was.window.now() != now.window.now()
        {
            show(&self.width, &wide.to_string(), window, cx);
            show(&self.height, &high.to_string(), window, cx);
        }
        let lines = [
            (&self.args, &was.java_args, &now.java_args),
            (&self.before, &was.before, &now.before),
            (&self.after, &was.after, &now.after),
        ];
        for (field, was, now) in lines {
            if was.now() != now.now() {
                show(field, now.now(), window, cx);
            }
        }
        let typed_in = |variable: &Variable| variable.is_typed_in(window, cx);
        if was.variables.now() != now.variables.now() && !self.variables.iter().any(typed_in) {
            self.show_variables(window, cx);
        }
        cx.notify();
    }

    /// To what stands in this line, to be put right.
    pub fn go_to(&mut self, line: Line, window: &mut Window, cx: &mut Cx) {
        let field = match line {
            Line::JavaArgs => &self.args,
            Line::Before => &self.before,
            Line::After => &self.after,
        };
        field.update(cx, |field, cx| field.take_all(window, cx));
    }

    fn show_variables(&mut self, window: &mut Window, cx: &mut Cx) {
        let variables = self.known.variables.now().clone();
        if self.typed_variables(cx) == variables {
            return;
        }
        let first = self.lines;
        self.lines += variables.len();
        let lines = variables.iter().enumerate();
        self.variables = lines
            .map(|(ix, (name, value))| Variable::new(first + ix, name, value, window, cx))
            .collect();
    }

    fn typed_variables(&self, cx: &App) -> Variables {
        let words = |field: &Entity<Field>| field.read(cx).words().trim().to_owned();
        let lines = self.variables.iter();
        let lines = lines.map(|line| (words(&line.name), words(&line.value)));
        let named = lines.filter(|(name, _)| !name.is_empty());
        named
            .map(|(name, value)| (name.into(), value.into()))
            .collect()
    }

    fn take_variables(&mut self, cx: &mut Cx) {
        let typed = self.typed_variables(cx);
        if typed != *self.known.variables.now() {
            self.keep_typed(Way::Variables(Some(typed)), cx);
        }
    }

    fn take_size(&mut self, cx: &mut Cx) {
        let sides = [self.width.clone(), self.height.clone()];
        let [wide, high] = sides.map(|side| {
            let number = number(&side, cx);
            side.update(cx, |field, cx| field.set_bad(number.is_none(), cx));
            number
        });
        let now = *self.known.window.now();
        if let (Some(wide), Some(high), Frame::Size(..)) = (wide, high, now) {
            let typed = Frame::Size(wide, high);
            if typed != now {
                self.keep_typed(Way::Window(Some(typed)), cx);
            }
        }
        cx.notify();
    }

    /// Later, as it leads back here with what is known then.
    fn hand_on(&self, way: Way, cx: &mut Cx) {
        let keep = self.keep.clone();
        cx.defer(move |cx| keep(way, cx));
    }

    fn keep(&mut self, way: Way, cx: &mut Cx) {
        self.hand_on(way, cx);
        say_it_is_kept(&self.shell, cx);
    }

    /// The same with every letter that is typed. That it is kept is said once somebody is through.
    fn keep_typed(&mut self, way: Way, cx: &mut Cx) {
        self.is_unsaid = true;
        self.hand_on(way, cx);
    }

    fn add_line(&mut self, window: &mut Window, cx: &mut Cx) {
        let line = Variable::new(self.lines, "", "", window, cx);
        self.lines += 1;
        window.focus(&line.name.focus_handle(cx), cx);
        self.variables.push(line);
        cx.notify();
    }

    fn remove_line(&mut self, ix: usize, cx: &mut Cx) {
        self.variables.remove(ix);
        let typed = self.typed_variables(cx);
        if typed != *self.known.variables.now() {
            self.keep(Way::Variables(Some(typed)), cx);
        }
        cx.notify();
    }

    /// One of them, and in a pack whose it is. `usual` gives up what the pack has of its own.
    fn row(
        &self,
        (title, what_for): (Word, Word),
        is_own: bool,
        usual: Way,
        window: &mut Window,
        cx: &mut Cx,
    ) -> Setting {
        let title = title.say(cx);
        let row = setting(title.clone()).what_for(what_for.say(cx));
        if !self.known.is_of_pack {
            return row;
        }
        let give_up = cx.listener(move |starting, _, _, cx| starting.keep(usual.clone(), cx));
        let id = SharedString::from(format!("usual-{title}"));
        row.whose(scope(id, is_own, give_up, window, cx))
    }

    /// How its window opens.
    pub fn window(&self, window: &mut Window, cx: &mut Cx) -> Setting {
        let now = *self.known.window.now();
        let sides = (number(&self.width, cx), number(&self.height, cx));
        let sized = match (now, sides) {
            (Frame::Size(..), _) => now,
            (_, (Some(wide), Some(high))) => Frame::Size(wide, high),
            _ => Frame::Size(USUAL.0, USUAL.1),
        };
        let choices = vec![
            (Frame::Plain, words::PLAIN.say(cx)),
            (sized, words::SIZED.say(cx)),
            (Frame::Full, words::FULL.say(cx)),
        ];
        let choose = cx.processor(|starting: &mut Self, frame, _, cx| {
            starting.keep(Way::Window(Some(frame)), cx)
        });
        let about = (words::WINDOW, words::WINDOW_FOR);
        let is_own = self.known.window.is_own();
        let row = self
            .row(about, is_own, Way::Window(None), window, cx)
            .control(one_of("window", choices, now, choose, cx));
        match now {
            Frame::Full if self.known.is_official => row.below(official(cx)),
            Frame::Size(..) => {
                let side = |field: &Entity<Field>| div().w(px(96.)).child(field.clone());
                let by = text("×").style(Type::SMALL).color(cx.colors().fg_2);
                row.line(
                    div()
                        .flex()
                        .items_center()
                        .justify_end()
                        .gap(px(10.))
                        .child(side(&self.width))
                        .child(by)
                        .child(side(&self.height)),
                )
            }
            Frame::Plain | Frame::Full => row,
        }
    }

    /// What only experts change: arguments for Java, commands and variables.
    pub fn for_experts(&self, window: &mut Window, cx: &mut Cx) -> [Setting; 4] {
        let known = &self.known;
        let about = (words::ARGS, words::ARGS_FOR);
        let is_own = known.java_args.is_own();
        let args = self.row(about, is_own, Way::JavaArgs(None), window, cx);
        let args = args.field(self.args.clone());
        let args = match &known.args_trouble {
            Some(why) => {
                let why = trouble(Mood::Danger, words::refused(why, cx), None, cx);
                args.mood(Mood::Danger).below(why)
            }
            None => args,
        };

        let about = (words::BEFORE, words::BEFORE_FOR);
        let is_own = known.before.is_own();
        let before = self.row(about, is_own, Way::Before(None), window, cx);
        let before = before.field(self.before.clone());

        let about = (words::AFTER, words::AFTER_FOR);
        let is_own = known.after.is_own();
        let after = self.row(about, is_own, Way::After(None), window, cx);
        let names = text(words::KNOWN).style(CODE).wrap();
        let after = after
            .field(self.after.clone())
            .below(names.color(cx.colors().fg_muted));
        let has_commands = !known.before.now().is_empty() || !known.after.now().is_empty();
        let after = match known.is_official && has_commands {
            true => after.below(official(cx)),
            false => after,
        };

        let variables = self.lines(window, cx);
        let variables = match known.is_official && !known.variables.now().is_empty() {
            true => variables.below(official(cx)),
            false => variables,
        };
        [args, before, after, variables]
    }

    fn lines(&self, window: &mut Window, cx: &mut Cx) -> Setting {
        let lines: Vec<_> = self
            .variables
            .iter()
            .enumerate()
            .map(|(ix, line)| {
                let remove = cx.listener(move |starting: &mut Self, _, _, cx| {
                    starting.remove_line(ix, cx);
                });
                let words = words::REMOVE.say(cx);
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(div().flex_1().min_w_0().child(line.name.clone()))
                    .child(text("=").style(CODE).color(cx.colors().fg_2))
                    .child(div().flex_1().min_w_0().child(line.value.clone()))
                    .child(icon_button(("remove-line", ix), Icon::X, words).on_click(remove))
            })
            .collect();
        let add = cx.listener(|starting, _, window, cx| starting.add_line(window, cx));
        let about = (words::VARIABLES, words::VARIABLES_FOR);
        let is_own = self.known.variables.is_own();
        let row = self
            .row(about, is_own, Way::Variables(None), window, cx)
            .control(
                button("add-line", words::ADD.say(cx))
                    .in_row()
                    .raised()
                    .icon(Icon::Plus)
                    .on_click(add),
            );
        match lines.is_empty() {
            true => row,
            false => row.below(div().flex().flex_col().gap(px(10.)).children(lines)),
        }
    }
}

/// What the official launcher doesn't do.
fn official(cx: &App) -> impl IntoElement + use<> {
    trouble(Mood::Warn, words::OFFICIAL.say(cx), None, cx)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_goes_for_a_pack_is_its_own_or_the_usual() {
        let follows = Rule::of_all(1);
        assert_eq!((follows.now(), follows.is_own()), (&1, false));
        // Its own stays its own where it is the same as that of all.
        let own = Rule {
            usual: 1,
            own: Some(1),
        };
        assert_eq!((own.now(), own.is_own()), (&1, true));
        let shown = own.map(|number| number.to_string());
        assert_eq!(shown.own.as_deref(), Some("1"));
    }

    #[test]
    fn a_pack_gives_up_its_own_and_all_of_them_go_back_to_nothing() {
        let mut ways = Ways {
            java_args: Rule::of_all("-Xss2M".into()),
            ..Ways::default()
        };
        ways.change(Way::JavaArgs(Some("-Xss4M".into())));
        assert_eq!(ways.java_args, Rule::of_all("-Xss4M".into()));
        ways.is_of_pack = true;
        ways.change(Way::JavaArgs(Some("".into())));
        assert_eq!(&**ways.java_args.now(), "");
        ways.change(Way::JavaArgs(None));
        assert_eq!(&**ways.java_args.now(), "-Xss4M");
    }
}
