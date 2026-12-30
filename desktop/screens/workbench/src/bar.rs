//! What every stage begins with: the way back, and the modpack or the map it is about.

use gpui::{App, Context, Styled, Window, px};
use moru_frame::words::language;
use moru_ui::{Button, Crumb, Icon, button, crumb, is_short, picture};

use crate::{
    Workbench,
    data::{Form, Pack},
    figures,
    parts::emblem,
    words,
};

/// The first line in the column of a stage. What can be changed about it there comes [`Crumb::beside`] it.
pub fn line(pack: &Pack, window: &Window, cx: &mut Context<Workbench>) -> Crumb {
    let line = crumb("back", pack.name.clone())
        .on_click(cx.listener(|screen, _, window, cx| screen.back(window, cx)));
    if !pack.map {
        // A file that isn't a pack yet has none.
        let line = match pack.missing_mods.is_some() && pack.icon.is_none() {
            true => line,
            false => line.mark(emblem(pack, 28., cx)),
        };
        return match &pack.version {
            Some(version) => line.note(version.clone()),
            None => line,
        };
    }
    let line = line.note(about_map(pack, cx));
    // A map has a picture of its own or none.
    let Some(icon) = &pack.icon else { return line };
    let size = if is_short(window) { 48. } else { 64. };
    let icon = picture(icon.clone()).pixelated().round(6.).size(px(size));
    line.tall(size).mark(icon)
}

/// 「1.20.1 / Fabric / 월드 폴더 4.0GB」
fn about_map(pack: &Pack, cx: &App) -> String {
    let size = pack.thing.and_then(|thing| {
        let size = figures::bytes(thing.bytes?, language(cx));
        Some(match thing.form {
            Form::Folder => words::fill(words::WORLD_FOLDER, &[("size", &size)], cx),
            Form::Zip => words::fill(words::ZIP, &[("size", &size)], cx),
            Form::Pack => size.into(),
        })
    });
    let is_alone = pack.thing.is_some_and(|thing| thing.form == Form::Pack);
    let known = [&pack.minecraft, &pack.loader].into_iter().flatten();
    let known = known.filter(|_| !is_alone).chain(&size);
    known.map(|part| &**part).collect::<Vec<_>>().join(" / ")
}

/// 「영어 → 한국어」, for the end of that line.
pub fn languages(source: &str, target: &str, cx: &Context<Workbench>) -> Button {
    let pair = words::from_into(source, target, cx);
    let name = format!("{}: {pair}", words::OPTIONS.say(cx));
    button("languages", pair)
        .link()
        .after(Icon::Sliders)
        .named(name)
}
