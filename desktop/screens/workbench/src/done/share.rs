//! Giving a translation to everybody on moru.gg: what that means, before anything is sent, and what has come of it.

use gpui::{
    AnyElement, App, ClickEvent, ClipboardItem, ClipboardKind, Context, Div, Focusable,
    IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, Window, div, px,
};
use moru_frame::{Place, Word, words as common};
use moru_ui::{
    Button, Colors, Icon, Single, Touch, Turn, Type, button, checkbox, icon, is_short, pressable,
    question, saying, text, waits,
};

use crate::{
    Workbench,
    data::{Act, Brings, Done, Follow, Hold, Stage},
    parts, words,
};

/// How far it has come.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stands {
    /// It has no name to be shared by.
    Unnamed,
    Asks,
    Goes,
    /// It goes up by itself once the way there is open again.
    Waits(Hold),
    Shared,
}

impl Stands {
    fn of(done: &Done) -> Self {
        match done.share {
            Follow::Waiting { hold: Hold::Name } => Self::Unnamed,
            Follow::Waiting { hold } => Self::Waits(hold),
            Follow::Doing => Self::Goes,
            Follow::Done if done.url.is_some() => Self::Shared,
            _ if !done.named => Self::Unnamed,
            _ => Self::Asks,
        }
    }
}

pub(super) fn view(
    screen: &Workbench,
    done: &Done,
    window: &mut Window,
    cx: &mut Context<Workbench>,
) -> AnyElement {
    match Stands::of(done) {
        Stands::Unnamed => names(screen, done, window, cx),
        Stands::Asks => asks(screen, done, window, cx),
        Stands::Goes => goes(screen, done, window, cx),
        Stands::Waits(hold) => stands_by(screen, done, hold, window, cx),
        Stands::Shared => shared(screen, done, window, cx),
    }
    .into_any_element()
}

fn title(words: SharedString, window: &Window, cx: &App) -> impl IntoElement + use<> {
    question(words, window).color(cx.colors().fg)
}

/// Two answers beside each other, both as wide.
fn answers(first: Button, second: Button, window: &Window) -> Div {
    let half = |button: Button| {
        let button = button.wide().tall(48.).lettering(16.);
        div().flex_1().min_w_0().child(button)
    };
    div()
        .flex()
        .gap(px(12.))
        .mt(px(if is_short(window) { 10. } else { 20. }))
        .child(half(first))
        .child(half(second))
}

fn home(cx: &mut Context<Workbench>) -> Button {
    button("packs", words::TO_PACKS.say(cx))
        .icon(Icon::Grid)
        .on_click(cx.listener(|screen, _, window, cx| screen.go(Place::Home, window, cx)))
}

// --- Before it goes ---

fn asks(
    screen: &Workbench,
    done: &Done,
    window: &mut Window,
    cx: &mut Context<Workbench>,
) -> Single {
    let always = screen.always_shares.unwrap_or(done.always_shares);
    let asks_first = done.asks_first;
    let no = button("decline", words::DONT_SHARE.say(cx)).on_click(cx.listener(
        move |screen, _, window, cx| {
            if asks_first {
                screen.act(Act::SkipSharing, cx);
            }
            screen.close_sharing(window, cx);
        },
    ));
    let was_always = done.always_shares;
    let has_note = done.note.is_some();
    let yes = button("publish", words::SHARE_IT.say(cx))
        .primary()
        .icon(Icon::Upload)
        .on_click(cx.listener(move |screen, _, _, cx| {
            if always != was_always {
                screen.act(Act::AlwaysShare(always), cx);
            }
            let share = match has_note {
                true => Act::ShareWith(screen.note.read(cx).words().trim().to_owned().into()),
                false => Act::Share,
            };
            screen.act(share, cx);
        }));
    let failed = match &done.share {
        Follow::Failed { problem } => Some(problem),
        _ => done.problem.as_ref(),
    };
    let failed = failed.map(|problem| {
        let failed = parts::went_wrong("share", problem, screen, cx);
        div().mt(px(12.)).child(failed)
    });
    let consent = consent(always, window, cx);
    super::page("share", screen, done, window, cx)
        .child(title(words::SHARE_ASK.say(cx), window, cx))
        .children(failed)
        .child(what(done, window, cx))
        .child(terms(done, window, cx))
        .child(whose(done, window, cx))
        .children(has_note.then(|| note(screen, window, cx)))
        .child(consent)
        .child(answers(no, yes, window))
}

/// What everybody will see.
fn what(done: &Done, window: &Window, cx: &App) -> Div {
    let p = cx.colors();
    let known = [done.pack.version.as_ref(), Some(&done.model)];
    let known = known.into_iter().flatten().filter(|part| !part.is_empty());
    let known = known.map(|part| &**part).collect::<Vec<_>>().join(" / ");
    let name = text(done.pack.name.clone()).style(Type::of(15., 700, 22.));
    let known = text(known).style(Type::of(14., 400, 18.));
    let (above, around) = match is_short(window) {
        true if done.brings.is_some() => (8., 8.),
        true => (14., 16.),
        false => (24., 16.),
    };
    let pack = div()
        .flex()
        .items_center()
        .gap(px(14.))
        .px(px(18.))
        .py(px(around))
        .child(parts::emblem(&done.pack, 38., cx))
        .child(
            div()
                .min_w_0()
                .child(name.ellipsis().color(p.fg))
                .child(div().mt(px(3.)).child(known.ellipsis().color(p.fg_muted))),
        );
    div()
        .mt(px(above))
        .rounded(px(10.))
        .bg(p.surface)
        .border_1()
        .border_color(p.line)
        .child(pack)
        .children(done.brings.as_ref().map(|of| brings(of, around, cx)))
}

/// It isn't all of the pack, and whoever gets it is to know what it is without the rest.
fn brings(of: &Brings, around: f32, cx: &App) -> Div {
    let p = cx.colors();
    let has = match of.is_supplement {
        true => words::SUPPLEMENT,
        false => words::PART,
    };
    let has = words::counted(has, "n", of.lines, cx);
    let rest = [
        (words::REST_IS_ON_SITE, of.on_site),
        (words::REST_IS_ELSEWHERE, of.elsewhere),
        (words::REST_WAS_LEFT_OUT, of.left_out),
        (words::REST_FAILED, of.failed),
    ];
    let rest = rest.into_iter().filter(|(_, lines)| *lines > 0);
    let rest = rest.map(|(word, lines)| words::counted(word, "n", lines, cx));
    let rest = rest.collect::<Vec<_>>().join(" · ");
    div()
        .px(px(18.))
        .py(px(around - 4.))
        .border_t_1()
        .border_color(p.line)
        .child(
            text(has)
                .style(Type::of(14., 600, 21.))
                .tabular()
                .color(p.fg),
        )
        .child(
            text(rest)
                .style(Type::of(14., 400, 20.))
                .tabular()
                .wrap()
                .color(p.fg_muted),
        )
}

/// What cannot be taken back, and what can.
fn terms(done: &Done, window: &Window, cx: &App) -> Div {
    let p = cx.colors();
    let public = match done.pack.map {
        true => words::WHAT_IS_PUBLIC_OF_MAP,
        false => words::WHAT_IS_PUBLIC,
    };
    let last = match done.account.is_some() {
        true => (Icon::Info, p.fg_muted, words::CAN_BE_DELETED),
        false => (Icon::Alert, p.warn, words::STAYS_FOREVER),
    };
    let all = [
        (Icon::Download, p.fg_muted, words::EVERYBODY_GETS_IT),
        (Icon::Languages, p.fg_muted, public),
        last,
    ];
    let row = |(sign, color, word): (Icon, gpui::Hsla, Word)| {
        div()
            .flex()
            .items_center()
            .gap(px(12.))
            .child(div().flex_none().child(icon(sign, 16., color)))
            .child(
                div()
                    .min_w_0()
                    .child(text(word.say(cx)).style(Type::BODY).wrap().color(p.fg_2)),
            )
    };
    let (around, gap) = match is_short(window) {
        true if done.brings.is_some() => (10., 6.),
        true => (14., 6.),
        false => (22., 10.),
    };
    div()
        .flex()
        .flex_col()
        .gap(px(gap))
        .my(px(around))
        .children(all.map(row))
}

/// Under whose name it goes up, and how to change that.
fn whose(done: &Done, window: &Window, cx: &mut Context<Workbench>) -> Div {
    let says = match &done.account {
        _ if done.joins => words::SIGNS_IN.say(cx),
        Some(name) => words::fill(words::UNDER_THIS_NAME, &[("name", name)], cx),
        None => words::WITHOUT_A_NAME.say(cx),
    };
    let (word, act) = match &done.account {
        _ if done.joins => (words::CANCEL_SIGN_IN, Act::StopJoining),
        Some(_) => (words::SIGN_OUT, Act::LeaveSite),
        None => (words::SIGN_IN_DISCORD, Act::JoinSite),
    };
    let press = button("account", word.say(cx))
        .ghost()
        .lettering(14.)
        .sides(8.)
        .tall(32.);
    let press = match act {
        Act::JoinSite => press.icon(Icon::External),
        _ => press,
    };
    let p = cx.colors();
    let says = text(says).style(Type::of(14., 400, 22.)).wrap();
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(16.))
        .py(px(if is_short(window) { 6. } else { 10. }))
        .border_t_1()
        .border_b_1()
        .border_color(p.line)
        .child(div().min_w_0().child(says.color(p.fg_2)))
        .child(press.on_click(cx.listener(move |screen, _, _, cx| screen.act(act.clone(), cx))))
}

/// What its page will say, for whoever shares it to change or to take away.
fn note(screen: &Workbench, window: &Window, cx: &App) -> Div {
    let p = cx.colors();
    let label = text(words::NOTE.say(cx)).style(Type::of(14., 400, 22.));
    div()
        .flex()
        .items_center()
        .gap(px(16.))
        .py(px(if is_short(window) { 6. } else { 10. }))
        .border_b_1()
        .border_color(p.line)
        .child(div().flex_none().child(label.color(p.fg_2)))
        .child(div().flex_1().min_w_0().child(screen.note.clone()))
}

/// All of its line turns it.
fn consent(on: bool, window: &mut Window, cx: &mut Context<Workbench>) -> impl IntoElement + use<> {
    let name = words::NEXT_TIME.say(cx);
    let touch = Touch::on("always", window, cx);
    let turn = cx.listener(move |screen: &mut Workbench, _: &ClickEvent, _, cx| {
        screen.always_shares = Some(!on);
        cx.notify();
    });
    let (height, above) = if is_short(window) {
        (35., 4.)
    } else {
        (43., 8.)
    };
    let on = match on {
        true => gpui::accesskit::Toggled::True,
        false => gpui::accesskit::Toggled::False,
    };
    let is_on = on == gpui::accesskit::Toggled::True;
    let row = pressable("always", name.clone(), &touch, cx)
        .role(gpui::accesskit::Role::CheckBox)
        .aria_toggled(on)
        .relative()
        .flex()
        .items_center()
        .gap(px(10.))
        .h(px(height))
        .child(checkbox("box", name.clone(), is_on).large().still())
        .child(
            text(name)
                .style(Type::BODY)
                .ellipsis()
                .color(cx.colors().fg),
        )
        .children(touch.ring(6., cx))
        .on_click(turn);
    div().flex().mt(px(above)).child(row)
}

/// A pack that doesn't say what it is called gets a name first, and is looked at under that.
fn names(
    screen: &Workbench,
    done: &Done,
    window: &mut Window,
    cx: &mut Context<Workbench>,
) -> Single {
    let nothing = screen.shared_name.read(cx).words().trim().is_empty();
    let (asks, label) = match done.pack.map {
        true => (words::WHICH_MAP, words::MAP_NAME),
        false => (words::WHOSE_IS_IT, words::PACK_NAME),
    };
    let on = button("check-name", words::LOOK_AT_UPLOAD.say(cx))
        .primary()
        .icon(Icon::ArrowRight)
        .wide()
        .tall(48.)
        .disabled(nothing)
        .on_click(cx.listener(|screen, _, _, cx| screen.name_it(cx)));
    let failed = done.problem.as_ref().map(|problem| {
        let failed = parts::went_wrong("name", problem, screen, cx);
        div().mt(px(12.)).child(failed)
    });
    let label = text(label.say(cx)).style(Type::BODY).color(cx.colors().fg);
    // Its name is what is missing here, so the way back goes without one.
    let back = button("back", common::BACK.say(cx))
        .ghost()
        .icon(Icon::ArrowLeft)
        .on_click(cx.listener(|screen, _, window, cx| screen.back(window, cx)));
    let below = if is_short(window) { 10. } else { 16. };
    super::column("name", screen, window)
        .child(div().flex().ml(px(-10.)).mb(px(below)).child(back))
        .child(title(asks.say(cx), window, cx))
        .children(failed)
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .mt(px(22.))
                .child(label)
                .child(screen.shared_name.clone()),
        )
        .child(div().mt(px(28.)).child(on))
}

// --- On its way ---

fn goes(
    screen: &Workbench,
    done: &Done,
    window: &mut Window,
    cx: &mut Context<Workbench>,
) -> Single {
    let home = home(cx);
    super::page("goes", screen, done, window, cx)
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .child(waits("goes-up").at_once())
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(title(words::SHARES.say(cx), window, cx)),
                ),
        )
        .child(saying(done.pack.name.clone(), window, cx))
        .child(div().flex().mt(px(28.)).child(home))
}

fn stands_by(
    screen: &Workbench,
    done: &Done,
    hold: Hold,
    window: &mut Window,
    cx: &mut Context<Workbench>,
) -> Single {
    let word = match hold {
        Hold::Network => words::WHEN_ONLINE,
        _ => words::WHEN_SITE_IS_BACK,
    };
    let is_in = matches!(done.place, Follow::Done) && !done.pack.map;
    let says = match is_in {
        true => words::NOT_THERE_YET,
        false => words::ONLY_HERE_YET,
    };
    let skip = button("skip", words::SKIP_SHARING.say(cx))
        .ghost()
        .on_click(cx.listener(|screen, _, window, cx| {
            screen.act(Act::SkipSharing, cx);
            screen.close_sharing(window, cx);
        }));
    let home = home(cx);
    super::page("waits", screen, done, window, cx)
        .child(title(word.say(cx), window, cx))
        .child(saying(says.say(cx), window, cx))
        .child(answers(home, skip, window))
}

// --- There ---

/// `https://moru.gg/ko/pack/7c1e0b5a…5d20c8e41f97`: somebody knows the page by its beginning and its end.
fn short_address(url: &str) -> String {
    let start = url.rfind('/').map_or(0, |at| at + 1);
    let id = &url[start..];
    let parts = (id.find('-'), id.rfind('-'));
    match parts {
        (Some(first), Some(last)) if first < last => {
            format!("{}…{}", &url[..start + first], &id[last + 1..])
        }
        _ => url.to_owned(),
    }
}

fn shared(
    screen: &Workbench,
    done: &Done,
    window: &mut Window,
    cx: &mut Context<Workbench>,
) -> Single {
    let url = done.url.clone().unwrap_or_default();
    let address = text(short_address(&url)).style(Type::BODY);
    let copy = button("copy-link", words::COPY_LINK.say(cx))
        .ghost()
        .icon(Icon::Copy)
        .on_click(cx.listener(move |screen, _, _, cx| screen.copy_link(&url, cx)));
    let open = button("open-link", words::OPEN_LINK.say(cx))
        .primary()
        .icon(Icon::External)
        .on_click(cx.listener(|screen, _, _, cx| screen.act(Act::OpenSite, cx)));
    let p = cx.colors();
    let card = div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(16.))
        .my(px(22.))
        .px(px(14.))
        .py(px(10.))
        .rounded(px(8.))
        .bg(p.surface)
        .border_1()
        .border_color(p.line)
        .child(div().min_w_0().child(address.ellipsis().color(p.fg)))
        .child(copy);
    // The page there still has the lines as they were before somebody changed them here.
    let again = done.behind.share.then(|| {
        let send = button("share-again", words::SHARE_FIXES.say(cx))
            .icon(Icon::Upload)
            .on_click(cx.listener(|screen, _, _, cx| screen.act(Act::Share, cx)));
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(16.))
            .mb(px(22.))
            .child(super::rest(words::FIXES_NOT_SHARED.say(cx), 0., cx))
            .child(send)
    });
    super::page("shared", screen, done, window, cx)
        .child(title(words::IS_SHARED.say(cx), window, cx))
        .child(card)
        .children(again)
        .child(div().flex().child(open))
}

impl Workbench {
    /// Goes to moru.gg's part of the page: what is asked first, or how it stands there.
    pub(crate) fn open_sharing(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        (self.is_sharing, self.always_shares) = (true, None);
        self.turn_to(Turn::On, cx);
        let stage = self.desk.read(cx).stage(&self.pack);
        let is_unnamed = match stage {
            Stage::Done(done) => {
                self.lay_note_out(Some(&done), cx);
                Stands::of(&done) == Stands::Unnamed
            }
            _ => false,
        };
        match is_unnamed {
            true => window.focus(&self.shared_name.focus_handle(cx), cx),
            false => window.focus(&self.focus, cx),
        }
    }

    /// Back to what came of the translation.
    pub(crate) fn close_sharing(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.is_sharing = false;
        self.turn_to(Turn::Back, cx);
        window.focus(&self.focus, cx);
    }

    /// Has what its page could say ready to be changed. What somebody has made of it stays as long as it is about the same.
    pub(super) fn lay_note_out(&mut self, done: Option<&Done>, cx: &mut Context<Self>) {
        let note = done.and_then(|done| done.note.as_ref());
        let note = note.map(|note| note.say(cx));
        if note == self.noted {
            return;
        }
        let words = note.clone().unwrap_or_default();
        self.note.update(cx, |field, cx| {
            field.set_words(words, cx);
            field.show_start(cx);
        });
        self.noted = note;
    }

    /// Shares it by the name that was typed.
    pub(crate) fn name_it(&mut self, cx: &mut Context<Self>) {
        let name = self.shared_name.read(cx).words().trim().to_owned();
        if !name.is_empty() {
            self.act(Act::Name(name.into()), cx)
        }
    }

    pub(super) fn copy_link(&mut self, url: &SharedString, cx: &mut Context<Self>) {
        let link = ClipboardItem::new_string(url.to_string());
        cx.write_clipboard(ClipboardKind::Standard, link);
        self.say(words::LINK_COPIED.say(cx), cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sample;

    #[test]
    fn nothing_goes_up_before_somebody_was_asked() {
        for (name, stands) in [
            ("done", Stands::Asks),
            ("done-asking-failed", Stands::Asks),
            ("done-asking-based", Stands::Asks),
            ("done-asking-supplement", Stands::Asks),
            ("done-name", Stands::Unnamed),
            ("done-sending", Stands::Goes),
            ("done-waiting", Stands::Waits(Hold::Network)),
            ("done-shared", Stands::Shared),
        ] {
            let Stage::Done(done) = sample::state(name) else {
                panic!("{name} isn't done")
            };
            assert_eq!(Stands::of(&done), stands, "{name}");
        }
    }

    #[test]
    fn a_page_is_known_by_the_ends_of_its_address() {
        let long = "https://moru.gg/ko/pack/7c1e0b5a-42d8-4f6b-9a3e-5d20c8e41f97";
        assert_eq!(
            short_address(long),
            "https://moru.gg/ko/pack/7c1e0b5a…5d20c8e41f97"
        );
        for whole in ["https://moru.gg/ko/map/12", "moru.gg/a-b"] {
            assert_eq!(short_address(whole), whole);
        }
    }
}
