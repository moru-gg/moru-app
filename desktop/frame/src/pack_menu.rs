//! What can be done with a pack wherever it is met: the lines of the menu on its card and of the one on its page, and the
//! question before it goes.

use gpui::{App, AppContext, SharedString, WeakEntity, Window};
use moru_ui::{Field, Icon, Item, asking, button, dialog};
use serde::Deserialize;

use crate::{
    Folder, Shell, Word,
    words::{self as common, is_korean},
};

/// What its menu has to know of a pack.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct About {
    /// Where it has to be deleted, if that isn't here.
    pub launcher: Option<SharedString>,
    /// Something is done with it that has to end before it can go.
    pub is_busy: bool,
}

/// What both menus end with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Deed {
    Duplicate,
    Export,
    /// After [`ask_to_remove`].
    Remove,
}

/// What somebody has made in a pack, which goes with it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Holds {
    pub worlds: u32,
    pub screenshots: u32,
}

/// How much memory a pack's game gets.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Memory {
    /// In gigabytes. None as long as nobody has counted what its mods need.
    pub gigabytes: Option<u32>,
    /// Said for this pack alone.
    pub is_own: bool,
    /// Packs of which nobody says anything get as much as their mods need.
    pub is_auto: bool,
    /// As much as there is in the computer.
    pub most: Option<u32>,
}

const SIZES: [u32; 7] = [2, 4, 6, 8, 10, 12, 16];

const OPEN_GAME: Word = Word("게임 폴더 열기", "Open game folder");
const OTHERS: Word = Word("다른 폴더", "Other folders");
const MEMORY: Word = Word("게임에 쓸 램", "Game memory");
const AUTO: Word = Word("자동", "Auto");
const AS_USUAL: Word = Word("기본값대로", "Use default");
const OWN_SIZE: Word = Word("직접 입력", "Custom");
const SAVE: Word = Word("저장하기", "Save");
const ADD: Word = Word("묶음에 넣기", "Add to group");
const MOVE: Word = Word("묶음 바꾸기", "Change group");
const OUT: Word = Word("묶음에서 빼기", "Remove from group");
const NEW: Word = Word("새 묶음 만들기", "Create a group");
const NAME: Word = Word("묶음 이름", "Group name");
const DUPLICATE: Word = Word("월드 빼고 복제하기", "Duplicate without worlds");
const EXPORT: Word = Word("모드팩 내보내기", "Export modpack");
const REMOVE: Word = Word("모드팩 지우기", "Delete modpack");
const REMOVE_NOW: Word = Word("지우기", "Delete");
/// For so many days what was deleted is in the settings.
const KEPT: u32 = 30;

/// 「10GB」
pub fn gigabytes(count: u32, cx: &App) -> SharedString {
    match is_korean(cx) {
        true => format!("{count}GB"),
        false => format!("{count} GB"),
    }
    .into()
}

/// The folder of its game in one press, and those in it behind another line.
pub fn folders(open: impl Fn(Folder, &mut App) + Clone + 'static, cx: &App) -> [Item; 2] {
    let game = open.clone();
    [
        Item::new(OPEN_GAME.say(cx), move |_, cx| game(Folder::Game, cx)).icon(Icon::Folder),
        Item::more(OTHERS.say(cx), Folder::inside(open, cx)).icon(Icon::Folder),
    ]
}

/// How much memory its game gets, and any other amount. None is what packs get of which nobody says anything.
pub fn memory(
    now: Memory,
    give: impl Fn(Option<u32>, &mut Window, &mut App) + Clone + 'static,
    window: &mut Window,
    cx: &mut App,
) -> Item {
    let usual = if now.is_auto { AUTO } else { AS_USUAL }.say(cx);
    let value = now.gigabytes.map(|count| gigabytes(count, cx));
    let value: Option<SharedString> = match (value, now.is_auto && !now.is_own) {
        (Some(size), true) => Some(format!("{usual} {size}").into()),
        (None, true) => Some(usual.clone()),
        (size, false) => size,
    };
    let to = |size: Option<u32>| {
        let give = give.clone();
        move |window: &mut Window, cx: &mut App| give(size, window, cx)
    };
    let fits = |size: &u32| now.most.is_none_or(|most| *size <= most);
    let mut items = vec![Item::new(usual, to(None)).checked(!now.is_own)];
    items.extend(SIZES.into_iter().filter(fits).map(|size| {
        let is_it = now.is_own && now.gigabytes == Some(size);
        Item::new(gigabytes(size, cx), to(Some(size))).checked(is_it)
    }));
    let field = cx.new(|cx| {
        let mut field = Field::new("own-memory", "", window, cx).sunk();
        field.set_words(
            now.gigabytes.map_or(String::new(), |size| size.to_string()),
            cx,
        );
        field
    });
    let typed = field.clone();
    let own = Item::form(OWN_SIZE.say(cx), field, SAVE.say(cx), move |window, cx| {
        let size = typed.read(cx).words().trim().parse().ok();
        let most = now.most.unwrap_or(u32::MAX);
        if let Some(size @ 1..) = size {
            give(Some(size.min(most)), window, cx)
        }
    });
    items.extend([Item::line(), own]);
    let item = Item::more(MEMORY.say(cx), items).icon(Icon::Memory);
    match value {
        Some(value) => item.value(value),
        None => item,
    }
}

/// Into one of the `groups` there are, into a new one, or out of the one it is in.
pub fn group(
    now: Option<&SharedString>,
    groups: &[SharedString],
    put: impl Fn(Option<SharedString>, &mut Window, &mut App) + Clone + 'static,
    window: &mut Window,
    cx: &mut App,
) -> Item {
    let into = |group: Option<SharedString>| {
        let put = put.clone();
        move |window: &mut Window, cx: &mut App| put(group.clone(), window, cx)
    };
    let mut items: Vec<_> = groups
        .iter()
        .map(|group| {
            Item::new(group.clone(), into(Some(group.clone()))).checked(now == Some(group))
        })
        .collect();
    if now.is_some() {
        items.push(Item::new(OUT.say(cx), into(None)).icon(Icon::Minus));
    }
    if !groups.is_empty() {
        items.push(Item::line());
    }
    let form = new_group(groups, put, window, cx);
    items.push(Item::more(NEW.say(cx), vec![form]).icon(Icon::Plus));
    let label = if now.is_some() { MOVE } else { ADD };
    Item::more(label.say(cx), items).icon(Icon::Layers)
}

/// Where a new one gets its name, in a menu.
pub fn new_group(
    groups: &[SharedString],
    put: impl Fn(Option<SharedString>, &mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) -> Item {
    let field = cx.new(|cx| Field::new("group-name", "", window, cx).sunk());
    let (typed, groups) = (field.clone(), Box::<[SharedString]>::from(groups));
    let make = move |window: &mut Window, cx: &mut App| {
        let name = typed.read(cx).words().trim().to_owned();
        if name.is_empty() {
            return;
        }
        // Another one of the same name would be none.
        let same = |group: &&SharedString| group.to_lowercase() == name.to_lowercase();
        let there = groups.iter().find(same).cloned();
        put(Some(there.unwrap_or_else(|| name.into())), window, cx)
    };
    Item::form(NAME.say(cx), field, NEW.say(cx), make)
}

/// 「CurseForge에서 지워 주세요」, of a pack that isn't moru's to delete.
pub fn gone_from(launcher: &str, cx: &App) -> SharedString {
    match is_korean(cx) {
        true => format!("{launcher}에서 지워 주세요"),
        false => format!("Delete in {launcher}"),
    }
    .into()
}

/// The end of both menus.
pub fn rest(
    about: &About,
    act: impl Fn(Deed, &mut Window, &mut App) + Clone + 'static,
    cx: &App,
) -> Vec<Item> {
    let item = |deed: Deed, word: Word, icon: Icon| {
        let act = act.clone();
        Item::new(word.say(cx), move |window, cx| act(deed, window, cx)).icon(icon)
    };
    let mut items = vec![
        Item::line(),
        item(Deed::Duplicate, DUPLICATE, Icon::Copy),
        item(Deed::Export, EXPORT, Icon::Upload),
    ];
    match &about.launcher {
        Some(launcher) => {
            let gone = Item::says(gone_from(launcher, cx)).icon(Icon::Trash);
            items.extend([Item::line(), gone]);
        }
        None if about.is_busy => {}
        None => {
            let remove = item(Deed::Remove, REMOVE, Icon::Trash).danger();
            items.extend([Item::line(), remove]);
        }
    }
    items
}

/// 「월드 2개와 스크린샷 34장도 함께 지워져요.」 None where there is nothing of that.
fn goes_too(holds: Holds, is_korean: bool) -> Option<String> {
    let one = |count: u32, korean: String, one: &str, many: String| {
        (count > 0).then(|| match (is_korean, count) {
            (true, _) => korean,
            (false, 1) => one.to_owned(),
            (false, _) => many,
        })
    };
    let Holds {
        worlds,
        screenshots,
    } = holds;
    let worlds = one(
        worlds,
        format!("월드 {worlds}개"),
        "1 world",
        format!("{worlds} worlds"),
    );
    let screenshots = one(
        screenshots,
        format!("스크린샷 {screenshots}장"),
        "1 screenshot",
        format!("{screenshots} screenshots"),
    );
    let both = match (worlds, screenshots) {
        (Some(worlds), Some(shots)) if is_korean => format!("{worlds}와 {shots}"),
        (Some(worlds), Some(shots)) => format!("{worlds} and {shots}"),
        (one, other) => one.or(other)?,
    };
    Some(match is_korean {
        true => format!("{both}도 함께 지워져요."),
        false => format!("This also deletes {both}."),
    })
}

/// Asks whether a pack is really to go, with all that was played in it.
pub fn ask_to_remove(
    shell: &WeakEntity<Shell>,
    name: &str,
    holds: Holds,
    remove: impl Fn(&mut Window, &mut App) + Clone + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    let (title, comes_back) = match is_korean(cx) {
        true => (
            format!("{name} 모드팩을 지울까요?"),
            format!("{KEPT}일 동안 설정에서 되돌릴 수 있어요."),
        ),
        false => (
            format!("Delete {name}?"),
            format!("You can restore it in Settings for {KEPT} days."),
        ),
    };
    let says = match goes_too(holds, is_korean(cx)) {
        Some(goes) => format!("{goes}\n{comes_back}"),
        None => comes_back,
    };
    let (title, says) = (SharedString::from(title), SharedString::from(says));
    let of = shell.clone();
    let question = asking(cx, move |_, cx| {
        let shut = {
            let shell = of.clone();
            move |window: &mut Window, cx: &mut App| {
                shell
                    .update(cx, |shell, cx| shell.ask(None, window, cx))
                    .ok();
            }
        };
        let (leave, keep, gone) = (shut.clone(), shut.clone(), shut);
        let remove = remove.clone();
        dialog("remove-pack", title.clone())
            .says(says.clone())
            .answer(
                button("remove", REMOVE_NOW.say(cx))
                    .danger()
                    .icon(Icon::Trash)
                    .on_click(move |_, window, cx| {
                        gone(window, cx);
                        remove(window, cx)
                    }),
            )
            .answer(
                button("keep", common::CLOSE.say(cx))
                    .first()
                    .on_click(move |_, window, cx| keep(window, cx)),
            )
            .on_close(common::CLOSE.say(cx), move |_, window, cx| {
                leave(window, cx)
            })
    });
    shell
        .update(cx, |shell, cx| shell.ask(Some(question.into()), window, cx))
        .ok();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_goes_with_a_pack_is_counted() {
        let says = |worlds, screenshots, is_korean| {
            goes_too(
                Holds {
                    worlds,
                    screenshots,
                },
                is_korean,
            )
            .unwrap_or_default()
        };
        assert_eq!(
            says(2, 34, true),
            "월드 2개와 스크린샷 34장도 함께 지워져요."
        );
        assert_eq!(says(0, 1, true), "스크린샷 1장도 함께 지워져요.");
        assert_eq!(
            says(1, 34, false),
            "This also deletes 1 world and 34 screenshots."
        );
        assert_eq!(says(3, 0, false), "This also deletes 3 worlds.");
        assert_eq!(says(0, 0, true), "");
    }
}
