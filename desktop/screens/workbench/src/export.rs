//! A finished translation as files, to put in by hand or to give to somebody, in a drawer beside the page.

use gpui::{
    AnyElement, App, ClickEvent, Context, Div, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window,
    accesskit::{Role, Toggled},
    div,
    prelude::FluentBuilder,
    px,
};
use moru_frame::words as common;
use moru_ui::{
    Colors, Icon, Touch, Type, button, checkbox, clear, drawer, is_short, plate, pressable, text,
    waits,
};

use crate::{
    Beside, Workbench,
    data::{Act, Done, Made, MadeKind, Output},
    parts, words,
    work::drawer_width,
};

/// What comes with the files if somebody wants that.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Extras {
    /// Also with the source beside the translation.
    bilingual: bool,
    /// Also a resource pack for each mod.
    per_mod: bool,
}

pub(crate) fn beside(
    screen: &Workbench,
    done: &Done,
    window: &mut Window,
    cx: &mut Context<Workbench>,
) -> AnyElement {
    let output = screen.desk.read(cx).output(&screen.pack);
    let failed = output
        .problem
        .as_ref()
        .map(|problem| parts::went_wrong("export-failed", problem, screen, cx));
    let body = of_pack(screen, &output, window, cx);
    let foot = foot(screen, &output, cx);
    let (from, into) = &done.languages;
    let languages = format!("{} → {}", from.say(cx), into.say(cx));
    let is_open = screen.beside == Some(Beside::Export);
    let drawer = drawer("export-files", drawer_width(window), is_open)
        .titled(words::EXPORT.say(cx), common::CLOSE.say(cx))
        .note(format!("{} / {languages}", done.pack.name))
        .on_close(cx.listener(|screen, _, _, cx| screen.look_beside(None, cx)))
        .children(failed)
        .children(body);
    foot.into_iter()
        .fold(drawer, |drawer, part| drawer.foot(part))
        .into_any_element()
}

fn is_bilingual(file: &Made) -> bool {
    matches!(
        file.kind,
        MadeKind::ResourcePackBilingual | MadeKind::OverridesBilingual
    )
}

fn of_pack(
    screen: &Workbench,
    output: &Output,
    window: &mut Window,
    cx: &mut Context<Workbench>,
) -> Vec<AnyElement> {
    let said = |words: SharedString, cx: &App| {
        let words = text(words).style(Type::BODY).wrap();
        div().mt(px(7.)).child(words.color(cx.colors().fg_2))
    };
    let Some(files) = &output.files else {
        // What went wrong stands there already.
        return match output.problem {
            Some(_) => Vec::new(),
            None => vec![
                said(words::READING_FILES.say(cx), cx)
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(waits("reads-files"))
                    .into_any_element(),
            ],
        };
    };
    if files.is_empty() {
        return vec![said(words::NO_FILES.say(cx), cx).into_any_element()];
    }
    let of = |wanted: &[MadeKind]| -> Vec<&Made> {
        let files = files.iter();
        files.filter(|file| wanted.contains(&file.kind)).collect()
    };
    let with_mod = of(&[MadeKind::Mangchi]);
    let without = of(&[MadeKind::ResourcePack, MadeKind::Overrides]);
    let record = of(&[MadeKind::MoruLock]);
    let short = is_short(window);
    let always = with_mod.len() + without.len();
    let mut all = vec![said(words::always_together(always, cx), cx).into_any_element()];
    let parts = [
        (words::WITH_MOD, with_mod),
        (
            match without.len() {
                1 => words::WITHOUT_MOD_ONE,
                _ => words::WITHOUT_MOD,
            },
            without,
        ),
    ];
    for (word, files) in parts {
        if files.is_empty() {
            continue;
        }
        let title = text(word.say(cx)).style(Type::of(15., 640, 22.)).wrap();
        let title = title.color(cx.colors().fg);
        let above = if short { 9. } else { 17. };
        all.push(
            div()
                .mt(px(above))
                .mb(px(4.))
                .child(title)
                .into_any_element(),
        );
        all.extend(
            files
                .iter()
                .map(|file| row(file, short, cx).into_any_element()),
        );
    }
    // It is for the next version, and not for the game.
    let (above, within) = if short { (6., 8.) } else { (10., 13.) };
    all.extend(record.iter().map(|file| {
        row(file, short, cx)
            .mt(px(above))
            .pt(px(within))
            .border_t_1()
            .border_color(cx.colors().line)
            .into_any_element()
    }));
    let both = files.iter().filter(|file| is_bilingual(file));
    let both: Vec<_> = both.map(|file| &*file.name).collect();
    let has_pack = files.iter().any(|file| file.kind == MadeKind::ResourcePack);
    let mut options = Vec::new();
    if !both.is_empty() {
        options.push(option(
            ("bilingual", words::BILINGUAL.say(cx), Some(both.join(", "))),
            screen.extras.bilingual,
            (true, !has_pack),
            |extras| extras.bilingual = !extras.bilingual,
            window,
            cx,
        ));
    }
    if has_pack {
        options.push(option(
            ("per-mod", words::PER_MOD.say(cx), None),
            screen.extras.per_mod,
            (options.is_empty(), true),
            |extras| extras.per_mod = !extras.per_mod,
            window,
            cx,
        ));
    }
    if !options.is_empty() {
        let options = plate(cx)
            .border_color(cx.colors().line)
            .mt(px(if short { 10. } else { 16. }))
            .children(options);
        all.push(options.into_any_element());
    }
    all
}

/// What one of the files is, and its name.
fn row(file: &Made, short: bool, cx: &App) -> Div {
    let p = cx.colors();
    let what = text(words::made(file.kind).say(cx)).style(Type::of(14., 490, 22.));
    let name = text(file.name.clone())
        .style(Type::of(13., 400, 18.))
        .mono();
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(10.))
        .py(px(if short { 3. } else { 6. }))
        .child(div().flex_none().child(what.color(p.fg_2)))
        .child(div().min_w_0().child(name.wrap().end().color(p.fg_muted)))
}

/// Something that comes with them if somebody wants that. All of its line turns it.
fn option(
    (id, name, files): (&'static str, SharedString, Option<String>),
    on: bool,
    (is_first, is_last): (bool, bool),
    turn: fn(&mut Extras),
    window: &mut Window,
    cx: &mut Context<Workbench>,
) -> AnyElement {
    let touch = Touch::on(id, window, cx);
    let turn = cx.listener(move |screen: &mut Workbench, _: &ClickEvent, _, cx| {
        turn(&mut screen.extras);
        cx.notify();
    });
    let (sides, ends) = if is_short(window) {
        (10., 7.)
    } else {
        (14., 14.)
    };
    let p = cx.colors();
    let files = files.map(|files| {
        let files = text(files).style(Type::of(13., 400, 18.)).mono();
        div().mt(px(3.)).child(files.wrap().color(p.fg_muted))
    });
    let label = text(name.clone()).style(Type::of(15., 600, 22.)).wrap();
    let on = if on { Toggled::True } else { Toggled::False };
    pressable(id, name.clone(), &touch, cx)
        .role(Role::CheckBox)
        .aria_toggled(on)
        .relative()
        .flex()
        .items_center()
        .gap(px(10.))
        .px(px(sides))
        .py(px(ends))
        .when(!is_first, |row| row.border_t_1().border_color(p.line))
        .when(is_first, |row| row.rounded_t(px(9.)))
        .when(is_last, |row| row.rounded_b(px(9.)))
        .bg(touch.shade(clear(), p.surface_2))
        .child(checkbox("box", name, on == Toggled::True).bold().still())
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(label.color(p.fg))
                .children(files),
        )
        .children(touch.ring_inside(9., cx))
        .on_click(turn)
        .into_any_element()
}

fn foot(screen: &Workbench, output: &Output, cx: &mut Context<Workbench>) -> Vec<AnyElement> {
    let files = output.files.as_deref().unwrap_or_default();
    let has_pack = files.iter().any(|file| file.kind == MadeKind::ResourcePack);
    let extras = screen.extras;
    let act = Act::SaveFiles {
        bilingual: extras.bilingual,
        per_mod: extras.per_mod && has_pack,
    };
    let word = match (output.saving, output.held) {
        (true, _) => words::SAVING_FILES,
        (_, true) => words::HELD,
        _ => words::SAVE_FILES,
    };
    let close = button("close-export", common::CLOSE.say(cx))
        .ghost()
        .tall(42.)
        .on_click(cx.listener(|screen, _, _, cx| screen.look_beside(None, cx)));
    let save = button("save", word.say(cx))
        .primary()
        .tall(42.)
        .icon(Icon::Folder)
        .busy(output.saving)
        .disabled(files.is_empty() || output.held && !output.saving)
        .on_click(cx.listener(move |screen, _, _, cx| screen.act(act.clone(), cx)));
    vec![close.into_any_element(), save.into_any_element()]
}

impl Workbench {
    pub(crate) fn open_export(&mut self, cx: &mut Context<Self>) {
        self.extras = Extras::default();
        self.act(Act::ListFiles, cx);
        self.look_beside(Some(Beside::Export), cx);
    }

    /// The files are where somebody wanted them.
    pub(crate) fn close_export(&mut self) {
        if self.beside == Some(Beside::Export) {
            self.beside = None;
        }
    }
}
