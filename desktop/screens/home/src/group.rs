//! Which of the packs are shown: all, those of a group the person made, those of one launcher, or those that need somebody.

use gpui::{
    AnyElement, App, Context, IntoElement, ParentElement, SharedString, Styled, Window, div, px,
};
use moru_frame::Going;
use moru_ui::{Colors, Icon, Item, Type, icon, text};

use crate::{
    Home,
    data::{Library, Pack, State},
    grid::Fit,
    menu::{Of, Tool},
    tools::opener,
    words,
};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Group {
    #[default]
    All,
    Named(SharedString),
    /// Something has to be done about them.
    Trouble,
    /// In no other launcher.
    Ours,
    Launcher(SharedString),
}

impl Group {
    pub fn has(&self, pack: &Pack) -> bool {
        match self {
            Self::All => true,
            Self::Named(name) => pack.group.as_ref() == Some(name),
            Self::Trouble => {
                let translating = pack.translating.as_ref();
                pack.state == State::Trouble
                    || translating.is_some_and(|of| matches!(of.now, Going::Needs(_)))
            }
            Self::Ours => pack.theirs.is_none(),
            Self::Launcher(name) => {
                let theirs = pack.theirs.as_ref();
                theirs.is_some_and(|theirs| theirs.launcher == *name)
            }
        }
    }

    fn say(&self, cx: &App) -> SharedString {
        match self {
            Self::All => words::ALL.say(cx),
            Self::Named(name) | Self::Launcher(name) => name.clone(),
            Self::Trouble => words::WITH_TROUBLE.say(cx),
            Self::Ours => words::FROM_MORU.say(cx),
        }
    }

    pub fn count(&self, library: &Library) -> usize {
        library.packs.iter().filter(|pack| self.has(pack)).count()
    }

    /// Those there is something in, and this one.
    pub fn all(library: &Library, now: &Self) -> Vec<(Self, usize)> {
        let packs = library.packs.iter();
        let mut launchers: Vec<_> = packs
            .filter_map(|pack| Some(pack.theirs.as_ref()?.launcher.clone()))
            .collect();
        launchers.sort();
        launchers.dedup();
        let made = made(library).into_iter().map(Self::Named);
        [Self::All]
            .into_iter()
            .chain(made)
            .chain([Self::Trouble, Self::Ours])
            .chain(launchers.into_iter().map(Self::Launcher))
            .map(|group| {
                let count = group.count(library);
                (group, count)
            })
            .filter(|(group, count)| *count > 0 || group == now)
            .collect()
    }

    /// Whether moru knows it by itself.
    fn is_given(&self) -> bool {
        matches!(self, Self::Ours | Self::Launcher(_))
    }
}

/// The groups that the person has made.
pub fn made(library: &Library) -> Vec<SharedString> {
    let packs = library.packs.iter();
    let mut made: Vec<_> = packs.filter_map(|pack| pack.group.clone()).collect();
    made.sort();
    made.dedup();
    made
}

/// The button that says which are shown and opens the others. There is none as long as nobody has made a group.
pub fn filter(
    home: &Home,
    library: &Library,
    fit: Fit,
    window: &mut Window,
    cx: &mut Context<Home>,
) -> Option<AnyElement> {
    if home.group == Group::All && made(library).is_empty() {
        return None;
    }
    let is_open = home.has_open(&Of::Tool(Tool::Groups));
    let most = match fit {
        Fit::Wide => 180.,
        Fit::Snug | Fit::Tight => 126.,
        _ => 110.,
    };
    let label = home.group.say(cx);
    let name = format!("{}: {label}", words::GROUP.say(cx));
    let count = home.group.count(library).to_string();
    let p = cx.colors();
    let sign = if is_open {
        Icon::ChevronUp
    } else {
        Icon::ChevronDown
    };
    let count = text(count).style(Type::of(13., 500, 18.)).tabular();
    let count = count.color(p.fg_muted);
    let label = text(label).style(Type::of(14., 550, 17.)).ellipsis();
    let (label, sign) = (label.color(p.fg), icon(sign, 14., p.fg_2));
    let button = opener(home, Tool::Groups, name, p.line_strong, window, cx);
    let button = match fit >= Fit::Slim {
        true => button.w(px(34.)).child(count),
        false => button
            .max_w(px(most))
            .px(px(if fit >= Fit::Snug { 8. } else { 12. }))
            .child(div().min_w_0().child(label))
            .child(count)
            .child(sign),
    };
    Some(button.into_any_element())
}

impl Home {
    pub(crate) fn groups(&self, cx: &mut Context<Self>) -> Vec<Item> {
        let library = self.library(cx);
        let groups = Group::all(&library, &self.group);
        let first_given = groups.iter().position(|(group, _)| group.is_given());
        let mut items = Vec::with_capacity(groups.len() + 1);
        for (ix, (group, count)) in groups.into_iter().enumerate() {
            if first_given == Some(ix) {
                items.push(Item::line());
            }
            let (view, is_on) = (cx.entity(), group == self.group);
            let label = group.say(cx);
            let is_bad = group == Group::Trouble;
            let show = move |window: &mut Window, cx: &mut App| {
                view.update(cx, |home, cx| home.show(group.clone(), window, cx))
            };
            let item = Item::new(label, show)
                .value(count.to_string())
                .marked(is_on);
            items.push(if is_bad { item.icon(Icon::Alert) } else { item });
        }
        items
    }

    /// Shows only these, from the first line on.
    pub fn show(&mut self, group: Group, window: &mut Window, cx: &mut Context<Self>) {
        self.group = group;
        self.in_group = None;
        self.go_to_top();
        self.find(cx);
        window.focus(&self.focus, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::Theirs;

    #[test]
    fn only_groups_with_something_in_them_are_there() {
        let from = |launcher: Option<&'static str>, group: Option<&'static str>| Pack {
            theirs: launcher.map(|launcher| Theirs {
                launcher: launcher.into(),
                place: launcher.into(),
                is_here: true,
            }),
            group: group.map(Into::into),
            ..Pack::default()
        };
        let mut library = Library {
            packs: vec![
                from(None, Some("친구들이랑")),
                from(Some("Prism Launcher"), None),
                from(Some("CurseForge"), Some("언젠가")),
                from(Some("CurseForge"), Some("친구들이랑")),
            ],
            ..Library::default()
        };
        let of =
            |library: &Library, now: &Group| -> Vec<(Group, usize)> { Group::all(library, now) };
        let named = |name: &'static str| Group::Named(name.into());
        let launcher = |name: &'static str| Group::Launcher(name.into());
        assert_eq!(
            of(&library, &Group::All),
            [
                (Group::All, 4),
                (named("언젠가"), 1),
                (named("친구들이랑"), 2),
                (Group::Ours, 1),
                (launcher("CurseForge"), 2),
                (launcher("Prism Launcher"), 1),
            ]
        );
        library.packs[1].state = State::Trouble;
        assert!(of(&library, &Group::All).contains(&(Group::Trouble, 1)));
        // The one that is shown stays there when nothing is left in it.
        library.packs[1].state = State::Ready;
        assert!(of(&library, &Group::Trouble).contains(&(Group::Trouble, 0)));
    }
}
