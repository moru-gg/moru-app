//! 「설정」: how much memory the pack's game gets, how it opens, its folders, and what else belongs to this pack alone.

use std::path::PathBuf;

use gpui::{
    App, AppContext as _, ClickEvent, Div, Entity, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, WeakEntity, Window,
    accesskit::{Role, Toggled},
    div,
    prelude::FluentBuilder,
    px,
};
use moru_frame::{
    Folder, Memory as Shown, MemoryPanel, OfPack, Pick, Shell, pack_menu, scope,
    starting::{Starting, Ways},
};
use moru_ui::{
    Breadth, Button, Colors, Icon, Mood, Room, Setting, Touch, Type, button, clear, icon, is_short,
    menu_button, picture, pressable, select, setting, settings, text, toggle, trouble, unfolding,
};

use crate::{
    PackScreen,
    data::{Act, Backdrop, Behind, Can, Choices, Computer, Loader, Memory, Pack},
    safety::{self, Question},
    standing::is_busy,
    words,
};

type Cx<'a> = gpui::Context<'a, PackScreen>;

const GB: u32 = 1024;

/// A button at the end of a row.
fn small(id: &'static str, words: SharedString) -> Button {
    button(id, words).in_row().raised()
}

/// For a button.
fn ask(act: Act, cx: &Cx) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    cx.listener(move |screen, _, _, cx| screen.act(act.clone(), cx))
}

/// The same for what is kept from then on.
fn keep(act: Act, cx: &Cx) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    cx.listener(move |screen, _, _, cx| screen.keep(act.clone(), cx))
}

/// The window and what only experts change, for this pack.
pub fn starting(
    ways: Ways,
    shell: WeakEntity<Shell>,
    window: &mut Window,
    cx: &mut Cx,
) -> Entity<Starting> {
    let screen = cx.weak_entity();
    let keep = move |way, cx: &mut App| {
        let keep = |screen: &mut PackScreen, cx: &mut Cx| screen.act(Act::Start(way), cx);
        screen.update(cx, keep).ok();
    };
    cx.new(|cx| Starting::new(ways, shell, keep, window, cx))
}

/// What the panel has to know. None until it is known what the computer has.
fn memory(pack: &Pack) -> Option<Shown> {
    let Memory {
        set,
        is_own,
        needs,
        computer,
    } = pack.settings.memory;
    let Computer { has_mb, spare_mb } = computer?;
    let gigabytes = |mb: u32| (mb + GB / 2) / GB;
    let needs = needs.map(gigabytes);
    Some(Shown {
        set: set.map(gigabytes),
        needs: needs.map(|needs| (needs, needs)),
        enough: gigabytes(spare_mb),
        whole: gigabytes(has_mb).max(2),
        pack: Some(OfPack {
            name: pack.name.clone(),
            mods: Some(pack.mods.len()).filter(|count| *count > 0),
            is_own,
        }),
    })
}

impl PackScreen {
    /// Tells what can be set here how things are.
    pub(crate) fn tell_settings(&mut self, pack: &Pack, window: &mut Window, cx: &mut Cx) {
        let ways = pack.settings.ways.clone();
        self.starting
            .update(cx, |starting, cx| starting.know(ways, window, cx));
        // Its panel is made once it is known what the computer has.
        let Some(known) = memory(pack) else {
            return;
        };
        if let Some(panel) = &self.memory {
            return panel.update(cx, |panel, cx| panel.know(known, cx));
        }
        let (screen, shell) = (cx.weak_entity(), self.shell.clone());
        let keep = move |wanted, _: &mut Window, cx: &mut App| {
            let keep = |screen: &mut Self, cx: &mut Cx| screen.act(Act::SetMemory(wanted), cx);
            screen.update(cx, keep).ok();
        };
        self.memory = Some(cx.new(|cx| MemoryPanel::new(known, shell, keep, window, cx)));
    }

    /// Another kind of loader. Where mods stay behind with it, that is said first, and what worlds lose with them.
    pub fn choose_loader(&mut self, name: &str, window: &mut Window, cx: &mut Cx) {
        let desk = self.desk.read(cx);
        let (pack, choices) = (desk.pack(&self.id), desk.choices(&self.id));
        let Some(loader) = choices.loaders.iter().find(|loader| loader.name == name) else {
            return;
        };
        let version = loader.recommended.as_ref().or(loader.versions.first());
        let act = Act::ChangeLoader(name.to_owned().into(), version.cloned().unwrap_or_default());
        let leaves = loader.leaves;
        if leaves.mods == 0 {
            return self.act(act, cx);
        }
        let question = Question {
            title: words::other_loader(&pack.loader_name, name, cx),
            why: Some(words::leaves(leaves, name, cx)),
            harms_worlds: leaves.things,
            harm: words::LOST_WITH_LOADER.say(cx),
            go: words::SWITCH,
            protect: words::BACK_UP_AND_SWITCH,
            signs: [None; 2],
        };
        let screen = cx.weak_entity();
        let go = move |_: &mut Window, cx: &mut App| {
            let act = act.clone();
            screen.update(cx, |screen, cx| screen.act(act, cx)).ok();
        };
        safety::ask(&self.desk, &self.shell, &self.id, question, go, window, cx);
    }

    fn pick_picture(&mut self, cx: &mut Cx) {
        let shell = self.shell.clone();
        Pick::File.then(&shell, cx, |screen: &mut Self, path, cx| {
            screen.act(Act::Show(Behind::Own(path)), cx)
        });
    }

    fn pick_java(&mut self, cx: &mut Cx) {
        let shell = self.shell.clone();
        Pick::File.then(&shell, cx, |screen: &mut Self, path, cx| {
            screen.act(Act::SetJava(Some(path)), cx)
        });
    }

    fn turn_mangchi(&mut self, on: bool, cx: &mut Cx) {
        self.act(Act::ShowInGame(on), cx);
        let words = if on {
            words::MANGCHI_NEXT
        } else {
            words::MANGCHI_GONE
        };
        let words = words.say(cx);
        self.shell.update(cx, |shell, cx| shell.say(words, cx)).ok();
    }

    pub(crate) fn settings(
        &mut self,
        pack: &Pack,
        choices: &Choices,
        can: Can,
        window: &mut Window,
        cx: &mut Cx,
    ) -> impl IntoElement + use<> {
        let memory = match &self.memory {
            Some(panel) => panel.clone().into_any_element(),
            None => MemoryPanel::waiting(cx).into_any_element(),
        };
        let opens = self
            .starting
            .update(cx, |starting, cx| starting.window(window, cx));
        let own = [
            (!choices.loaders.is_empty()).then(|| loader(pack, choices, cx)),
            Some(group(pack, choices, cx)),
            (!choices.accounts.is_empty()).then(|| account(pack, choices, window, cx)),
            can.make_shortcut.then(|| shortcut(cx)),
            pictures(pack, window, cx),
            mangchi(pack, cx),
        ];
        let most = Breadth::Settings
            .of(window)
            .map_or(1000., |(_, width)| width);
        div()
            .flex()
            .flex_col()
            .max_w(px(most))
            .gap(px(if is_short(window) { 10. } else { 14. }))
            .child(memory)
            .child(settings(vec![opens]))
            .child(folders(window, cx))
            .child(settings(own.into_iter().flatten().collect()))
            .child(self.for_experts(pack, choices, window, cx))
            .children(self.end(pack, cx))
    }

    /// Folded, as most people never need it. What the pack has of its own is never out of sight at first.
    fn for_experts(
        &mut self,
        pack: &Pack,
        choices: &Choices,
        window: &mut Window,
        cx: &mut Cx,
    ) -> impl IntoElement + use<> {
        let ways = &pack.settings.ways;
        let has_own = pack.settings.java.is_own()
            || ways.java_args.is_own()
            || ways.before.is_own()
            || ways.after.is_own()
            || ways.variables.is_own();
        let is_open = self.shows_all.unwrap_or(has_own);
        let all = match is_open {
            true => {
                let java = java(pack, choices, window, cx);
                let more = self
                    .starting
                    .update(cx, |starting, cx| starting.for_experts(window, cx));
                std::iter::once(java).chain(more).collect()
            }
            false => Vec::new(),
        };
        let turn = cx.listener(move |screen: &mut Self, _, _, cx| {
            screen.shows_all = Some(!is_open);
            cx.notify();
        });
        let (title, is) = (words::FOR_EXPERTS.say(cx), words::FOR_EXPERTS_IS.say(cx));
        unfolding("for-experts", title, is, is_open)
            .settings(all)
            .on_click(turn)
    }

    /// The way it goes, or who alone can throw it away.
    fn end(&self, pack: &Pack, cx: &mut Cx) -> Option<Div> {
        let p = cx.colors();
        let end = div().flex().justify_end();
        if let Some(launcher) = &pack.launcher {
            let says = text(pack_menu::gone_from(launcher, cx))
                .size(13.)
                .color(p.fg_2);
            let says = div()
                .flex()
                .items_center()
                .gap(px(7.))
                .px(px(10.))
                .py(px(7.))
                .child(icon(Icon::Trash, 15., p.fg_2))
                .child(says);
            return Some(end.child(says));
        }
        let remove = button("remove-pack", words::REMOVE_PACK.say(cx))
            .in_row()
            .ghost()
            .icon(Icon::Trash)
            .accent(p.danger, clear())
            .on_click(cx.listener(|screen, _, window, cx| screen.ask_to_remove(window, cx)));
        (!is_busy(pack)).then(|| end.child(remove))
    }
}

/// All folders in one row, each by the name of what is in it.
fn folders(window: &Window, cx: &mut Cx) -> Div {
    let gap = match Room::of(window).is_compact() {
        true => 5.,
        false => 7.,
    };
    let buttons = Folder::ALL.map(|folder| {
        let id = SharedString::from(format!("open-{}", folder.name()));
        let open = button(id, folder.say(cx)).in_row().raised().wide();
        let open = match folder {
            Folder::Game => open.icon(Icon::Folder),
            _ => open,
        };
        let open = open.on_click(ask(Act::OpenFolder(folder), cx));
        // Each as wide as its word asks for, and the rest shared out among all.
        div().flex_auto().child(open)
    });
    div().flex().flex_wrap().gap(px(gap)).children(buttons)
}

fn loader(pack: &Pack, choices: &Choices, cx: &mut Cx) -> Setting {
    let loaders = &choices.loaders;
    let is_it = |loader: &Loader| loader.name == pack.loader_name;
    let at = loaders.iter().position(is_it);
    let names: Vec<_> = loaders.iter().map(|loader| loader.name.clone()).collect();
    let choose = {
        let names = names.clone();
        cx.processor(move |screen: &mut PackScreen, ix: usize, window, cx| {
            if Some(ix) != at {
                screen.choose_loader(&names[ix], window, cx);
            }
        })
    };
    let title = words::LOADER.say(cx);
    let which = select("loader", title.clone(), names, at)
        .hint(words::NO_LOADER.say(cx))
        .on_choose(choose);
    let version = at.map(|at| version(&loaders[at], &pack.loader_version, cx));
    setting(title)
        .what_for(words::LOADER_FOR.say(cx))
        .control(div().flex().gap(px(8.)).child(which).children(version))
}

/// Which version of the loader it has.
fn version(loader: &Loader, now: &SharedString, cx: &mut Cx) -> impl IntoElement + use<> {
    let mut versions = loader.versions.clone();
    // It may be older than all that are offered.
    if !versions.contains(now) {
        versions.insert(0, now.clone());
    }
    let at = versions.iter().position(|version| version == now);
    let names = versions
        .iter()
        .map(
            |version| match loader.recommended.as_ref() == Some(version) {
                true => words::recommended(version, cx),
                false => version.clone(),
            },
        )
        .collect();
    let name = loader.name.clone();
    let choose = cx.processor(move |screen: &mut PackScreen, ix: usize, _, cx| {
        let version = versions[ix].clone();
        screen.keep(Act::ChangeLoader(name.clone(), version), cx);
    });
    select("loader-version", words::LOADER_VERSION.say(cx), names, at).on_choose(choose)
}

fn group(pack: &Pack, choices: &Choices, cx: &mut Cx) -> Setting {
    let groups = choices.groups.clone();
    let now = pack.settings.group.as_ref();
    let at = match now {
        None => Some(0),
        Some(now) => groups.iter().position(|one| one == now).map(|at| at + 1),
    };
    let none = words::NO_GROUP.say(cx);
    let names = std::iter::once(none).chain(groups.iter().cloned());
    let names = names.collect();
    let new = button("new-group", words::NEW_GROUP.say(cx))
        .ghost()
        .alone(34., 34.)
        .icon(Icon::Plus);
    let put = {
        let screen = cx.weak_entity();
        move |group: Option<SharedString>, _: &mut Window, cx: &mut App| {
            let group = group.unwrap_or_default();
            let keep = |screen: &mut PackScreen, cx: &mut Cx| screen.keep(Act::SetGroup(group), cx);
            screen.update(cx, keep).ok();
        }
    };
    let new = {
        let groups = groups.clone();
        menu_button(new, move |window, cx| {
            vec![pack_menu::new_group(&groups, put.clone(), window, cx)]
        })
    };
    let choose = cx.processor(move |screen: &mut PackScreen, ix: usize, _, cx| {
        let group = ix.checked_sub(1).map(|at| groups[at].clone());
        screen.keep(Act::SetGroup(group.unwrap_or_default()), cx);
    });
    let title = words::GROUP.say(cx);
    let which = select("group", title.clone(), names, at).on_choose(choose);
    setting(title)
        .what_for(words::GROUP_FOR.say(cx))
        .control(div().flex().gap(px(6.)).child(which).child(new))
}

fn account(pack: &Pack, choices: &Choices, window: &mut Window, cx: &mut Cx) -> Setting {
    let own = pack.settings.account.as_ref();
    let accounts = choices.accounts.iter();
    let at = own.and_then(|own| accounts.clone().position(|(id, _)| id == own));
    let usual = moru_frame::words::AS_USUAL.say(cx);
    let names = std::iter::once(usual).chain(accounts.clone().map(|(_, name)| name.clone()));
    let names = names.collect();
    let ids: Vec<_> = accounts.map(|(id, _)| id.clone()).collect();
    let choose = cx.processor(move |screen: &mut PackScreen, ix: usize, _, cx| {
        let account = ix.checked_sub(1).map(|at| ids[at].clone());
        screen.keep(Act::SetAccount(account), cx);
    });
    let give_up = keep(Act::SetAccount(None), cx);
    let title = words::ACCOUNT.say(cx);
    let which = select(
        "account",
        title.clone(),
        names,
        Some(at.map_or(0, |at| at + 1)),
    );
    setting(title)
        .whose(scope("usual-account", at.is_some(), give_up, window, cx))
        .what_for(words::ACCOUNT_FOR.say(cx))
        .control(which.on_choose(choose))
}

fn shortcut(cx: &mut Cx) -> Setting {
    let make = small("make-shortcut", words::MAKE.say(cx))
        .icon(Icon::External)
        .on_click(ask(Act::MakeShortcut, cx));
    setting(words::SHORTCUT.say(cx))
        .what_for(words::SHORTCUT_FOR.say(cx))
        .control(make)
}

/// Which picture is behind the pack's name.
fn pictures(pack: &Pack, window: &mut Window, cx: &mut Cx) -> Option<Setting> {
    if pack.coming.is_some() {
        return None;
    }
    let mut all = Vec::with_capacity(4);
    let mut has_own = false;
    for Backdrop {
        what,
        picture,
        is_on,
    } in &pack.backdrops
    {
        has_own |= matches!(what, Behind::Own(_));
        let name = words::behind(what).say(cx);
        let one = choice(name, Some((picture, *is_on)), window, cx);
        all.push(one.on_click(keep(Act::Show(what.clone()), cx)));
    }
    if !has_own {
        let place = choice(words::MINE.say(cx), None, window, cx);
        all.push(place.on_click(pick_picture(cx)));
    }
    let file = small("pick-picture", words::OWN_FILE.say(cx))
        .icon(Icon::Folder)
        .on_click(pick_picture(cx));
    let row = div().flex().items_center().gap(px(12.));
    let row = setting(words::PICTURE.say(cx))
        .what_for(words::PICTURE_FOR.say(cx))
        .control(row.children(all).child(file));
    Some(row)
}

fn pick_picture(cx: &Cx) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    cx.listener(|screen, _, _, cx| screen.pick_picture(cx))
}

/// One of the pictures and whether it is the chosen one, or a place for one, with its name below.
fn choice(
    name: SharedString,
    shown: Option<(&SharedString, bool)>,
    window: &mut Window,
    cx: &mut Cx,
) -> gpui::Stateful<Div> {
    let id = SharedString::from(format!("behind-{name}"));
    let touch = Touch::on(id.clone(), window, cx);
    let (wide, high) = match Room::of(window).is_compact() {
        true => (60., 38.),
        false => (76., 46.),
    };
    let p = cx.colors();
    let is_on = shown.is_some_and(|(_, is_on)| is_on);
    let (edge, color, weight) = match is_on {
        true => (p.sage, p.ok, 640),
        false => (p.line_strong.opacity(touch.over), p.fg_2, 430),
    };
    let place = div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .w(px(wide))
        .h(px(high))
        .rounded(px(6.))
        .border_2()
        .border_color(edge)
        .bg(p.bg_deep)
        .child(match shown {
            Some((path, _)) => picture(path.clone())
                .round(4.)
                .size_full()
                .into_any_element(),
            None => icon(Icon::Plus, 16., p.fg_2).into_any_element(),
        });
    let label = text(name.clone()).style(Type::of(13., weight, 18.));
    pressable(id, name, &touch, cx)
        .when(shown.is_some(), |choice| {
            choice.role(Role::RadioButton).aria_toggled(match is_on {
                true => Toggled::True,
                false => Toggled::False,
            })
        })
        .relative()
        .flex()
        .flex_col()
        .flex_none()
        .items_center()
        .gap(px(4.))
        .min_w(px(76.))
        .rounded(px(6.))
        .child(place)
        .child(label.color(color))
        .children(touch.ring(6., cx))
}

/// moru's own mod, and which one it is. No row where it can't be in there.
fn mangchi(pack: &Pack, cx: &mut Cx) -> Option<Setting> {
    let mangchi = pack.mangchi.as_ref()?;
    let title = words::MANGCHI.say(cx);
    let mut row = setting(title.clone()).what_for(words::mangchi_for(&pack.languages, cx));
    if let Some(version) = &mangchi.version {
        let version = text(version.clone()).style(Type::of(13., 500, 18.));
        row = row.whose(version.tabular().color(cx.colors().fg_2));
    }
    if let Some(is_on) = mangchi.is_on {
        let turn = cx.listener(move |screen: &mut PackScreen, _, _, cx| {
            screen.turn_mangchi(!is_on, cx);
        });
        let says = if is_on { words::ON } else { words::OFF };
        let turns = toggle("mangchi", title, is_on)
            .says(says.say(cx))
            .on_click(turn);
        row = row.control(turns);
    }
    Some(row)
}

fn java(pack: &Pack, choices: &Choices, window: &mut Window, cx: &mut Cx) -> Setting {
    let rule = &pack.settings.java;
    let own = rule.own.as_ref().and_then(|own| own.program.as_ref());
    let mut javas = choices.javas.clone();
    // One that is gone, or that nobody has found, is there too as long as it is the chosen one.
    if let (Some(program), Some(java)) = (own, &rule.own)
        && !javas.iter().any(|(there, _)| there == program)
    {
        javas.insert(0, (program.clone(), java.name.clone()));
    }
    let at = own.and_then(|own| javas.iter().position(|(program, _)| program == own));
    let mut names = vec![words::as_usual(&rule.usual.name, cx)];
    names.extend(javas.iter().map(|(_, name)| name.clone()));
    names.push(words::OWN_FILE.say(cx));
    let programs: Vec<PathBuf> = javas.into_iter().map(|(program, _)| program).collect();
    let choose =
        cx.processor(
            move |screen: &mut PackScreen, ix: usize, _, cx| match ix.checked_sub(1) {
                None => screen.keep(Act::SetJava(None), cx),
                Some(at) => match programs.get(at) {
                    Some(program) => screen.keep(Act::SetJava(Some(program.clone())), cx),
                    None => screen.pick_java(cx),
                },
            },
        );
    let give_up = keep(Act::SetJava(None), cx);
    let title = words::JAVA.say(cx);
    let which = select(
        "java",
        title.clone(),
        names,
        Some(at.map_or(0, |at| at + 1)),
    );
    let row = setting(title)
        .whose(scope("usual-java", rule.is_own(), give_up, window, cx))
        .what_for(words::JAVA_FOR.say(cx))
        .control(which.on_choose(choose));
    match &rule.now().trouble {
        Some(why) => row
            .mood(Mood::Warn)
            .below(trouble(Mood::Warn, why.say(cx), None, cx)),
        None => row,
    }
}
