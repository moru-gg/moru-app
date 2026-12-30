//! What the game is doing: its place in the band, and what is said of it above one's worlds.

use gpui::{
    AnyElement, ClickEvent, Div, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window, div, px,
};
use moru_frame::{
    Closing, Desk, Far, Now, Place, Section, Tab,
    closing::{self, ask_by_force, by_force, closes},
    starting::Line,
    words as common,
};
use moru_ui::{
    Button, Colors, Icon, Kind, Room, Text, Touch, Type, art, asking, button, dialog, icon,
    icon_button, is_short, pressable, text, waits,
};

use crate::{
    PackScreen,
    data::{Act, Game, Pack, Source, Trouble},
    header::{fitted, wide},
    safety,
    standing::Standing,
    summary::Sizes,
    words,
};

type Cx<'a> = gpui::Context<'a, PackScreen>;

fn ask(act: Act, cx: &mut Cx) -> impl Fn(&ClickEvent, &mut Window, &mut gpui::App) + 'static {
    cx.listener(move |screen, _, _, cx| screen.act(act.clone(), cx))
}

impl PackScreen {
    /// Starts the game. What comes of that is said above its worlds.
    pub fn play(&mut self, cx: &mut Cx) {
        self.open_tab(Tab::Worlds, cx);
        self.act(Act::Play, cx);
    }

    /// Asks once more before the game is closed.
    pub(crate) fn ask_to_stop(&mut self, window: &mut Window, cx: &mut Cx) {
        let (screen, shell) = (cx.entity(), self.shell.clone());
        let question = asking(cx, move |_, cx| {
            let shell = shell.clone();
            let away = move |window: &mut Window, cx: &mut gpui::App| {
                shell
                    .update(cx, |shell, cx| shell.ask(None, window, cx))
                    .ok();
            };
            let (screen, keep, close) = (screen.clone(), away.clone(), away.clone());
            let stop = button("stop", common::STOP.say(cx)).on_click(move |_, window, cx| {
                away(window, cx);
                screen.update(cx, |screen, cx| screen.act(Act::StopGame, cx));
            });
            let keep = button("keep", words::KEEP_PLAYING.say(cx))
                .primary()
                .on_click(move |_, window, cx| keep(window, cx));
            dialog("stop-game", words::STOP_ASK.say(cx))
                .answer(stop)
                .answer(keep)
                .on_close(common::CLOSE.say(cx), move |_, window, cx| {
                    close(window, cx)
                })
        });
        self.shell
            .update(cx, |shell, cx| shell.ask(Some(question.into()), window, cx))
            .ok();
    }

    /// The same of one that hasn't closed for that.
    pub(crate) fn ask_to_force(&mut self, window: &mut Window, cx: &mut Cx) {
        let (desk, id, of) = (self.desk.clone(), self.id.clone(), self.id.clone());
        let stop = move |cx: &mut gpui::App| {
            desk.update(cx, |desk, cx| {
                desk.act(cx, |source| source.act(&id, Act::ForceStop))
            });
        };
        let stays = move |desk: &Desk<dyn Source>| desk.pack(&of).stays();
        ask_by_force(&self.desk, stays, stop, &self.shell, window, cx);
    }

    /// To where the person has written what Java or the computer didn't take: this pack's settings, or those of all.
    pub fn go_to_line(&mut self, line: Line, is_own: bool, window: &mut Window, cx: &mut Cx) {
        if !is_own {
            return self.go(Place::Settings(Section::Mend(line)), window, cx);
        }
        self.shows_all = Some(true);
        self.open_tab(Tab::Settings, cx);
        self.starting
            .update(cx, |starting, cx| starting.go_to(line, window, cx));
    }
}

/// Its place in the band. `first`: to play is what most will want here.
pub fn control(
    screen: &PackScreen,
    pack: &Pack,
    first: bool,
    window: &mut Window,
    cx: &mut Cx,
) -> Vec<AnyElement> {
    let sizes = Sizes::of(window);
    let least = if sizes.is_narrow { 82. } else { 98. };
    let play = |look: Kind, cx: &mut Cx| {
        let play = button("play", common::PLAY.say(cx))
            .kind(look)
            .icon(Icon::Play)
            .disabled(look == Kind::Art)
            .on_click(cx.listener(|screen, _, _, cx| screen.play(cx)));
        vec![wide(least, sizes, play).into_any_element()]
    };
    // No game starts with half of its files.
    if pack.coming.is_some() || Standing::of(pack).writes_files(pack) {
        return play(Kind::Art, cx);
    }
    let is_said_below = screen.tab == Tab::Worlds;
    match &pack.game {
        Game::Off if first => play(Kind::Primary, cx),
        // The button that puts it right starts it as well.
        Game::Crashed { trouble, .. } if is_said_below && starts_again(trouble) => Vec::new(),
        Game::Off | Game::Crashed { .. } => play(Kind::Cream, cx),
        Game::Opening | Game::HandedOver | Game::NoLauncher | Game::Nobody { .. }
            if is_said_below =>
        {
            Vec::new()
        }
        Game::Opening => vec![status(words::OPENING.say(cx)).into_any_element()],
        Game::HandedOver | Game::NoLauncher | Game::Nobody { .. } => play(Kind::Cream, cx),
        Game::Starting(far) => {
            let stop = match pack.closing {
                Some(Closing::Asked) => closes(cx),
                Some(Closing::Stays) if !is_said_below => by_force(cx).on_click(force(cx)),
                _ => return vec![starting(far.as_ref(), window, cx)],
            };
            vec![fitted(stop, sizes).into_any_element()]
        }
        Game::Running { since, .. } => {
            let since = status(words::playing(since, cx)).into_any_element();
            let stop = match pack.closing {
                Some(Closing::Stays) if is_said_below => return vec![since],
                Some(Closing::Stays) => by_force(cx).on_click(force(cx)),
                Some(Closing::Asked) => closes(cx),
                None => button("stop-game", common::STOP.say(cx))
                    .icon(Icon::Square)
                    .on_click(cx.listener(|screen, _, window, cx| screen.ask_to_stop(window, cx))),
            };
            vec![since, fitted(stop, sizes).into_any_element()]
        }
    }
}

/// Asks whether it is to be ended by force.
fn force(cx: &mut Cx) -> impl Fn(&ClickEvent, &mut Window, &mut gpui::App) + 'static {
    cx.listener(|screen, _, window, cx| screen.ask_to_force(window, cx))
}

/// Whether what can be done about it starts the game again, too.
fn starts_again(trouble: &Trouble) -> bool {
    !matches!(
        trouble,
        Trouble::Arguments { .. }
            | Trouble::Command { .. }
            | Trouble::Graphics { .. }
            | Trouble::Unknown
    )
}

/// On the picture, and nothing to press.
fn status(words: SharedString) -> Div {
    let words = text(words).style(Type::of(14., 550, 22.)).tabular();
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(6.))
        .px(px(12.))
        .py(px(7.))
        .rounded(px(6.))
        .bg(art::button())
        .child(icon(Icon::Play, 14., art::fg()))
        .child(words.color(art::fg()))
}

/// How far a start is, and how long the last one took. What it goes through is in the drawer.
fn starting(far: Option<&Far>, window: &mut Window, cx: &mut Cx) -> AnyElement {
    let touch = Touch::on("starting", window, cx);
    let says = far.map_or_else(|| words::STARTING.say(cx), |far| far.brief(cx));
    let last = far.and_then(|far| far.since?.1);
    let mark = match far.is_some_and(|far| far.megabytes.is_some()) {
        true => Icon::Download,
        false => Icon::Play,
    };
    let letters = if Room::of(window).is_compact() {
        14.
    } else {
        15.
    };
    let p = cx.colors();
    let ink = p.on_cream;
    let said = |words: SharedString, size: f32, weight: u16| {
        let words = text(words).style(Type::of(size, weight, 18.));
        words.tabular().color(ink)
    };
    pressable("starting", says.clone(), &touch, cx)
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(7.))
        .h(px(38.))
        .px(px(16.))
        .rounded(px(6.))
        .bg(touch.shade(p.cream, p.cream_strong))
        .child(icon(mark, 16., ink))
        .child(said(says, letters, 620))
        .children(last.map(|last| {
            div()
                .ml(px(3.))
                .pl(px(10.))
                .border_l_1()
                .border_color(ink)
                .child(said(words::last_time(last, cx), 13., 550))
        }))
        .children(touch.ring(6., cx))
        .on_click(cx.listener(|screen, _, window, cx| screen.show_downloads(window, cx)))
        .into_any_element()
}

/// What stands above one's worlds as long as there is something to say of the game.
pub fn said(screen: &PackScreen, pack: &Pack, window: &mut Window, cx: &mut Cx) -> Vec<AnyElement> {
    let is_short = is_short(window);
    let drawer = |id: &'static str, words: SharedString, cx: &mut Cx| {
        button(id, words)
            .ghost()
            .icon(Icon::Jobs)
            .on_click(cx.listener(|screen, _, window, cx| screen.show_downloads(window, cx)))
            .into_any_element()
    };
    let game = match (&pack.coming, &pack.game) {
        (Some(far), _) => {
            let more = drawer("show-coming", words::SEE_DOWNLOADS.say(cx), cx);
            Some(head(far.brief(cx), Some(more), window, cx).into_any_element())
        }
        (None, game) if pack.stays() => {
            Some(stays(!matches!(game, Game::Starting(_)), is_short, cx).into_any_element())
        }
        (None, Game::Off) => None,
        (None, Game::Starting(far)) => {
            let far = far.as_ref();
            let comes = far.is_some_and(|far| far.megabytes.is_some());
            // It goes on once somebody has got a file.
            let waits = far.filter(|far| matches!(far.now, Some(Now::ByHand(_) | Now::InApp)));
            let words = match (waits, &pack.place) {
                (Some(far), _) => far.brief(cx),
                (None, _) if comes => words::GETS_FILES.say(cx),
                (None, Some(place)) => words::going_into(place, cx),
                (None, None) => words::READS_MODS.say(cx),
            };
            let more = drawer("show-start", words::SEE_START.say(cx), cx);
            Some(head(words, Some(more), window, cx).into_any_element())
        }
        (None, Game::Running { memory, .. }) => {
            let words = match &pack.place {
                Some(place) => words::playing_in(place, cx),
                None => words::IN_GAME.say(cx),
            };
            let memory = memory.map(|(used, given)| {
                let color = cx.colors().fg_2;
                let words = text(words::memory(used, given, cx)).style(Type::BODY);
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(8.))
                    .child(icon(Icon::Memory, 16., color))
                    .child(words.tabular().color(color))
                    .into_any_element()
            });
            Some(head(words, memory, window, cx).into_any_element())
        }
        (None, Game::Opening | Game::HandedOver | Game::NoLauncher) => {
            Some(official(pack, is_short, cx).into_any_element())
        }
        (None, Game::Nobody { why, then }) => {
            let says = why
                .as_ref()
                .map(|why| words::not_signed_in(why, then.as_ref(), cx));
            Some(nobody(says, is_short, cx).into_any_element())
        }
        (
            None,
            Game::Crashed {
                trouble,
                log,
                seeks,
            },
        ) => Some(crash(screen, pack, trouble, log, *seeks, window, cx).into_any_element()),
    };
    let lacks = pack.without_mangchi.as_ref();
    let lacks = lacks.map(|why| without_mangchi(screen, why, is_short, cx).into_any_element());
    game.into_iter().chain(lacks).collect()
}

/// Under what is said of the game, and the line that parts it from what is below.
fn above_line(is_short: bool, cx: &gpui::App) -> Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(16.))
        .pb(px(if is_short { 12. } else { 20. }))
        .border_b_1()
        .border_color(cx.colors().line)
}

/// What the game is doing, with something about it at the right.
fn head(words: SharedString, end: Option<AnyElement>, window: &Window, cx: &gpui::App) -> Div {
    let is_short = is_short(window);
    let style = match is_short || Room::of(window).is_compact() {
        true => Type::of(22., 710, 30.),
        false => Type::of(25., 710, 34.),
    };
    let words = text(words).style(Type {
        tracking: -0.025,
        tabular: true,
        ..style
    });
    above_line(is_short, cx)
        .child(
            div()
                .flex()
                .items_center()
                .flex_1()
                .min_w_0()
                .min_h(px(36.))
                .child(words.wrap().color(cx.colors().fg)),
        )
        .children(end)
}

/// What the person has to do next in the official launcher, or to get it.
fn official(pack: &Pack, is_short: bool, cx: &mut Cx) -> Div {
    let (title, says) = match pack.game {
        Game::NoLauncher => (words::GET_OFFICIAL.say(cx), words::AFTER_THAT.say(cx)),
        Game::Opening => (words::OPENING.say(cx), words::THEN_PLAY.say(cx)),
        _ => (words::PLAY_THERE.say(cx), words::is_there(&pack.name, cx)),
    };
    let again = match pack.game {
        Game::Opening => None,
        Game::NoLauncher => Some((words::SITE_AGAIN, Act::GetLauncher)),
        _ => Some((words::OPEN_AGAIN, Act::PlayOfficially)),
    };
    let again = again.map(|(word, act)| {
        button("again", word.say(cx))
            .icon(Icon::External)
            .on_click(ask(act, cx))
    });
    let is_offered = pack.offers_sign_in && pack.game != Game::Opening;
    let sign_in = is_offered.then(|| {
        button("sign-in-instead", words::SIGN_IN_INSTEAD.say(cx))
            .on_click(cx.listener(|screen, _, window, cx| screen.sign_in(window, cx)))
    });
    let p = cx.colors();
    let mark = match pack.game {
        Game::Opening => waits("opening").into_any_element(),
        Game::NoLauncher => icon(Icon::Download, 23., p.ok).into_any_element(),
        _ => icon(Icon::CircleCheck, 23., p.ok).into_any_element(),
    };
    let next = Next {
        mark,
        title,
        says: Some(text(says).wrap()),
        action: again,
        other: sign_in,
    };
    next.draw(is_short, cx)
}

/// Nobody could play it yet. `says` is why that is so after a try to sign in.
fn nobody(says: Option<SharedString>, is_short: bool, cx: &mut Cx) -> Div {
    let sign_in = button("sign-in", words::WITH_MICROSOFT.say(cx))
        .primary()
        .icon(Icon::External)
        .on_click(cx.listener(|screen, _, window, cx| screen.sign_in(window, cx)));
    let officially =
        button("officially", words::PLAY_OFFICIALLY.say(cx)).on_click(ask(Act::PlayOfficially, cx));
    let next = Next {
        mark: icon(Icon::User, 23., cx.colors().ok).into_any_element(),
        title: words::SIGN_IN_TO_PLAY.say(cx),
        says: says.map(|says| text(says).balanced()),
        action: Some(sign_in),
        other: Some(officially),
    };
    next.draw(is_short, cx)
}

/// It was asked to close a while ago, and is still there. As long as it loads it has no menu one could leave it from.
fn stays(is_loaded: bool, is_short: bool, cx: &mut Cx) -> Div {
    let next = Next {
        mark: waits("stays").at_once().into_any_element(),
        title: closing::STAYS.say(cx),
        says: is_loaded.then(|| text(closing::LEAVE_THERE.say(cx)).wrap()),
        action: Some(by_force(cx).on_click(force(cx))),
        other: None,
    };
    next.draw(is_short, cx)
}

/// What there is to do where the game isn't as one wants it to be.
struct Next {
    mark: AnyElement,
    title: SharedString,
    says: Option<Text>,
    action: Option<Button>,
    /// Another way, in small letters.
    other: Option<Button>,
}

impl Next {
    fn draw(self, is_short: bool, cx: &gpui::App) -> Div {
        let p = cx.colors();
        let other = self.other.map(|other| {
            let other = other.link().after(Icon::ChevronRight);
            div().flex().ml(px(-5.)).child(other)
        });
        let says = self.says.map(|says| says.style(Type::BODY).color(p.fg_2));
        let title = title_of(self.title, false);
        above_line(is_short, cx)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .gap(px(6.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.))
                            .child(div().flex_none().child(self.mark))
                            .child(div().flex_1().min_w_0().child(title.color(p.fg))),
                    )
                    .children(says)
                    .children(other),
            )
            .children(self.action)
    }
}

fn title_of(words: SharedString, is_small: bool) -> Text {
    let style = match is_small {
        true => Type::of(21., 690, 28.),
        false => Type::of(24., 690, 32.),
    };
    let style = Type {
        tracking: -0.025,
        tabular: true,
        ..style
    };
    text(words).style(style).balanced()
}

/// Something that went wrong with the game: what, the one thing to do about it, and behind a word what the game itself said.
struct Problem {
    title: SharedString,
    /// A line of Java's or of the computer's, as it was said.
    raw: Option<SharedString>,
    note: Option<SharedString>,
    /// Another way, before the one that is recommended.
    other: Option<AnyElement>,
    action: Option<AnyElement>,
    /// Whether the log is what there is to do, so that its button doesn't stand there twice.
    is_copied: bool,
}

/// The mod that stays out for a while when this is put right.
fn stays_out(trouble: &Trouble) -> Option<&SharedString> {
    match trouble {
        Trouble::Mod { name, can: true }
        | Trouble::Twice { name, can: true }
        | Trouble::WrongLoader {
            name, can: true, ..
        } => Some(name),
        _ => None,
    }
}

fn crash(
    screen: &PackScreen,
    pack: &Pack,
    trouble: &Trouble,
    log: &SharedString,
    seeks: bool,
    window: &Window,
    cx: &mut Cx,
) -> Div {
    let copy = |id: &'static str, cx: &mut Cx| {
        let log = log.clone();
        button(id, words::COPY_LOG.say(cx))
            .icon(Icon::Copy)
            .on_click(cx.listener(move |screen, _, _, cx| screen.copy_log(&log, cx)))
    };
    let action = match trouble {
        Trouble::Unknown => Some(copy("copy-first", cx).primary()),
        Trouble::Graphics { page, .. } => page.as_ref().map(|(maker, page)| {
            button("driver", words::driver_page(maker, cx))
                .icon(Icon::External)
                .on_click(ask(Act::OpenPage(page.clone()), cx))
        }),
        Trouble::Arguments { is_own, .. } | Trouble::Command { is_own, .. } => {
            let (line, words) = match trouble {
                Trouble::Command { .. } => (Line::Before, words::MEND_COMMAND),
                _ => (Line::JavaArgs, words::MEND_ARGUMENTS),
            };
            let is_own = *is_own;
            let go = cx.listener(move |screen: &mut PackScreen, _: &ClickEvent, window, cx| {
                screen.go_to_line(line, is_own, window, cx)
            });
            Some(button("mend", words.say(cx)).primary().on_click(go))
        }
        _ if seeks => None,
        Trouble::NoPlayer { signs_in: true, .. } => {
            let sign_in = cx.listener(|screen: &mut PackScreen, _: &ClickEvent, window, cx| {
                screen.sign_in(window, cx)
            });
            let again = button("sign-in-again", words::SIGN_IN_AGAIN.say(cx));
            Some(again.primary().on_click(sign_in))
        }
        trouble => {
            let words = words::mend(trouble, cx).unwrap_or_else(|| words::START_AGAIN.say(cx));
            let act = ask(Act::FixAndPlay, cx);
            Some(button("mend", words).primary().tabular().on_click(act))
        }
    };
    // As high as the button that comes in its place.
    let seeking = seeks.then(|| {
        let place = div().flex().items_center().h(px(38.));
        place.child(waits("seeks")).into_any_element()
    });
    let action = action.map(IntoElement::into_any_element).or(seeking);
    let other = matches!(trouble, Trouble::NoPlayer { .. }).then(|| {
        let officially = button("officially", words::PLAY_OFFICIALLY.say(cx));
        let officially = officially.on_click(ask(Act::PlayOfficially, cx));
        officially.into_any_element()
    });
    let harms_worlds = stays_out(trouble).is_some_and(|name| {
        pack.may_harm_worlds(pack.mods.iter().filter(|content| content.name == *name))
    });
    let problem = Problem {
        title: words::trouble(trouble, cx),
        raw: match trouble {
            Trouble::Arguments { said, .. } | Trouble::Command { said, .. } => Some(said.clone()),
            _ => None,
        },
        note: match harms_worlds {
            true => Some(safety::in_short(pack, cx)),
            false => words::besides(trouble, cx),
        },
        other,
        action,
        is_copied: matches!(trouble, Trouble::Unknown),
    };
    let copy = (!problem.is_copied).then(|| copy("copy-log", cx).ghost());
    panel(screen, problem, log, copy, window, cx)
}

fn panel(
    screen: &PackScreen,
    problem: Problem,
    log: &SharedString,
    copy: Option<Button>,
    window: &Window,
    cx: &mut Cx,
) -> Div {
    let is_small = Room::of(window).is_compact();
    let (above, sides, below) = match is_small {
        true => (14., 16., 8.),
        false => (22., 24., 14.),
    };
    let detail = (!log.is_empty()).then(|| {
        let (words, mark) = match screen.details {
            true => (common::LESS, Icon::ChevronUp),
            false => (common::DETAILS, Icon::ChevronDown),
        };
        let detail = button("why", words.say(cx))
            .link()
            .after(mark)
            .on(screen.details)
            .on_click(cx.listener(|screen, _, _, cx| screen.turn_details(cx)));
        div().flex().mt(px(10.)).ml(px(-5.)).child(detail)
    });
    let p = cx.colors();
    let below_title = |words: Text| {
        div()
            .mt(px(5.))
            .ml(px(33.))
            .child(words.wrap().color(p.fg_2))
    };
    let raw = problem
        .raw
        .map(|raw| below_title(text(raw).style(Type::of(14., 400, 22.)).mono()));
    let note = problem
        .note
        .map(|note| below_title(text(note).style(Type::of(14., 400, 22.))));
    let title = title_of(problem.title, is_small);
    let inside = (screen.details && !log.is_empty()).then(|| {
        div()
            .mt(px(4.))
            .mb(px(8.))
            .px(px(16.))
            .py(px(10.))
            .rounded(px(8.))
            .bg(p.bg_deep)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(16.))
                    .min_h(px(38.))
                    .child(text(words::GAMES_LOG.say(cx)).style(Type::BODY).bold())
                    .children(copy),
            )
            .child(
                text(log.clone())
                    .style(Type::of(14., 400, 21.))
                    .mono()
                    .wrap()
                    .color(p.fg_2),
            )
    });
    div()
        .flex()
        .flex_col()
        .pt(px(above))
        .px(px(sides))
        .pb(px(below))
        .rounded(px(10.))
        .bg(p.surface)
        .border_1()
        .border_color(p.line)
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(16.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .flex_1()
                        .min_w_0()
                        .gap(px(10.))
                        .child(icon(Icon::Alert, 23., p.warn))
                        .child(div().flex_1().min_w_0().child(title.color(p.fg))),
                )
                .child(
                    div()
                        .flex()
                        .flex_none()
                        .gap(px(8.))
                        .children(problem.other)
                        .children(problem.action),
                ),
        )
        .children(raw)
        .children(note)
        .children(detail)
        .children(inside)
}

/// The game begins all the same, wherever it is started, and its translations may be missing.
fn without_mangchi(screen: &PackScreen, why: &SharedString, is_short: bool, cx: &mut Cx) -> Div {
    let aside =
        icon_button("put-aside", Icon::X, common::CLOSE.say(cx)).on_click(ask(Act::PutAside, cx));
    let detail = button("why-without", common::DETAILS.say(cx))
        .link()
        .after(if screen.details {
            Icon::ChevronUp
        } else {
            Icon::ChevronDown
        })
        .on(screen.details)
        .on_click(cx.listener(|screen, _, _, cx| screen.turn_details(cx)));
    let p = cx.colors();
    let why = screen.details.then(|| {
        let why = text(why.clone()).style(Type::KEY).wrap();
        div().ml(px(33.)).child(why.color(p.fg_2))
    });
    div()
        .flex()
        .flex_col()
        .gap(px(6.))
        .px(px(16.))
        .py(px(if is_short { 6. } else { 10. }))
        .rounded(px(8.))
        .bg(p.surface)
        .border_1()
        .border_color(p.line)
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .child(icon(Icon::Alert, 23., p.warn))
                .child(
                    div().flex_1().min_w_0().child(
                        text(words::WITHOUT_MANGCHI.say(cx))
                            .style(Type::ROW)
                            .wrap()
                            .color(p.fg),
                    ),
                )
                .child(detail)
                .child(aside),
        )
        .children(why)
}
