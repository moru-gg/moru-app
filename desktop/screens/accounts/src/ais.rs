//! 「AI 연결」: what translates, and how one comes to have it. It is a part of the settings, and stands wherever an AI is
//! needed that isn't connected yet.

#[cfg(test)]
mod tests;
mod words;

use gpui::{
    AnyElement, App, AppContext as _, ClickEvent, ClipboardItem, ClipboardKind, Context, Div,
    Entity, EventEmitter, Focusable as _, Hsla, InteractiveElement, IntoElement, KeyDownEvent,
    ParentElement, Render, ScrollHandle, SharedString, StatefulInteractiveElement, Styled,
    Subscription, WeakEntity, Window, div, prelude::FluentBuilder, px,
};
use moru_frame::{Desk, Place, Section, Shell, Word, among_settings, say, words as common};
use moru_ui::{
    Button, Colors, Field, FieldEvent, Icon, Mood, Room, Touch, Type, button, icon, is_short,
    praise, pressable, question, saying, stuck, text, waits,
};

pub use self::words::SERVER;
use crate::{
    data::{
        Accounts as Known, Act, Ai, AiKind, Failed, Given, Reconnect, Source, Stands, Step, Why,
    },
    parts::{Press, WithCode, code_entry},
    words::KEYCHAIN,
};

/// Where it stands. What it asks and says there differs, what can be done doesn't.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Within {
    /// A screen of its own among the settings.
    Settings,
    /// The first start.
    First,
    /// Before a translation that has nothing to make it.
    Start,
}

/// New translations are made with this one from now on, because somebody said so here.
pub struct Chosen(pub SharedString);

impl EventEmitter<Chosen> for Ais {}

pub struct Ais {
    desk: Entity<Desk<dyn Source>>,
    shell: WeakEntity<Shell>,
    within: Within,
    scroll: ScrollHandle,
    /// All that one could connect is unfolded.
    shows_others: bool,
    /// The one whose key or address is asked for.
    asks_for: Option<SharedString>,
    address: Entity<Field>,
    model: Entity<Field>,
    key: Entity<Field>,
    /// The one that was picked here, until new translations are made with it.
    picked: Option<SharedString>,
    reconnecting: Option<Reconnect>,
    _watch: Vec<Subscription>,
}

type Cx<'a> = Context<'a, Ais>;

enum Page<'a> {
    /// It isn't known yet what there is.
    Looks,
    List,
    /// Its key is asked for, or its address.
    Asks(&'a Ai),
    /// Somebody signs in to it elsewhere.
    Waits(&'a Ai, &'a Step),
}

impl Ais {
    pub fn new(
        desk: Entity<Desk<dyn Source>>,
        shell: WeakEntity<Shell>,
        within: Within,
        window: &mut Window,
        cx: &mut Cx,
    ) -> Self {
        let mut field = |id: &'static str, hint: SharedString| {
            cx.new(|cx| Field::new(id, hint, window, cx).high(42.).sunk())
        };
        let (address, model) = (
            field("address", "https://".into()),
            field("model", SharedString::default()),
        );
        let key = cx.new(|cx| {
            let field = Field::new("key", SharedString::default(), window, cx);
            field.high(42.).sunk().secret()
        });
        let mut watch = vec![
            cx.observe_in(&desk, window, |ais, _, window, cx| {
                ais.follow_reconnect(window, cx);
                ais.look_at_picked(window, cx);
                cx.notify();
            }),
            say(&desk, &shell, cx),
        ];
        for field in [&address, &model, &key] {
            watch.push(cx.subscribe(field, |ais, _, event, cx| match event {
                FieldEvent::Submitted => ais.give(cx),
                // What it says decides whether there is anything to connect.
                _ => cx.notify(),
            }));
        }
        let mut this = Self {
            desk,
            shell,
            within,
            scroll: ScrollHandle::new(),
            shows_others: false,
            asks_for: None,
            address,
            model,
            key,
            picked: None,
            reconnecting: None,
            _watch: watch,
        };
        this.follow_reconnect(window, cx);
        this
    }

    fn follow_reconnect(&mut self, window: &mut Window, cx: &mut Cx) {
        if self.within != Within::Settings {
            return;
        }
        let known = self.desk.read(cx).accounts();
        let Some(reconnect) = known.reconnect.as_ref() else {
            return;
        };
        if self.reconnecting.as_ref() == Some(reconnect) {
            return;
        }
        let Some((provider, model)) = reconnect.model.split_once('/') else {
            return;
        };
        let id: SharedString = provider.to_owned().into();
        let ai = known.ais.iter().find(|ai| ai.id == id);
        let Some(ai) = ai else { return };
        self.reconnecting = Some(reconnect.clone());
        self.picked = Some(id.clone());
        if matches!(ai.kind, AiKind::Key | AiKind::Server)
            && !matches!(provider, "claude-code" | "chatgpt" | "openai-codex")
        {
            self.picked = None;
            self.ask_for(id, window, cx);
            if let Some(address) = &reconnect.address {
                self.address
                    .update(cx, |field, cx| field.set_words(address.clone(), cx));
                self.model
                    .update(cx, |field, cx| field.set_words(model.to_owned(), cx));
            }
        }
        self.act(Act::OpenedRole(reconnect.model.clone()), cx);
    }

    fn act(&mut self, act: Act, cx: &mut Cx) {
        self.desk
            .update(cx, |desk, cx| desk.act(cx, |source| source.act(act)));
    }

    /// One page back in here. False on the first one, from which whoever shows this leads back.
    pub fn go_back(&mut self, cx: &mut Cx) -> bool {
        let known = self.desk.read(cx).accounts();
        let waits = matches!(self.page(&known), Page::Waits(..));
        if waits || known.connecting.is_some() {
            self.picked = None;
            self.act(Act::CancelConnecting, cx);
        }
        let asked = self.asks_for.take().is_some();
        if asked {
            self.reconnecting = None;
            self.shows_others = true;
            self.empty_fields(cx);
        }
        cx.notify();
        waits || asked
    }

    pub fn show_others(&mut self, show: bool, cx: &mut Cx) {
        self.shows_others = show;
        cx.notify();
    }

    /// Asks for the key of one, or for the address of a server.
    pub fn ask_for(&mut self, id: SharedString, window: &mut Window, cx: &mut Cx) {
        let known = self.desk.read(cx).accounts();
        let Some(ai) = known.ais.iter().find(|ai| ai.id == id) else {
            return;
        };
        let is_server = ai.kind == AiKind::Server;
        let hint = match is_server {
            true => words::IF_ASKED.say(cx),
            false => words::paste(&ai.maker, cx),
        };
        self.key.update(cx, |key, cx| key.set_hint(hint, cx));
        self.empty_fields(cx);
        self.asks_for = Some(id);
        let first = if is_server { &self.address } else { &self.key };
        let focus = first.focus_handle(cx);
        window.focus(&focus, cx);
        cx.notify();
    }

    /// Has somebody sign in to one, as its line in the list does.
    pub fn sign_in(&mut self, id: SharedString, cx: &mut Cx) {
        self.pick(&id, Act::Connect(id.clone()), cx);
    }

    /// Nothing is asked for here, and nobody signs in.
    pub fn is_idle(&self, cx: &App) -> bool {
        self.asks_for.is_none() && self.desk.read(cx).accounts().connecting.is_none()
    }

    fn empty_fields(&mut self, cx: &mut Cx) {
        for field in [&self.address, &self.model, &self.key] {
            field.update(cx, |field, cx| field.set_words("", cx));
        }
    }

    /// What the fields say, once that is enough to connect with.
    fn given(&self, ai: &Ai, cx: &App) -> Option<Given> {
        let words = |field: &Entity<Field>| SharedString::from(field.read(cx).words().trim());
        let (address, model, key) = (words(&self.address), words(&self.model), words(&self.key));
        if ai.kind != AiKind::Server {
            return (!key.is_empty()).then_some(Given { key, server: None });
        }
        let host = ["http://", "https://"]
            .iter()
            .find_map(|scheme| address.strip_prefix(scheme));
        let is_enough = host.is_some_and(|host| !host.is_empty()) && !model.is_empty();
        is_enough.then_some(Given {
            key,
            server: Some((address, model)),
        })
    }

    fn give(&mut self, cx: &mut Cx) {
        let known = self.desk.read(cx).accounts();
        let is_busy = known.connecting.as_ref().is_some_and(is_going_on);
        if let Page::Asks(ai) = self.page(&known)
            && let Some(given) = self.given(ai, cx)
            && !is_busy
        {
            let act = if self.reconnecting.is_some() {
                Act::GiveRoleKey(ai.id.clone(), given)
            } else {
                Act::GiveKey(ai.id.clone(), given)
            };
            self.pick(&ai.id, act, cx);
        }
    }

    /// Does what makes new translations use it.
    fn pick(&mut self, id: &SharedString, act: Act, cx: &mut Cx) {
        self.picked = Some(id.clone());
        self.act(act, cx);
    }

    /// Whether the one that was picked here is in use by now.
    fn look_at_picked(&mut self, window: &mut Window, cx: &mut Cx) {
        let known = self.desk.read(cx).accounts();
        let for_role = self.reconnecting.is_some();
        let used = known.ais.iter().find(|ai| {
            self.picked.as_ref() == Some(&ai.id)
                && (ai.in_use || for_role && matches!(ai.stands, Stands::Connected | Stands::Ready))
                && known.connecting.is_none()
        });
        let Some(ai) = used else { return };
        self.reconnecting = None;
        self.picked = None;
        self.asks_for = None;
        self.shows_others = false;
        self.empty_fields(cx);
        if !for_role {
            cx.emit(Chosen(ai.id.clone()));
        }
        if self.within != Within::Settings {
            return;
        }
        let saved = words::saved(&called(ai, cx), cx);
        let shell = self.shell.clone();
        // The desk is still in the middle of telling everybody.
        window.defer(cx, move |window, cx| {
            let done = |shell: &mut Shell, cx: &mut Context<Shell>| {
                shell.say(saved, cx);
                // Whoever came only for this goes on where it was needed.
                shell.is_done(window, cx);
            };
            shell.update(cx, done).ok();
        });
    }

    fn copy(&mut self, code: &SharedString, cx: &mut Cx) {
        let code = ClipboardItem::new_string(code.to_string());
        cx.write_clipboard(ClipboardKind::Standard, code);
        let copied = words::COPIED.say(cx);
        self.shell
            .update(cx, |shell, cx| shell.say(copied, cx))
            .ok();
    }

    fn page<'a>(&self, known: &'a Known) -> Page<'a> {
        let find = |id: &SharedString| known.ais.iter().find(|ai| ai.id == *id);
        if let Some(connecting) = known.connecting.as_ref().filter(|one| is_going_on(one))
            && let Some(ai) = find(&connecting.id).filter(|ai| ai.kind == AiKind::Plan)
        {
            return Page::Waits(ai, &connecting.step);
        }
        match self.asks_for.as_ref().and_then(find) {
            Some(ai) => Page::Asks(ai),
            None if known.looking => Page::Looks,
            None => Page::List,
        }
    }

    /// What it is about here, and what one has to know for it.
    fn heading(
        &self,
        page: &Page,
        known: &Known,
        cx: &App,
    ) -> (SharedString, Option<SharedString>) {
        match page {
            Page::Looks => (words::TITLE.say(cx), None),
            Page::Waits(ai, step) => {
                let note = match (self.within, step) {
                    (Within::Settings, Step::Code(_)) => None,
                    (Within::Settings, _) => Some(words::NOT_BACK.say(cx)),
                    (Within::First, _) => Some(words::AFTER_SIGN_IN.say(cx)),
                    (Within::Start, _) => Some(words::to_translation(&ai.name, cx)),
                };
                (words::IN_BROWSER.say(cx), note)
            }
            Page::Asks(ai) if ai.kind == AiKind::Server => {
                (words::ADD_SERVER.say(cx), Some(words::SERVER_FOR.say(cx)))
            }
            Page::Asks(ai) => (words::BY_KEY.say(cx), Some(words::pays(&ai.maker, cx))),
            Page::List => {
                let found = !found(known).is_empty();
                let title = match (self.within, found) {
                    (Within::Settings, _) => words::TITLE,
                    (_, true) => words::FOUND,
                    (Within::First, false) => words::AT_FIRST,
                    (Within::Start, false) => words::TO_START,
                };
                let note = match (known.ais.iter().any(Ai::is_connected), found) {
                    (true, _) => words::FROM_NEXT_ON,
                    (false, true) => words::FOUND_HERE,
                    (false, false) => words::SIGNS_IN_FREE,
                };
                (title.say(cx), Some(note.say(cx)))
            }
        }
    }

    /// Those that are connected, or the ones to connect as long as there are none, and behind a word all the others.
    fn list(&self, known: &Known, window: &mut Window, cx: &mut Cx) -> Div {
        let (connected, away): (Vec<&Ai>, Vec<&Ai>) =
            known.ais.iter().partition(|ai| ai.is_connected());
        let offered: Vec<&Ai> = match (connected.is_empty(), found(known)) {
            (false, _) => Vec::new(),
            (true, found) if !found.is_empty() => found,
            // The first of them is the one most people have.
            (true, _) => {
                let mut plans = away.iter().copied();
                plans
                    .find(|ai| ai.kind == AiKind::Plan)
                    .into_iter()
                    .collect()
            }
        };
        let is_offered = |ai: &Ai| offered.iter().any(|one| one.id == ai.id);
        let others: Vec<&Ai> = away.into_iter().filter(|ai| !is_offered(ai)).collect();
        let trouble = self.trouble(known, cx);
        let lines: Vec<Line> = match connected.is_empty() {
            true => offered
                .iter()
                .enumerate()
                .map(|(ix, ai)| {
                    offer(
                        ai,
                        ix == 0 && trouble.is_none(),
                        false,
                        self.within,
                        window,
                        cx,
                    )
                })
                .collect(),
            false => {
                // The one in use first.
                let (used, rest): (Vec<&Ai>, Vec<&Ai>) =
                    connected.into_iter().partition(|ai| ai.in_use);
                used.into_iter()
                    .chain(rest)
                    .map(|ai| self.connected(ai, known.offline, window, cx))
                    .collect()
            }
        };
        // Without anything to stand before them there is nothing to fold them behind.
        let folds = !lines.is_empty();
        let is_open = self.shows_others || !folds;
        let (after_trouble, around) = match is_short(window) {
            true => (10., 4.),
            false => (14., 10.),
        };
        let trouble = trouble.map(|trouble| div().mb(px(after_trouble)).child(trouble));
        let handle = (folds && !others.is_empty()).then(|| self.fold(cx).my(px(around)));
        let local = others.iter().find(|ai| ai.kind == AiKind::Local);
        let local = local.filter(|_| self.within == Within::Start && !is_open);
        let locally = local.map(|ai| {
            let id = ai.id.clone();
            let locally = button("locally", words::LOCALLY.say(cx))
                .in_row()
                .lettering(14.)
                .wide()
                .icon(Icon::Monitor)
                .on_click(
                    cx.listener(move |ais, _, _, cx| ais.pick(&id, Act::Translate(id.clone()), cx)),
                );
            div().mt(px(12.)).child(locally)
        });
        let all = (is_open && !others.is_empty()).then(|| self.others(&others, window, cx));
        div()
            .flex()
            .flex_col()
            .children(trouble)
            .when(folds, |list| list.child(plate_of(lines, cx)))
            .children(handle)
            .children(all)
            .children(locally)
    }

    /// What keeps the ones that are connected from translating, and what helps.
    fn trouble(&self, known: &Known, cx: &mut Cx) -> Option<AnyElement> {
        let expired = known.ais.iter().find(|ai| ai.stands == Stands::SignedOut);
        let failed = known.connecting.as_ref().and_then(|connecting| {
            let Step::Failed(failed) = &connecting.step else {
                return None;
            };
            let ai = known.ais.iter().find(|ai| ai.id == connecting.id)?;
            (ai.kind == AiKind::Plan).then_some((ai, failed))
        });
        if let Some((ai, failed)) = failed {
            return Some(not_signed_in(ai, failed, cx).into_any_element());
        }
        let (title, says, help) = match (known.offline, expired) {
            (true, _) if known.ais.iter().any(Ai::is_connected) => (
                words::OFFLINE.say(cx),
                words::KEPT.say(cx),
                button("look-again", words::LOOK_AGAIN.say(cx))
                    .in_row()
                    .primary()
                    .icon(Icon::Refresh)
                    .on_click(ask(Act::LookAgain, cx)),
            ),
            (false, Some(ai)) => (
                words::expired(&called(ai, cx), cx),
                words::RESUMES.say(cx),
                again(ai, cx).primary(),
            ),
            _ => return None,
        };
        let p = cx.colors();
        let problem = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(16.))
            .px(px(20.))
            .py(px(18.))
            .rounded(px(10.))
            .bg(p.warn_soft)
            .border_1()
            .border_color(p.warn)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        text(title)
                            .style(Type::of(15., 640, 22.))
                            .wrap()
                            .color(p.fg),
                    )
                    .child(
                        div().mt(px(2.)).child(
                            text(says)
                                .style(Type::of(14., 430, 20.))
                                .wrap()
                                .color(p.fg_2),
                        ),
                    ),
            )
            .child(div().flex_none().child(help));
        Some(problem.into_any_element())
    }

    /// One that is connected, how it stands, and what can be done with it.
    fn connected(&self, ai: &Ai, offline: bool, window: &Window, cx: &mut Cx) -> Line {
        // What runs on this computer needs no network.
        let is_unsure = ai.stands == Stands::Silent || offline && ai.kind != AiKind::Local;
        let is_signed_out = ai.stands == Stands::SignedOut;
        let is_active = ai.in_use && !is_unsure && !is_signed_out;
        let status = match (is_unsure, is_signed_out, is_active) {
            (true, _, _) => Some((words::UNSURE, Mood::Warn)),
            (_, true, _) => Some((words::SIGNED_OUT, Mood::Warn)),
            (_, _, true) => Some((words::ACTIVE, Mood::Good)),
            _ => None,
        };
        let costs = match ai.kind {
            AiKind::Plan => words::NO_EXTRA.say(cx),
            AiKind::Key => words::pays(&ai.maker, cx),
            AiKind::Server => words::NO_PRICE.say(cx),
            AiKind::Local => words::FREE.say(cx),
        };
        let about = match &ai.model {
            Some(model) => format!("{model} / {costs}").into(),
            None => costs,
        };
        let mark = status.map(|(word, mood)| standing(word.say(cx), mood, cx).into_any_element());
        let id = ai.id.clone();
        let uses = (!is_active && !is_signed_out && !is_unsure).then(|| {
            button(format!("use-{id}"), words::USE.say(cx))
                .in_row()
                .named(format!("{}: {}", called(ai, cx), words::USE.say(cx)))
                .on_click(
                    cx.listener(move |ais, _, _, cx| ais.pick(&id, Act::Translate(id.clone()), cx)),
                )
        });
        let leave = button(format!("leave-{}", ai.id), words::LEAVE.say(cx))
            .link()
            .named(format!("{}: {}", called(ai, cx), words::LEAVE.say(cx)))
            .on_click(ask(Act::Disconnect(ai.id.clone()), cx));
        let does = div().flex().items_center().gap(px(8.));
        let row = Row {
            name: called(ai, cx),
            mark,
            about: Some(about),
            does: does.children(uses).child(leave).into_any_element(),
            tight: false,
        };
        Line {
            ground: is_active.then(|| cx.colors().sage_soft),
            ..row.line(window, cx)
        }
    }

    /// The word the others are behind.
    fn fold(&self, cx: &mut Cx) -> Div {
        let is_open = self.shows_others;
        let (word, sign) = match is_open {
            true => (words::FOLD_OTHERS, Icon::ChevronUp),
            false => (words::OTHERS, Icon::ChevronDown),
        };
        let handle = button("others", word.say(cx))
            .link()
            .after(sign)
            .on(is_open)
            .on_click(cx.listener(move |ais, _, _, cx| ais.show_others(!is_open, cx)));
        div().flex().ml(px(-6.)).child(handle)
    }

    fn others(&self, others: &[&Ai], window: &mut Window, cx: &mut Cx) -> Div {
        let of = |kind: &[AiKind]| -> Vec<&Ai> {
            let all = others.iter().copied();
            all.filter(|ai| kind.contains(&ai.kind)).collect()
        };
        let mut lines = Vec::new();
        for ai in of(&[AiKind::Plan]) {
            lines.push(offer(ai, false, true, self.within, window, cx));
        }
        let keys = of(&[AiKind::Key, AiKind::Server]);
        if !keys.is_empty() {
            lines.push(section(words::BY_KEY, words::KEYS_COST, window, cx));
            for ai in keys {
                lines.push(self.takes_key(ai, window, cx));
            }
        }
        let locals = of(&[AiKind::Local]);
        if !locals.is_empty() {
            lines.push(section(words::LOCALLY, words::LOCALLY_SLOW, window, cx));
            for ai in locals {
                lines.push(offer(ai, false, true, self.within, window, cx));
            }
        }
        plate_of(lines, cx)
    }

    /// One whose key or address is asked for on a page of its own.
    fn takes_key(&self, ai: &Ai, window: &mut Window, cx: &mut Cx) -> Line {
        let (name, about) = match ai.kind {
            AiKind::Server => (words::ADD_SERVER.say(cx), Some(words::SERVER_KIND.say(cx))),
            _ => (words::key(&ai.name, cx), ai.model.clone()),
        };
        let id = SharedString::from(format!("key-{}", ai.id));
        let touch = Touch::on(id.clone(), window, cx);
        let to = ai.id.clone();
        let p = cx.colors();
        let row = pressable(id, name.clone(), &touch, cx)
            .on_click(cx.listener(move |ais, _: &ClickEvent, window, cx| {
                ais.ask_for(to.clone(), window, cx)
            }))
            .relative()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(10.))
            // 41 with the hairline over it.
            .min_h(px(40.))
            .px(px(sides(window)))
            .py(px(6.))
            .child(text(name).style(Type::of(15., 560, 22.)).color(p.fg))
            .child(
                div()
                    .flex()
                    .items_center()
                    .min_w_0()
                    .gap(px(10.))
                    .children(about.map(|about| {
                        div().min_w_0().child(
                            text(about)
                                .style(Type::of(14., 400, 22.))
                                .ellipsis()
                                .color(p.fg_2),
                        )
                    }))
                    .child(icon(Icon::ChevronRight, 16., p.fg_muted)),
            )
            .children(touch.ring_inside(6., cx));
        Line {
            ground: Some(p.surface_2.opacity(touch.over)),
            inside: row.into_any_element(),
        }
    }

    /// The key of an AI, or the address of a server with its model.
    fn form(&self, ai: &Ai, known: &Known, cx: &mut Cx) -> Div {
        let is_server = ai.kind == AiKind::Server;
        let connecting = known.connecting.as_ref().filter(|one| one.id == ai.id);
        let is_busy = connecting.is_some_and(is_going_on);
        let wrong = connecting.and_then(|connecting| match &connecting.step {
            Step::Refused => Some((words::refused(&ai.maker, cx), None)),
            Step::Unkept => Some((words::KEY_UNKEPT.say(cx), Some(KEYCHAIN.say(cx)))),
            Step::Failed(failed) => {
                Some((words::NOT_CONNECTED.say(cx), Some(failed.details.clone())))
            }
            _ => None,
        });
        let has_one = known.ais.iter().any(|ai| ai.in_use);
        let wrong = wrong.map(|(title, why)| refusal(title, why, has_one, cx));
        let label = |words: SharedString| text(words).style(Type::of(15., 580, 22.));
        let field = |field: &Entity<Field>| div().mt(px(7.)).mb(px(18.)).child(field.clone());
        let id = ai.id.clone();
        let make = button("make-key", words::MAKE_KEY.say(cx))
            .in_row()
            .ghost()
            .icon(Icon::External)
            .on_click(ask(Act::MakeKey(id), cx));
        let of = match is_server {
            true => words::API_KEY.say(cx),
            false => words::key(&ai.name, cx),
        };
        let about = match is_server {
            true => Some(words::NO_PRICE.say(cx)),
            false => self
                .reconnecting
                .as_ref()
                .map(|role| role.name.clone())
                .or_else(|| ai.model.clone()),
        };
        let can_give = self.given(ai, cx).is_some();
        let back = button("back", words::BACK.say(cx))
            .in_row()
            .ghost()
            .icon(Icon::ArrowLeft)
            .on_click(cx.listener(|ais, _, _, cx| {
                ais.go_back(cx);
            }));
        let connect = button("connect", words::CONNECT.say(cx))
            .in_row()
            .primary()
            .busy(is_busy)
            .disabled(!can_give || is_busy)
            .on_click(cx.listener(|ais, _, _, cx| ais.give(cx)));
        let p = cx.colors();
        div()
            .flex()
            .flex_col()
            .px(px(20.))
            .py(px(18.))
            .rounded(px(10.))
            .bg(p.surface)
            .border_1()
            .border_color(p.line)
            .children(wrong)
            .when(is_server, |form| {
                form.child(label(words::ADDRESS.say(cx)))
                    .child(field(&self.address))
                    .child(label(words::MODEL.say(cx)))
                    .child(field(&self.model))
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(16.))
                    .child(label(of))
                    .when(!is_server && ai.key_page.is_some(), |line| line.child(make)),
            )
            .child(field(&self.key))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(16.))
                    .child(div().flex_1().min_w_0().children(
                        about.map(|about| text(about).style(Type::SMALL).wrap().color(p.fg_muted)),
                    ))
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .items_center()
                            .gap(px(8.))
                            .child(back)
                            .child(connect),
                    ),
            )
    }

    /// Somebody signs in to it in the browser.
    fn waiting(&self, ai: &Ai, step: &Step, cx: &mut Cx) -> Div {
        if let Step::Code(code) = step {
            let stop = |ais: &mut Self, _: &ClickEvent, _: &mut Window, cx: &mut Cx| {
                ais.go_back(cx);
            };
            let stop = Box::new(cx.listener(stop));
            return self.code(ai, code, Some(stop), cx);
        }
        let is_checking = *step == Step::Checking;
        let is_part = self.within == Within::Settings;
        // Among the settings every button is a little smaller.
        let sized = |button: Button| if is_part { button.in_row() } else { button };
        let reopen = button("reopen", words::REOPEN.say(cx))
            .primary()
            .icon(Icon::External)
            .disabled(is_checking)
            .on_click(ask(Act::OpenPage, cx));
        let with_code = button("with-code", words::WITH_CODE.say(cx))
            .ghost()
            .on_click(ask(Act::ConnectWithCode, cx));
        let stop = button("stop", words::STOP.say(cx))
            .ghost()
            .on_click(cx.listener(|ais, _, _, cx| {
                ais.go_back(cx);
            }));
        let p = cx.colors();
        let line = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .h(px(62.))
            .border_t_1()
            .border_b_1()
            .border_color(p.line)
            .child(
                text(ai.name.clone())
                    .style(Type::of(15., 400, 22.))
                    .color(p.fg_2),
            )
            .child(waits("signing-in").at_once())
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(8.))
                    .ml_auto()
                    .child(sized(stop))
                    .child(sized(reopen)),
            );
        let with_code = ai.takes_code.then(|| {
            div()
                .flex()
                .when(!is_part, |under| under.justify_center())
                // Before a translation it is the last thing on the page.
                .when(self.within == Within::Start, |under| under.mt(px(18.)))
                .child(sized(with_code))
        });
        div().flex().flex_col().child(line).children(with_code)
    }

    /// The code that connects it, for a browser on another computer too. ChatGPT turns one down on its own page only, so what
    /// helps then stands here from the start.
    fn code(&self, ai: &Ai, code: &Option<SharedString>, stop: Option<Press>, cx: &mut Cx) -> Div {
        let copied = code.clone().unwrap_or_default();
        let copy = cx.listener(move |ais: &mut Self, _: &ClickEvent, _, cx| ais.copy(&copied, cx));
        let does = WithCode {
            copy: Box::new(copy),
            open: Box::new(ask(Act::OpenPage, cx)),
            stop,
        };
        let others = [
            ("new-code", words::NEW_CODE, Act::ConnectWithCode),
            ("without-code", words::WITHOUT_CODE, Act::ConnectInBrowser),
        ];
        let others = others.map(|(id, words, act)| {
            let other = button(id, words.say(cx)).link();
            other.on_click(ask(act, cx))
        });
        div()
            .child(code_entry(ai.name.clone(), code.clone(), does, cx))
            .child(codes_must_be_on(others, cx))
    }

    /// Only the code somebody is to sign in with now, for a page that says the rest itself.
    pub fn only_code(&self, cx: &mut Cx) -> Option<Div> {
        let known = self.desk.read(cx).accounts();
        match self.page(&known) {
            Page::Waits(ai, Step::Code(code)) => Some(self.code(ai, code, None, cx)),
            _ => None,
        }
    }
}

impl Render for Ais {
    fn render(&mut self, window: &mut Window, cx: &mut Cx) -> impl IntoElement {
        let known = self.desk.read(cx).accounts();
        let page = self.page(&known);
        let (title, note) = self.heading(&page, &known, cx);
        let inside = match &page {
            Page::Looks => div().child(waits("looking")),
            Page::List => self.list(&known, window, cx),
            Page::Asks(ai) => self.form(ai, &known, cx),
            Page::Waits(ai, step) => self.waiting(ai, step, cx),
        };
        let is_first = matches!(page, Page::Looks | Page::List);
        let is_known = !matches!(page, Page::Looks);
        let all = div()
            .id("ais")
            // The way back leads to the list first.
            .on_key_down(cx.listener(move |ais, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" && !is_first && ais.go_back(cx) {
                    cx.stop_propagation();
                }
            }));
        if self.within == Within::Settings {
            let here = Place::Settings(Section::Ais);
            let part = among_settings(here, &self.shell, &self.scroll, title)
                .for_experts(known.for_experts);
            let part = part.when_some(note, |part, note| part.note(note));
            return all.size_full().child(part.child(inside));
        }
        let above = match page {
            Page::Waits(_, Step::Browser | Step::Checking) => 24.,
            _ if is_short(window) => 14.,
            _ => 22.,
        };
        all.flex()
            .flex_col()
            .w_full()
            .min_w_0()
            // What it asks goes by what there is.
            .when(is_known, |all| all.child(question(title, window)))
            .children(note.map(|note| saying(note, window, cx)))
            .child(inside.mt(px(above)))
    }
}

/// For a button that asks for one thing.
fn ask(act: Act, cx: &Cx) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    cx.listener(move |ais, _, _, cx| ais.act(act.clone(), cx))
}

/// A button that has somebody sign in to this one.
fn signs_in(id: &'static str, words: Word, ai: &Ai, act: Act, cx: &Cx) -> Button {
    let ai = ai.id.clone();
    let press = cx.listener(move |ais: &mut Ais, _: &ClickEvent, _, cx| {
        ais.pick(&ai, act.clone(), cx);
    });
    button(id, words.say(cx)).in_row().on_click(press)
}

fn again(ai: &Ai, cx: &Cx) -> Button {
    let act = Act::Connect(ai.id.clone());
    signs_in("again", words::SIGN_IN_AGAIN, ai, act, cx)
}

/// Signing in came to nothing. The same way is there once more, and beside it the other one.
fn not_signed_in(ai: &Ai, failed: &Failed, cx: &Cx) -> Div {
    let title = match (failed.why, failed.with_code) {
        (Why::TooLate, true) => words::CODE_IS_OVER.say(cx),
        (Why::TooLate, false) => words::TOO_LATE.say(cx),
        (Why::Denied, true) => words::code_denied(&ai.name, cx),
        _ => words::NOT_CONNECTED.say(cx),
    };
    let with_code = |id, words| signs_in(id, words, ai, Act::ConnectWithCode, cx);
    let without = || {
        let act = Act::ConnectInBrowser;
        signs_in("without-code", words::WITHOUT_CODE, ai, act, cx)
    };
    let (same, other) = match (failed.with_code, ai.takes_code) {
        (true, _) => (with_code("new-code", words::NEW_CODE), Some(without())),
        (false, true) => {
            let other = with_code("with-code", words::WITH_CODE);
            (again(ai, cx), Some(other))
        }
        (false, false) => (again(ai, cx), None),
    };
    let line = stuck("not-connected", Icon::Alert, title)
        .raw_cause(common::DETAILS.say(cx), failed.details.clone())
        .action(same.primary())
        .in_line();
    let line = match other {
        Some(other) => line.action(other),
        None => line,
    };
    let may_be_off = failed.with_code && failed.why != Why::Other;
    div()
        .child(line)
        .children(may_be_off.then(|| codes_must_be_on([], cx)))
}

/// What a code needs, as they are off until somebody turns them on, and where that is.
fn codes_must_be_on(others: impl IntoIterator<Item = Button>, cx: &Cx) -> Div {
    let says = text(words::CODES_MUST_BE_ON.say(cx)).style(Type::of(14., 400, 20.));
    let setting = button("code-setting", words::OPEN_SETTING.say(cx))
        .link()
        .icon(Icon::External)
        .on_click(ask(Act::OpenCodeSetting, cx));
    div()
        .mt(px(12.))
        .child(says.wrap().color(cx.colors().fg_2))
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap_x(px(8.))
                .mt(px(2.))
                .ml(px(-6.))
                .child(setting)
                .children(others),
        )
}

/// Whether it still goes on, and hasn't come to nothing.
fn is_going_on(connecting: &crate::data::Connecting) -> bool {
    !matches!(
        connecting.step,
        Step::Refused | Step::Unkept | Step::Failed(_)
    )
}

/// The subscriptions somebody is signed in to on this computer, as long as nothing is connected.
fn found(known: &Known) -> Vec<&Ai> {
    if known.ais.iter().any(Ai::is_connected) {
        return Vec::new();
    }
    let ready = |ai: &&Ai| ai.kind == AiKind::Plan && ai.stands == Stands::Ready;
    known.ais.iter().filter(ready).collect()
}

/// What one that is connected is called. A server has no name of its own.
fn called(ai: &Ai, cx: &App) -> SharedString {
    match ai.kind {
        AiKind::Server => words::SERVER.say(cx),
        _ => ai.name.clone(),
    }
}

/// One that isn't connected and needs nothing but a press: to sign in, or to take what is on this computer.
fn offer(
    ai: &Ai,
    is_best: bool,
    tight: bool,
    within: Within,
    window: &Window,
    cx: &mut Cx,
) -> Line {
    let is_ready = ai.stands == Stands::Ready;
    let name = match ai.kind {
        AiKind::Plan => words::plan(&ai.name, cx),
        _ => ai.name.clone(),
    };
    let word = match (ai.kind, is_ready) {
        (AiKind::Plan, true) => words::use_found(&ai.name, cx),
        (AiKind::Plan, false) => words::sign_in(&ai.name, cx),
        _ => words::USE.say(cx),
    };
    let id = ai.id.clone();
    let act = match is_ready {
        true => Act::Translate(id.clone()),
        false => Act::Connect(id.clone()),
    };
    let does = button(format!("offer-{id}"), word)
        .in_row()
        // In a narrow window only the settings have smaller letters.
        .when(within != Within::Settings, |button| button.lettering(14.))
        .when(is_best, |button| button.primary())
        .on_click(cx.listener(move |ais, _, _, cx| ais.pick(&id, act.clone(), cx)));
    let row = Row {
        name,
        mark: is_best.then(|| praise(words::RECOMMENDED.say(cx), cx).into_any_element()),
        about: ai.model.clone(),
        does: does.into_any_element(),
        tight,
    };
    row.line(window, cx)
}

/// How far what is on a plate stays from its sides.
fn sides(window: &Window) -> f32 {
    if Room::of(window).is_compact() {
        14.
    } else {
        17.
    }
}

/// An AI in a list: what it is called and what of it is worth knowing, and at the right what can be done.
struct Row {
    name: SharedString,
    mark: Option<AnyElement>,
    about: Option<SharedString>,
    does: AnyElement,
    tight: bool,
}

impl Row {
    fn line(self, window: &Window, cx: &App) -> Line {
        let (least, ends) = match (is_short(window), self.tight) {
            (true, _) => (49., 7.),
            (false, true) => (54., 7.),
            (false, false) => (54., 9.),
        };
        let p = cx.colors();
        let row = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(16.))
            .min_h(px(least))
            .px(px(sides(window)))
            .py(px(ends))
            .child(
                div()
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
                            .child(text(self.name).style(Type::ROW).color(p.fg))
                            .children(self.mark),
                    )
                    .children(self.about.map(|about| {
                        text(about)
                            .style(Type::of(13., 430, 18.))
                            .wrap()
                            .color(p.fg_muted)
                    })),
            )
            .child(div().flex_none().child(self.does));
        Line {
            ground: None,
            inside: row.into_any_element(),
        }
    }
}

/// 「✓ 지금 쓰는 AI」, right behind the name it is said of.
fn standing(words: SharedString, mood: Mood, cx: &App) -> Div {
    let color = mood.color(cx.colors());
    let sign = if mood == Mood::Good {
        Icon::Check
    } else {
        Icon::Alert
    };
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(3.))
        .child(icon(sign, 16., color))
        .child(text(words).style(Type::of(13., 620, 18.)).color(color))
}

/// One line of a plate, and what it stands on if that isn't the plate itself.
struct Line {
    ground: Option<Hsla>,
    inside: AnyElement,
}

/// Lines on one plate, with a hairline between them.
fn plate_of(lines: Vec<Line>, cx: &App) -> Div {
    let p = cx.colors();
    let last = lines.len().saturating_sub(1);
    let lines = lines.into_iter().enumerate().map(|(ix, line)| {
        div()
            .when(ix > 0, |place| place.border_t_1().border_color(p.line))
            .when(ix == 0, |place| place.rounded_t(px(9.)))
            .when(ix == last, |place| place.rounded_b(px(9.)))
            .when_some(line.ground, |place, ground| place.bg(ground))
            .child(line.inside)
    });
    div()
        .flex()
        .flex_col()
        .rounded(px(10.))
        .bg(p.surface)
        .border_1()
        .border_color(p.line)
        .children(lines)
}

/// What the AIs below it have in common.
fn section(title: Word, says: Word, window: &Window, cx: &App) -> Line {
    let (above, below, note) = match is_short(window) {
        true => (7., 7., Type::of(13., 430, 18.)),
        false => (11., 9., Type::of(14., 430, 20.)),
    };
    let p = cx.colors();
    let inside = div()
        .flex()
        .flex_col()
        .gap(px(2.))
        .px(px(sides(window)))
        .pt(px(above))
        .pb(px(below))
        .child(text(title.say(cx)).style(Type::ROW).wrap().color(p.fg))
        .child(text(says.say(cx)).style(note).wrap().color(p.fg_2));
    Line {
        ground: Some(p.bg_deep),
        inside: inside.into_any_element(),
    }
}

/// Over a form: why what was given didn't connect it.
fn refusal(title: SharedString, why: Option<SharedString>, has_one: bool, cx: &App) -> Div {
    let p = cx.colors();
    let line = |words: SharedString| {
        let words = text(words).style(Type::of(14., 400, 20.)).wrap();
        div().mt(px(4.)).child(words.color(p.fg_2))
    };
    div()
        .mb(px(16.))
        .px(px(15.))
        .py(px(13.))
        .rounded(px(8.))
        .bg(p.warn_soft)
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(7.))
                .child(icon(Icon::Alert, 16., p.warn))
                .child(
                    div().flex_1().min_w_0().child(
                        text(title)
                            .style(Type::of(15., 610, 22.))
                            .wrap()
                            .color(p.fg),
                    ),
                ),
        )
        .child(line(why.unwrap_or_else(|| words::COPY_AGAIN.say(cx))))
        .when(has_one, |refusal| refusal.child(line(words::STAYS.say(cx))))
}
