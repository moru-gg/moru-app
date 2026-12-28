//! 「만들기」: a new pack.

pub mod data;
#[cfg(any(test, feature = "sample"))]
pub mod sample;
#[cfg(feature = "shots")]
pub mod shots;
mod words;

use std::sync::Arc;

use gpui::{
    AppContext as _, Context, Entity, Focusable as _, InteractiveElement, IntoElement,
    ParentElement, Render, ScrollHandle, SharedString, StatefulInteractiveElement, Styled,
    Subscription, WeakEntity, Window, div, px,
};
use moru_frame::{Desk, Place, Shell, say, words as common};
use moru_ui::{
    Colors, Field, FieldEvent, Icon, Type, button, question, select, single, stuck, text,
};

use crate::data::{Act, Kind, Loader, Plan, Source, Work};

const WIDTH: f32 = 620.;
/// To choose from before anybody knows what there is.
const LOADERS: [Kind; 3] = [Kind::Fabric, Kind::Forge, Kind::NeoForge];

pub struct Create {
    desk: Entity<Desk<dyn Source>>,
    shell: WeakEntity<Shell>,
    scroll: ScrollHandle,
    name: Entity<Field>,
    /// None as long as nobody has chosen one: then it is the first.
    minecraft: Option<SharedString>,
    /// None for a pack without mods.
    loader: Option<Kind>,
    /// What was made here the last time is known until something else is.
    before: Option<SharedString>,
    makes: Option<SharedString>,
    _watch: [Subscription; 3],
}

type Cx<'a> = Context<'a, Create>;

impl Create {
    pub fn new(
        desk: Entity<Desk<dyn Source>>,
        shell: WeakEntity<Shell>,
        window: &mut Window,
        cx: &mut Cx,
    ) -> Self {
        let name = cx.new(|cx| Field::new("name", "", window, cx).large());
        let focus = name.focus_handle(cx);
        window.defer(cx, move |window, cx| window.focus(&focus, cx));
        let watch = [
            cx.observe_in(&desk, window, |screen, _, window, cx| {
                screen.follow(window, cx)
            }),
            say(&desk, &shell, cx),
            cx.subscribe(&name, |screen, _, event, cx| match event {
                FieldEvent::Changed => cx.notify(),
                FieldEvent::Submitted => screen.make(cx),
            }),
        ];
        Self {
            desk,
            shell,
            scroll: ScrollHandle::new(),
            name,
            minecraft: None,
            loader: Some(Kind::Fabric),
            before: None,
            makes: None,
            _watch: watch,
        }
    }

    fn act(&mut self, act: Act, cx: &mut Cx) {
        self.desk
            .update(cx, |desk, cx| desk.act(cx, |source| source.act(act)));
    }

    /// Back to the packs as soon as the new one is among them.
    fn follow(&mut self, window: &mut Window, cx: &mut Cx) {
        cx.notify();
        let choices = self.desk.read(cx).choices();
        let Work::Made(id) = &choices.work else {
            return;
        };
        if self.before.as_ref() == Some(id) {
            return;
        }
        if let Some(name) = self.makes.take() {
            self.shell
                .update(cx, |shell, cx| {
                    shell.back_to(Place::Home, window, cx);
                    shell.say(words::made(&name, cx), cx);
                })
                .ok();
        }
    }

    fn minecraft(&self, versions: &[SharedString]) -> Option<SharedString> {
        self.minecraft.clone().or_else(|| versions.first().cloned())
    }

    /// The chosen loader, or the first one there is where that doesn't exist.
    fn fitting<'l>(&self, loaders: &'l [Loader]) -> Option<&'l Loader> {
        let chosen = self.loader?;
        let mut all = loaders.iter();
        all.find(|loader| loader.kind == chosen).or(loaders.first())
    }

    /// The pack as it is set, once everything it needs is known.
    fn plan(&self, cx: &gpui::App) -> Option<Plan> {
        let desk = self.desk.read(cx);
        let choices = desk.choices();
        let name = self.name.read(cx).words().trim();
        let minecraft = self.minecraft(&choices.minecraft)?;
        if name.is_empty() || choices.work == Work::Making {
            return None;
        }
        let loader = match self.loader {
            None => None,
            Some(_) => self.fitting(&desk.loaders(&minecraft)?).cloned(),
        };
        Some(Plan {
            name: name.to_owned().into(),
            minecraft,
            loader,
        })
    }

    fn make(&mut self, cx: &mut Cx) {
        let Some(plan) = self.plan(cx) else {
            return;
        };
        self.before = match &self.desk.read(cx).choices().work {
            Work::Made(id) => Some(id.clone()),
            _ => None,
        };
        self.makes = Some(plan.name.clone());
        self.act(Act::Make(plan), cx);
    }

    pub fn choose_loader(&mut self, loader: Option<Kind>, cx: &mut Cx) {
        self.loader = loader;
        cx.notify();
    }

    fn versions(&self, versions: &[SharedString], cx: &mut Cx) -> impl IntoElement + use<> {
        let chosen = self.minecraft(versions);
        let at = versions
            .iter()
            .position(|version| Some(version) == chosen.as_ref());
        let all = versions.to_vec();
        let options = all.clone();
        select("minecraft", words::VERSION.say(cx), options, at)
            .width(WIDTH)
            .large()
            .on_choose(cx.processor(move |screen, ix: usize, _, cx| {
                screen.minecraft = Some(all[ix].clone());
                cx.notify();
            }))
    }

    fn loaders(&self, there: Option<Arc<[Loader]>>, cx: &mut Cx) -> impl IntoElement + use<> {
        let fitting = there.as_ref().map(|loaders| self.fitting(loaders));
        let chosen = match fitting {
            Some(loader) => loader.map(|loader| loader.kind),
            None => self.loader,
        };
        let mut all: Vec<_> = match &there {
            Some(loaders) => loaders.iter().map(|loader| Some(loader.kind)).collect(),
            None => LOADERS.map(Some).into(),
        };
        all.push(None);
        let at = all.iter().position(|kind| *kind == chosen);
        let name = |kind: &Option<Kind>| match kind {
            Some(kind) => kind.name().into(),
            None => words::NO_MODS.say(cx),
        };
        let options = all.iter().map(name).collect();
        select("loader", words::LOADER.say(cx), options, at)
            .width(WIDTH)
            .large()
            .on_choose(
                cx.processor(move |screen, ix: usize, _, cx| screen.choose_loader(all[ix], cx)),
            )
    }
}

impl Render for Create {
    fn render(&mut self, window: &mut Window, cx: &mut Cx) -> impl IntoElement {
        let desk = self.desk.read(cx);
        let choices = desk.choices();
        let there = self
            .minecraft(&choices.minecraft)
            .and_then(|minecraft| desk.loaders(&minecraft));
        let back = button("back", common::BACK.say(cx))
            .ghost()
            .icon(Icon::ArrowLeft)
            .on_click(cx.listener(|screen, _, window, cx| {
                screen
                    .shell
                    .update(cx, |shell, cx| shell.back(window, cx))
                    .ok();
            }));
        let failed = match &choices.work {
            Work::Failed { why, details } => Some(
                stuck("failed", Icon::Alert, words::trouble(*why).say(cx))
                    .raw_cause(common::DETAILS.say(cx), details.clone())
                    .action(
                        button("retry", common::RETRY.say(cx))
                            .in_row()
                            .icon(Icon::Refresh)
                            .on_click(cx.listener(|screen, _, _, cx| screen.act(Act::Retry, cx))),
                    )
                    .in_line(),
            ),
            _ => None,
        };
        let is_making = choices.work == Work::Making;
        let p = cx.colors();
        let label = |words: SharedString| text(words).style(Type::of(15., 400, 22.)).color(p.fg);
        let field = self.name.focus_handle(cx);
        // A press on what a field is called goes to the field.
        let name = div()
            .id("name-label")
            .on_click(move |_, window, cx| window.focus(&field, cx))
            .child(label(words::NAME.say(cx)));
        let (version, loader) = (label(words::VERSION.say(cx)), label(words::LOADER.say(cx)));
        let part = || div().flex().flex_col().gap(px(8.)).mt(px(22.));
        let make = button("make", words::CREATE.say(cx))
            .primary()
            .tall(48.)
            .wide()
            .icon(Icon::Plus)
            .busy(is_making)
            .disabled(self.plan(cx).is_none())
            .on_click(cx.listener(|screen, _, _, cx| screen.make(cx)));
        single("create", &self.scroll)
            .child(div().flex().ml(px(-12.)).mb(px(14.)).child(back))
            .child(question(words::TITLE.say(cx), window))
            .children(failed.map(|failed| div().mt(px(18.)).child(failed)))
            .child(part().child(name).child(self.name.clone()))
            .child(
                part()
                    .child(version)
                    .child(self.versions(&choices.minecraft, cx)),
            )
            .child(part().child(loader).child(self.loaders(there, cx)))
            .child(div().mt(px(24.)).child(make))
    }
}
