//! 「가져오기」: packs of other launchers, and archives.

pub mod data;
mod list;
#[cfg(any(test, feature = "sample"))]
pub mod sample;
#[cfg(feature = "shots")]
pub mod shots;
mod words;

use std::{collections::HashMap, path::PathBuf};

use gpui::{
    Context, Entity, ExternalPaths, InteractiveElement, IntoElement, ParentElement, Render,
    ScrollHandle, SharedString, Styled, Subscription, WeakEntity, Window, div,
    prelude::FluentBuilder, px,
};
use moru_frame::{Desk, Pick, Place, Shell, Word, handed, news::heading, say, words as common};
use moru_ui::{
    Button, Colors, Icon, Room, Type, button, fact, facts, form, outcome, page, page_button,
    page_main, stuck, text, waits, way, ways,
};

use crate::data::{Act, Found, Pack, Refusal, Source, Way};

/// What is dragged over the page lights up the place it goes to.
const GROUP: &str = "import";

pub struct Import {
    desk: Entity<Desk<dyn Source>>,
    shell: WeakEntity<Shell>,
    scroll: ScrollHandle,
    way: Way,
    /// Packs that were chosen here or left out, by their ids.
    turned: HashMap<SharedString, bool>,
    /// Counts up whenever a line of the list may stand for something else.
    revision: u64,
    _watch: [Subscription; 2],
}

type Cx<'a> = Context<'a, Import>;

impl Import {
    pub fn new(desk: Entity<Desk<dyn Source>>, shell: WeakEntity<Shell>, cx: &mut Cx) -> Self {
        let watch = [
            cx.observe(&desk, |screen, _, cx| {
                screen.revision += 1;
                cx.notify();
            }),
            say(&desk, &shell, cx),
        ];
        let begin = Act::Begin(handed(cx));
        desk.update(cx, |desk, cx| desk.act(cx, |source| source.act(begin)));
        Self {
            desk,
            shell,
            scroll: ScrollHandle::new(),
            way: Way::default(),
            turned: HashMap::new(),
            revision: 0,
            _watch: watch,
        }
    }

    fn act(&mut self, act: Act, cx: &mut Cx) {
        self.desk
            .update(cx, |desk, cx| desk.act(cx, |source| source.act(act)));
    }

    fn pick(&mut self, pick: Pick, cx: &mut Cx) {
        let shell = self.shell.clone();
        pick.all_then(&shell, cx, |screen: &mut Self, paths, cx| {
            screen.look(paths, cx)
        });
    }

    fn look(&mut self, paths: Vec<PathBuf>, cx: &mut Cx) {
        self.act(Act::Look(paths), cx);
    }

    fn is_chosen(&self, pack: &Pack) -> bool {
        self.turned.get(&pack.id).copied().unwrap_or(pack.is_given)
    }

    pub fn choose(&mut self, pack: SharedString, on: bool, cx: &mut Cx) {
        self.turned.insert(pack, on);
        cx.notify();
    }

    pub fn choose_way(&mut self, way: Way, cx: &mut Cx) {
        self.way = way;
        cx.notify();
    }

    fn chosen<'a>(&'a self, found: &'a Found) -> impl Iterator<Item = &'a Pack> {
        let packs = found.shelves.iter().flat_map(|shelf| &shelf.packs);
        packs.filter(|pack| self.is_chosen(pack))
    }

    /// How the chosen ones come in: an archive can't be used where it is.
    fn way(&self, found: &Found) -> Way {
        let mut chosen = self.chosen(found).peekable();
        match chosen.peek().is_some() && chosen.all(|pack| pack.is_archive) {
            true => Way::Copy,
            false => self.way,
        }
    }

    fn import(&mut self, window: &mut Window, cx: &mut Cx) {
        let found = self.desk.read(cx).found();
        let packs = self.chosen(&found).map(|pack| pack.id.clone()).collect();
        let way = self.way;
        self.act(Act::Import { packs, way }, cx);
        // Copying goes on wherever somebody is.
        let leave = |shell: &mut Shell, cx: &mut Context<Shell>| {
            shell.go_on(Place::Home, window, cx);
        };
        self.shell.update(cx, leave).ok();
    }
}

impl Render for Import {
    fn render(&mut self, window: &mut Window, cx: &mut Cx) -> impl IntoElement {
        let found = self.desk.read(cx).found();
        let back = cx.listener(|screen, _, window, cx| {
            screen
                .shell
                .update(cx, |shell, cx| shell.back(window, cx))
                .ok();
        });
        let give = cx.listener(|screen, files: &ExternalPaths, _, cx| {
            screen.look(files.paths().to_vec(), cx)
        });
        let has_some = !found.shelves.is_empty();
        div().group(GROUP).size_full().on_drop(give).child(
            page("import", &self.scroll)
                .child(heading(words::TITLE.say(cx), back, cx))
                .child(
                    form(self.outcome(&found, window, cx))
                        .child(self.drop(&found, window, cx))
                        .children(self.refused(&found, cx))
                        .child(self.ways(&found, cx))
                        .children(has_some.then(|| self.list(&found, cx))),
                ),
        )
    }
}

impl Import {
    /// Where things are dropped, or picked by those who don't drag.
    fn drop(&self, found: &Found, window: &Window, cx: &mut Cx) -> impl IntoElement + use<> {
        let is_compact = Room::of(window).is_compact();
        let pick = |button: Button, what: Pick, cx: &mut Cx| {
            let pick = cx.listener(move |screen, _, _, cx| screen.pick(what, cx));
            page_button(button, window).on_click(pick)
        };
        let folder = button("pick-folder", words::PICK_FOLDER.say(cx)).icon(Icon::Folder);
        let files = button("pick-files", words::PICK_FILES.say(cx)).icon(Icon::Upload);
        let picks = [pick(folder, Pick::Folder, cx), pick(files, Pick::File, cx)];
        let p = cx.colors();
        div()
            // A little nearer to what is under it than the rest.
            .mt(px(12.))
            .mb(px(-2.))
            .group_drag_over::<ExternalPaths>(GROUP, |area| {
                area.bg(p.sage_soft).border_color(p.sage)
            })
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(px(if is_compact { 8. } else { 16. }))
            .p(px(14.))
            .rounded(px(8.))
            .border_1()
            .border_dashed()
            .border_color(p.line_strong)
            .child(
                text(words::DROP.say(cx))
                    .style(Type::of(14., 400, 22.))
                    .color(p.fg_2),
            )
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(8.))
                    .when(found.is_looking, |end| end.child(waits("looking")))
                    .children(picks),
            )
    }

    fn refused(&self, found: &Found, cx: &mut Cx) -> Option<impl IntoElement + use<>> {
        let (why, details) = found.refused.clone()?;
        let other = |word: Word, pick: Pick| {
            button("pick-other", word.say(cx))
                .on_click(cx.listener(move |screen, _, _, cx| screen.pick(pick, cx)))
        };
        let does = match &why {
            // Its folder is what it can be brought in from.
            Refusal::CurseForgeArchive => other(words::PICK_FOLDER, Pick::Folder),
            Refusal::NoAnswer(why, file) if why.may_answer() => {
                let file = file.clone();
                button("again", common::RETRY.say(cx))
                    .icon(Icon::Refresh)
                    .on_click(cx.listener(move |screen, _, _, cx| {
                        screen.look(vec![file.clone()], cx);
                    }))
            }
            Refusal::NotAPack | Refusal::Broken | Refusal::NoAnswer(..) => {
                other(words::PICK_FILES, Pick::File)
            }
        };
        let refused = stuck("refused", Icon::Alert, words::refusal(&why, cx))
            .in_line()
            .action(does)
            .raw_cause(common::DETAILS.say(cx), details);
        Some(refused)
    }

    fn ways(&self, found: &Found, cx: &mut Cx) -> impl IntoElement + use<> {
        let is = self.way(found);
        let both = [("in-place", Way::InPlace), ("copy", Way::Copy)].map(|(id, one)| {
            way(id, words::way(one).say(cx), is == one)
                .note(words::about_way(one).say(cx))
                .on_click(cx.listener(move |screen, _, _, cx| screen.choose_way(one, cx)))
        });
        ways(both.into(), false)
    }

    fn outcome(&self, found: &Found, window: &Window, cx: &mut Cx) -> impl IntoElement + use<> {
        let count = self.chosen(found).count();
        let way = self.way(found);
        let import = button("import", words::import(count, cx)).primary();
        let import = page_main(import, window)
            .disabled(count == 0)
            .on_click(cx.listener(|screen, _, window, cx| screen.import(window, cx)));
        outcome(words::OUTCOME.say(cx))
            .child(facts(vec![
                fact(words::CHOSEN.say(cx), count.to_string()),
                fact(words::WAY.say(cx), words::way(way).say(cx)),
            ]))
            .child(
                div().my(px(12.)).child(
                    text(words::about_way(way).say(cx))
                        .style(Type::of(15., 400, 22.))
                        .wrap()
                        .color(cx.colors().fg_2),
                ),
            )
            .child(import)
    }
}
