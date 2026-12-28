//! What can be done with a pack, behind the other button of the mouse and behind 「···」.

use gpui::{App, Bounds, Context, Entity, Pixels, Point, SharedString, Subscription, Window};
use moru_frame::{
    Place,
    pack_menu::{self, About, Deed as Rest, Holds, ask_to_remove},
};
use moru_ui::{Closed, Item, Menu};

use crate::{
    Home,
    data::{Act, Pack, State},
    group,
    status::{Deed, deeds},
    words,
};

/// What a menu was opened for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Of {
    Pack(SharedString),
    Tool(Tool),
}

/// What opens one in the line above the packs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Groups,
    Orders,
    Sizes,
}

/// The menu that is open.
pub struct Held {
    pub of: Of,
    pub menu: Entity<Menu>,
    _closed: Subscription,
}

/// Where a menu opens.
#[derive(Clone, Copy)]
pub enum At {
    Pointer(Point<Pixels>),
    Below(Bounds<Pixels>),
}

impl Home {
    pub fn has_open(&self, of: &Of) -> bool {
        self.menu.as_ref().is_some_and(|held| held.of == *of)
    }

    pub(crate) fn hold(&mut self, of: Of, menu: Entity<Menu>, cx: &mut Context<Self>) {
        let closed = cx.subscribe(&menu, |home, menu, _: &Closed, cx| {
            // Another one may be open by now.
            home.menu.take_if(|held| held.menu == menu);
            cx.notify();
        });
        self.menu = Some(Held {
            of,
            menu,
            _closed: closed,
        });
        cx.notify();
    }

    pub(crate) fn close_menu(&mut self, cx: &mut Context<Self>) {
        self.menu = None;
        cx.notify();
    }

    /// Opens what is behind a button above the packs, or shuts it.
    pub fn turn(&mut self, tool: Tool, window: &mut Window, cx: &mut Context<Self>) {
        let of = Of::Tool(tool);
        if self.has_open(&of) {
            return self.close_menu(cx);
        }
        let (items, width) = match tool {
            Tool::Groups => (self.groups(cx), 226.),
            Tool::Orders => (self.orders(cx), 180.),
            Tool::Sizes => (self.sizes(cx), 158.),
        };
        let button = self.tools[tool as usize];
        let shell = self.shell.upgrade();
        let room = shell.map(|shell| shell.read(cx).room(window));
        let ends = room.is_some_and(|room| f32::from(button.left()) + width > room);
        let menu = Menu::below(button, items, window, cx);
        menu.update(cx, |menu, _| {
            menu.set_width(width);
            menu.set_ends(ends || tool == Tool::Sizes);
        });
        self.hold(of, menu, cx);
    }

    pub fn show_menu(
        &mut self,
        key: &SharedString,
        at: At,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let of = Of::Pack(key.clone());
        // 「···」 shuts it again.
        if matches!(at, At::Below(_)) && self.has_open(&of) {
            return self.close_menu(cx);
        }
        let library = self.library(cx);
        let Some(pack) = self.pack(key, &library).filter(|pack| pack.is_here()) else {
            return;
        };
        self.chosen = key.clone();
        let items = self.items(pack, &group::made(&library), window, cx);
        let menu = match at {
            At::Pointer(at) => Menu::open(at, items, window, cx),
            At::Below(button) => Menu::below(button, items, window, cx),
        };
        self.hold(of, menu, cx);
    }

    fn items(
        &self,
        pack: &Pack,
        groups: &[SharedString],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Item> {
        let (home, id) = (cx.entity(), pack.id.clone());
        let does = |deed: Deed| {
            let (home, key) = (home.clone(), pack.key().clone());
            let does = move |window: &mut Window, cx: &mut App| {
                home.update(cx, |home, cx| home.does(&key, deed, window, cx))
            };
            Item::new(deed.label(cx), does).icon(deed.icon())
        };
        let [first, other] = deeds(pack, self.side(cx));
        let mut items = vec![does(first).first(), does(other)];
        if pack.offer.is_some() && !matches!(pack.state, State::Updating { .. }) {
            items.push(does(Deed::PutFree));
        }
        if ![first, other].contains(&Deed::Details) {
            items.push(does(Deed::Details));
        }
        if pack.is_coming() {
            return items;
        }
        items.push(Item::line());
        let open = {
            let (home, id) = (home.clone(), id.clone());
            move |folder, cx: &mut App| {
                let act = Act::OpenFolder(id.clone(), folder);
                home.update(cx, |home, cx| home.act(act, cx))
            }
        };
        items.extend(pack_menu::folders(open, cx));
        items.push(Item::line());
        let give = {
            let (home, id, name) = (home.clone(), id.clone(), pack.name.clone());
            move |gigabytes, _: &mut Window, cx: &mut App| {
                home.update(cx, |home, cx| {
                    home.act(Act::Memory(id.clone(), gigabytes), cx);
                    home.say(words::has_memory(&name, gigabytes, cx), cx);
                })
            }
        };
        items.push(pack_menu::memory(pack.memory, give, window, cx));
        let put = {
            let (home, id, before) = (home.clone(), id.clone(), pack.group.clone());
            move |group: Option<SharedString>, _: &mut Window, cx: &mut App| {
                if group != before {
                    let (id, before) = (id.clone(), before.clone());
                    home.update(cx, |home, cx| home.put_in_group(id, group, before, cx))
                }
            }
        };
        items.push(pack_menu::group(
            pack.group.as_ref(),
            groups,
            put,
            window,
            cx,
        ));
        let about = About {
            launcher: pack.theirs.as_ref().map(|theirs| theirs.launcher.clone()),
            is_busy: pack.is_busy(),
        };
        let (name, holds) = (pack.name.clone(), pack.holds);
        let rest = move |deed, window: &mut Window, cx: &mut App| {
            home.update(cx, |home, cx| {
                home.does_rest(&id, &name, holds, deed, window, cx)
            })
        };
        items.extend(pack_menu::rest(&about, rest, cx));
        items
    }

    fn put_in_group(
        &mut self,
        id: SharedString,
        group: Option<SharedString>,
        before: Option<SharedString>,
        cx: &mut Context<Self>,
    ) {
        let said = words::is_in_group(group.as_deref(), cx);
        self.act(Act::Group(id.clone(), group), cx);
        let home = cx.weak_entity();
        let undo = move |_: &mut Window, cx: &mut App| {
            let act = Act::Group(id.clone(), before.clone());
            home.update(cx, |home, cx| home.act(act, cx)).ok();
        };
        self.shell
            .update(cx, |shell, cx| shell.say_with_undo(said, undo, cx))
            .ok();
    }

    pub(crate) fn does_rest(
        &mut self,
        id: &SharedString,
        name: &str,
        holds: Holds,
        deed: Rest,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match deed {
            Rest::Duplicate => self.act(Act::Duplicate(id.clone()), cx),
            Rest::Export => self.go(Place::Export(id.clone()), window, cx),
            Rest::Remove => {
                let (home, act) = (cx.entity(), Act::Remove(id.clone()));
                let remove = move |_: &mut Window, cx: &mut App| {
                    home.update(cx, |home, cx| home.act(act.clone(), cx))
                };
                let shell = self.shell.clone();
                window.defer(cx, {
                    let name = name.to_owned();
                    move |window, cx| ask_to_remove(&shell, &name, holds, remove, window, cx)
                });
            }
        }
    }
}
