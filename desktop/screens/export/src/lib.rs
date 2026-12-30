//! 「내보내기」: a pack as a file for others.

pub mod data;
#[cfg(any(test, feature = "sample"))]
pub mod sample;
#[cfg(feature = "shots")]
pub mod shots;
mod words;

use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::Arc,
};

use gpui::{
    AnyElement, App, Context, Entity, IntoElement, ParentElement, Render, ScrollHandle,
    SharedString, Styled, Subscription, WeakEntity, Window, div, prelude::FluentBuilder, px,
};
use moru_frame::{Desk, Shell, news::heading, save_as, say, words as common};
use moru_ui::{
    Colors, Icon, Tick, Type, box_title, boxed, button, fact, facts, form, outcome, page,
    page_main, rows, stuck, text, tick, waits, way, ways,
};

use crate::data::{Act, Folder, Format, Loose, Pack, Source, Work};

/// The worlds of a pack, by the name of their folder.
const WORLDS: &str = "saves";

pub struct Export {
    desk: Entity<Desk<dyn Source>>,
    shell: WeakEntity<Shell>,
    id: SharedString,
    scroll: ScrollHandle,
    format: Format,
    /// Whether the translation goes with it.
    translated: bool,
    /// Folders that were turned on or off here, by their ids.
    turned: HashMap<SharedString, bool>,
    /// Files without a known address that go with it all the same.
    loose: HashSet<SharedString>,
    /// Counts up when the files may be others.
    revision: u64,
    _watch: [Subscription; 2],
}

type Cx<'a> = Context<'a, Export>;

impl Export {
    pub fn new(
        desk: Entity<Desk<dyn Source>>,
        shell: WeakEntity<Shell>,
        id: SharedString,
        cx: &mut Cx,
    ) -> Self {
        let watch = [
            cx.observe(&desk, |screen, _, cx| {
                screen.revision += 1;
                cx.notify();
            }),
            say(&desk, &shell, cx),
        ];
        let look = Act::Look(id.clone());
        desk.update(cx, |desk, cx| desk.act(cx, |source| source.act(look)));
        Self {
            desk,
            shell,
            id,
            scroll: ScrollHandle::new(),
            format: Format::default(),
            translated: true,
            turned: HashMap::new(),
            loose: HashSet::new(),
            revision: 0,
            _watch: watch,
        }
    }

    fn pack(&self, cx: &App) -> Arc<Pack> {
        self.desk.read(cx).pack(&self.id)
    }

    fn act(&mut self, act: Act, cx: &mut Cx) {
        self.desk
            .update(cx, |desk, cx| desk.act(cx, |source| source.act(act)));
    }

    pub fn choose_format(&mut self, format: Format, cx: &mut Cx) {
        self.format = format;
        cx.notify();
    }

    pub fn take_translation(&mut self, translated: bool, cx: &mut Cx) {
        self.translated = translated;
        cx.notify();
    }

    pub fn turn_folder(&mut self, id: SharedString, on: bool, cx: &mut Cx) {
        self.turned.insert(id, on);
        cx.notify();
    }

    pub fn turn_loose(&mut self, path: SharedString, cx: &mut Cx) {
        if !self.loose.remove(&path) {
            self.loose.insert(path);
        }
        cx.notify();
    }

    fn goes_along(&self, folder: &Folder) -> bool {
        let turned = self.turned.get(&folder.id).copied();
        turned.unwrap_or(folder.proposed)
    }

    fn folders<'a>(&'a self, pack: &'a Pack) -> impl Iterator<Item = &'a Folder> {
        let folders = pack.folders.iter();
        folders.filter(|folder| self.goes_along(folder))
    }

    fn translation<'a>(&self, pack: &'a Pack) -> Option<&'a SharedString> {
        pack.translation.as_ref().filter(|_| self.translated)
    }

    /// Asks where to, and writes it there.
    fn export(&mut self, cx: &mut Cx) {
        let pack = self.pack(cx);
        let name = file_name(&pack, self.format, self.translation(&pack));
        let folder = self.desk.read(cx).folder();
        let shell = self.shell.clone();
        save_as(&folder, &name, &shell, cx, |screen, to, cx| {
            screen.export_to(to, cx)
        });
    }

    fn export_to(&mut self, to: PathBuf, cx: &mut Cx) {
        let pack = self.pack(cx);
        let folders = self.folders(&pack).map(|folder| folder.id.clone());
        // Of those that are still in it.
        let loose = pack.loose.iter().flatten().map(|loose| &loose.path);
        let loose = loose.filter(|path| self.loose.contains(*path));
        let act = Act::Export {
            pack: pack.id.clone(),
            format: self.format,
            translation: self.translation(&pack).is_some(),
            folders: folders.collect(),
            loose: loose.cloned().collect(),
            to,
        };
        self.act(act, cx);
    }
}

/// 「Craft-to-Exile-2-2.1.4-ko_kr.mrpack」: only of characters that every system has in names, and that survive being sent.
fn file_name(pack: &Pack, format: Format, language: Option<&SharedString>) -> String {
    let words = |words: &str| {
        words
            .split(|letter: char| !(letter.is_alphanumeric() || matches!(letter, '.' | '_')))
            .filter(|word| !word.is_empty())
            .collect::<Vec<_>>()
            .join("-")
    };
    let mut name = words(&pack.name);
    for part in [Some(&pack.version), language].into_iter().flatten() {
        let part = words(part);
        if !part.is_empty() {
            name = format!("{name}-{part}");
        }
    }
    format!("{name}.{}", words::ending(format))
}

impl Render for Export {
    fn render(&mut self, window: &mut Window, cx: &mut Cx) -> impl IntoElement {
        let pack = self.pack(cx);
        let back = cx.listener(|screen, _, window, cx| {
            screen
                .shell
                .update(cx, |shell, cx| shell.back(window, cx))
                .ok();
        });
        let name = text(pack.name.clone())
            .style(Type::of(15., 400, 22.))
            .ellipsis();
        page("export", &self.scroll)
            .child(heading(words::TITLE.say(cx), back, cx).child(div().min_w_0().child(name)))
            .child(
                form(self.outcome(&pack, window, cx))
                    .children(self.trouble(&pack, cx))
                    .child(self.formats(cx))
                    .child(self.contents(&pack, cx))
                    .children(self.files(&pack, cx)),
            )
    }
}

impl Export {
    fn trouble(&self, pack: &Pack, cx: &mut Cx) -> Option<impl IntoElement + use<>> {
        let Work::Failed { why, details } = &pack.work else {
            return None;
        };
        let other = button("other-place", words::OTHER_PLACE.say(cx))
            .on_click(cx.listener(|screen, _, _, cx| screen.export(cx)));
        let trouble = stuck("trouble", Icon::Alert, words::trouble(*why).say(cx))
            .in_line()
            .action(other)
            .raw_cause(common::DETAILS.say(cx), details.clone());
        Some(trouble)
    }

    fn formats(&self, cx: &mut Cx) -> impl IntoElement + use<> {
        let both = [("modrinth", Format::Modrinth), ("prism", Format::Prism)].map(|(id, one)| {
            way(id, words::format(one), self.format == one)
                .note(words::about_format(one).say(cx))
                .on_click(cx.listener(move |screen, _, _, cx| screen.choose_format(one, cx)))
        });
        ways(both.into(), false)
    }

    fn contents(&self, pack: &Pack, cx: &mut Cx) -> impl IntoElement + use<> {
        let on = self.translated;
        let translation = pack.translation.is_some().then(|| {
            tick("translation", words::WITH_TRANSLATION.say(cx), on)
                .line(4.)
                .on_click(cx.listener(move |screen, _, _, cx| screen.take_translation(!on, cx)))
        });
        let has_worlds = self.folders(pack).any(|folder| folder.id == WORLDS);
        let folders = pack.folders.iter().map(|folder| {
            let (id, on) = (folder.id.clone(), self.goes_along(folder));
            tick(id.clone(), words::folder(&id, cx), on).on_click(
                cx.listener(move |screen, _, _, cx| screen.turn_folder(id.clone(), !on, cx)),
            )
        });
        let folders: Vec<_> = folders.collect();
        let is_first = translation.is_none();
        boxed()
            .children(translation)
            .child(
                div()
                    .when(!is_first, |title| title.mt(px(18.)))
                    .child(box_title(words::FOLDERS.say(cx))),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(6.))
                    .my(px(12.))
                    .children(folders),
            )
            .when(has_worlds, |contents| {
                contents.child(
                    div().mb(px(15.)).child(
                        text(words::HAS_WORLDS.say(cx))
                            .style(Type::of(15., 400, 22.))
                            .wrap()
                            .color(cx.colors().warn),
                    ),
                )
            })
    }

    /// Those nobody can download again: they are only taken along on purpose.
    fn files(&self, pack: &Arc<Pack>, cx: &mut Cx) -> Option<AnyElement> {
        let p = cx.colors();
        let small = |words: SharedString| {
            let words = text(words).style(Type::of(13., 500, 18.));
            words.color(p.fg_muted)
        };
        let title = words::LOOSE.say(cx);
        let Some(loose) = &pack.loose else {
            let looks = boxed().title(title).child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .mt(px(8.))
                    .child(small(words::LOOKING.say(cx)))
                    .child(waits("looking")),
            );
            return Some(looks.into_any_element());
        };
        if loose.is_empty() {
            return None;
        }
        let (view, pack, count) = (cx.entity(), pack.clone(), loose.len());
        let list = rows(
            "files",
            count,
            self.revision,
            |_| px(Tick::LINE),
            move |ix, _, cx| {
                let loose = &pack.loose.as_ref().expect("the list is of these")[ix];
                file(&view, loose, cx)
            },
        );
        let files = boxed()
            .title(title)
            .beside(small(words::ONLY_OWN.say(cx)))
            .child(list);
        Some(files.into_any_element())
    }

    fn outcome(&self, pack: &Pack, window: &Window, cx: &mut Cx) -> impl IntoElement + use<> {
        let translation = self.translation(pack);
        let does = match translation {
            Some(_) => words::ON,
            None => words::OFF,
        };
        let export = button("export", words::EXPORT.say(cx)).icon(Icon::Upload);
        let export = page_main(export.primary(), window);
        let export = match pack.work {
            Work::Exporting { percent } => {
                let id = pack.id.clone();
                let stop = button("stop", common::CANCEL.say(cx)).link().on_click(
                    cx.listener(move |screen, _, _, cx| screen.act(Act::Cancel(id.clone()), cx)),
                );
                let busy = button("export", words::exporting(percent, cx)).tabular();
                let busy = page_main(busy.busy(true), window).disabled(true);
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(6.))
                    .child(div().w_full().child(busy))
                    .child(stop)
                    .into_any_element()
            }
            Work::None | Work::Failed { .. } => export
                .disabled(pack.loose.is_none())
                .on_click(cx.listener(|screen, _, _, cx| screen.export(cx)))
                .into_any_element(),
        };
        let name = file_name(pack, self.format, translation);
        let count = self.folders(pack).count();
        outcome(words::OUTCOME.say(cx))
            .child(
                // A long one goes on in a second line, and not in the middle of a word.
                div().flex().flex_wrap().mt(px(12.)).mb(px(15.)).children(
                    name.split_inclusive('-').map(|part| {
                        let part = text(part.to_owned()).style(Type::of(15., 400, 22.));
                        let part = part.mono().wrap().color(cx.colors().fg_2);
                        div().max_w_full().child(part)
                    }),
                ),
            )
            .child(facts(vec![
                fact(words::WITH_TRANSLATION.say(cx), does.say(cx)),
                fact(words::FOLDERS.say(cx), count.to_string()),
            ]))
            .child(export)
    }
}

fn file(view: &Entity<Export>, loose: &Loose, cx: &mut App) -> AnyElement {
    let on = view.read(cx).loose.contains(&loose.path);
    let (view, path) = (view.clone(), loose.path.clone());
    tick(loose.path.clone(), loose.path.clone(), on)
        .line(4.)
        .note(words::size(loose.kilobytes, cx))
        .on_click(move |_, _, cx| {
            view.update(cx, |screen, cx| screen.turn_loose(path.clone(), cx));
        })
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sample::{CRAFT, Sample};

    #[test]
    fn a_file_is_named_after_the_pack() {
        let craft = Sample::default().pack(CRAFT);
        let language = craft.translation.as_ref();
        let named = |name: &'static str, version: &'static str, format, language| {
            let pack = Pack {
                name: name.into(),
                version: version.into(),
                ..Pack::default()
            };
            file_name(&pack, format, language)
        };
        assert_eq!(
            file_name(&craft, Format::Modrinth, language),
            "Craft-to-Exile-2-2.1.4-ko_kr.mrpack"
        );
        assert_eq!(
            named(
                "Prominence™ II: Hasturian Era",
                "4.3.0",
                Format::Prism,
                None
            ),
            "Prominence-II-Hasturian-Era-4.3.0.zip"
        );
        // One of one's own has no version, and may have a name in any language.
        assert_eq!(
            named("우리 반 1.21.1 / 야생?", "", Format::Prism, language),
            "우리-반-1.21.1-야생-ko_kr.zip"
        );
    }
}
