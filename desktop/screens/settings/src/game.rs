//! 「게임」: how much memory games get, how their window opens, and folded away what only experts change.

use gpui::{
    AnyElement, App, AppContext as _, Entity, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, WeakEntity, Window, div, prelude::FluentBuilder, px,
};
use moru_frame::{
    AmongSettings, Memory, MemoryPanel, Place, Section, Shell, Tab, Wanted,
    parts::emblem,
    starting::{Starting, Ways},
};
use moru_ui::{
    Colors, Icon, Setting, Touch, Type, heading, icon, one_of, plate, pressable, select, setting,
    settings, text, unfolding,
};

use crate::{
    Cx, Settings,
    data::{Act, Computer, Game, Settings as Known},
    parts::{on_off, small},
    with, words,
};

const GB: u32 = 1024;

/// The window and what only experts change, for all packs.
pub(crate) fn starting(
    ways: Ways,
    shell: WeakEntity<Shell>,
    window: &mut Window,
    cx: &mut Cx,
) -> Entity<Starting> {
    let screen = cx.weak_entity();
    let keep = move |way, cx: &mut App| {
        let keep = |screen: &mut Settings, cx: &mut Cx| screen.act(Act::Start(way), cx);
        screen.update(cx, keep).ok();
    };
    cx.new(|cx| Starting::new(ways, shell, keep, window, cx))
}

impl Settings {
    /// Tells what can be set here how things are.
    pub(crate) fn tell_game(&mut self, window: &mut Window, cx: &mut Cx) {
        let known = self.known(cx);
        let ways = known.game.ways.clone();
        self.starting
            .update(cx, |starting, cx| starting.know(ways, window, cx));
        // Its panel is made once it is known what the computer has.
        let Some(known) = memory(&known.game) else {
            return;
        };
        if let Some(panel) = &self.memory {
            return panel.update(cx, |panel, cx| panel.know(known, cx));
        }
        let (screen, shell) = (cx.weak_entity(), self.shell.clone());
        let keep = move |wanted, _: &mut Window, cx: &mut App| {
            let memory = match wanted {
                Wanted::Gigabytes(gigabytes) => Some(gigabytes * GB),
                Wanted::ByMods | Wanted::Usual => None,
            };
            let keep = |screen: &mut Self, cx: &mut Cx| screen.act(Act::SetMemory(memory), cx);
            screen.update(cx, keep).ok();
        };
        self.memory = Some(cx.new(|cx| MemoryPanel::new(known, shell, keep, window, cx)));
    }

    pub(crate) fn game(
        &mut self,
        known: &Known,
        window: &mut Window,
        cx: &mut Cx,
    ) -> AmongSettings {
        let game = &known.game;
        let memory = match &self.memory {
            Some(panel) => panel.clone().into_any_element(),
            None => MemoryPanel::waiting(cx).into_any_element(),
        };
        let opens = self
            .starting
            .update(cx, |starting, cx| starting.window(window, cx));
        let closes = words::CLOSES.say(cx);
        let closes = setting(closes.clone())
            .what_for(words::CLOSES_FOR.say(cx))
            .control(on_off(
                "closes",
                closes,
                game.closes_moru,
                Act::CloseMoru(!game.closes_moru),
                cx,
            ));
        let mangchi = game.puts_mangchi.map(|unasked| mangchi(unasked, cx));
        let own = (!game.own.is_empty()).then(|| self.own(game, window, cx));
        let title = moru_frame::words::GAME.say(cx);
        let shows_all = known.shows_all || self.leads_there;
        self.part(title, words::FOR_ALL.say(cx))
            .child(memory)
            .child(settings(vec![opens]))
            .child(settings(vec![closes]))
            .children(mangchi.map(|row| settings(vec![row])))
            .child(self.for_experts(game, shows_all, window, cx))
            .children(own.into_iter().flatten())
    }

    /// The packs that don't go by all this, under a name of their own.
    fn own(&self, game: &Game, window: &mut Window, cx: &mut Cx) -> [AnyElement; 2] {
        let last = game.own.len() - 1;
        let packs: Vec<_> = game
            .own
            .iter()
            .enumerate()
            .map(|(ix, pack)| {
                let id = SharedString::from(format!("own-{}", pack.id));
                let touch = Touch::on(id.clone(), window, cx);
                let place = Place::Pack(pack.id.clone(), Tab::Settings);
                let open = cx.listener(move |screen: &mut Settings, _, window, cx| {
                    screen.go(place.clone(), window, cx)
                });
                let p = cx.colors();
                pressable(id, pack.name.clone(), &touch, cx)
                    .on_click(open)
                    .relative()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .min_h(px(46.))
                    .px(px(16.))
                    .py(px(7.))
                    .bg(touch.shade(p.surface, p.surface_2))
                    .when(ix > 0, |row| row.border_t_1().border_color(p.line))
                    .when(ix == 0, |row| row.rounded_t(px(9.)))
                    .when(ix == last, |row| row.rounded_b(px(9.)))
                    .child(emblem(&pack.name, pack.icon.as_ref(), 28., cx))
                    .child(
                        div().flex_1().min_w_0().child(
                            text(pack.name.clone())
                                .style(Type::of(15., 560, 22.))
                                .ellipsis(),
                        ),
                    )
                    .child(
                        div().max_w(px(260.)).child(
                            text(words::own(pack, cx))
                                .style(Type::of(14., 400, 20.))
                                .tabular()
                                .ellipsis()
                                .color(p.fg_muted),
                        ),
                    )
                    .child(icon(Icon::ChevronRight, 16., p.fg_muted))
                    .children(touch.ring_inside(9., cx))
                    .into_any_element()
            })
            .collect();
        let name = words::OWN.say(cx);
        [
            heading(name, Some(packs.len()), cx).into_any_element(),
            plate(cx).children(packs).into_any_element(),
        ]
    }

    /// Folded, as most people never need it.
    fn for_experts(
        &mut self,
        game: &Game,
        is_open: bool,
        window: &mut Window,
        cx: &mut Cx,
    ) -> impl IntoElement + use<> {
        let all = match is_open {
            true => {
                let pick = cx.listener(|screen: &mut Settings, _, window, cx| {
                    screen.go(Place::Settings(Section::Java), window, cx)
                });
                let java = setting(words::JAVA.say(cx))
                    .what_for(words::JAVA_FOR.say(cx))
                    .control(
                        small("pick-java", words::PICK_JAVA.say(cx))
                            .icon(Icon::Coffee)
                            .on_click(pick),
                    );
                let more = self
                    .starting
                    .update(cx, |starting, cx| starting.for_experts(window, cx));
                let first = [least(game, cx), java];
                first.into_iter().chain(more).collect()
            }
            false => Vec::new(),
        };
        let turn = cx.listener(move |screen, _, _, cx| {
            screen.leads_there = false;
            screen.act(Act::ShowAll(!is_open), cx);
        });
        let (title, is) = (words::FOR_EXPERTS.say(cx), words::FOR_EXPERTS_IS.say(cx));
        unfolding("for-experts", title, is, is_open)
            .settings(all)
            .on_click(turn)
    }
}

/// Whether somebody is asked about moru's own mod before a pack starts for the first time.
fn mangchi(unasked: bool, cx: &Cx) -> Setting {
    let choices = [(false, words::ASKS), (true, words::PUTS)];
    let choices = choices.map(|(unasked, word)| (unasked, word.say(cx)));
    setting(words::MANGCHI.say(cx)).control(one_of(
        "mangchi",
        choices.into(),
        unasked,
        with(Act::PutMangchi, cx),
        cx,
    ))
}

/// What the panel has to know. None until it is known what the computer has.
fn memory(game: &Game) -> Option<Memory> {
    let Computer { memory, spare } = game.computer?;
    let gigabytes = |mb: u32| (mb + GB / 2) / GB;
    Some(Memory {
        set: game.memory.map(gigabytes),
        needs: game
            .automatic
            .map(|(least, most)| (gigabytes(least), gigabytes(most))),
        enough: gigabytes(spare),
        whole: gigabytes(memory).max(2),
        pack: None,
    })
}

/// What Java takes right away.
fn least(game: &Game, cx: &Cx) -> Setting {
    let sizes = [2, 4, 6, 8].map(|gigabytes| gigabytes * GB);
    let mut choices = vec![words::AUTOMATIC.say(cx)];
    choices.extend(sizes.map(|mb| SharedString::from(words::gigabytes(mb))));
    let chosen = match game.least_memory {
        None => Some(0),
        Some(least) => sizes.iter().position(|mb| *mb == least).map(|at| at + 1),
    };
    let set = with(
        move |at: usize| Act::SetLeastMemory(at.checked_sub(1).map(|at| sizes[at])),
        cx,
    );
    setting(words::LEAST.say(cx))
        .what_for(words::LEAST_FOR.say(cx))
        .control(select("least", words::LEAST.say(cx), choices, chosen).on_choose(set))
}
