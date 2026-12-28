//! How a line stands in the game, and the pictures with words on them. Both are asked for one at a time, and only once
//! somebody looks at them.

use std::{
    collections::HashMap,
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    io,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use gpui::{Context, SharedString};
use moru_core::world::look::{self as drawn, Lacking, RowLook};
use moru_workbench::data::{
    Letters, Shown,
    look::{
        Align, Body, Button, Entry, Found, Goal, Input, Line, Look, Named, Piece, Place, Refused,
        Shape, Value,
    },
    review::{Font, MapWaits, Picture, RowId},
};
use tokio::sync::mpsc::unbounded_channel;
use translator::Draft;

use super::lines::Lines;
use crate::Engine;

/// Where pictures are laid for the window to load, below the folder with everything in it.
pub(super) const SHOWN: &str = "drawn";

/// How long a job is left alone that something else is done with.
const AGAIN: Duration = Duration::from_secs(1);

/// Whether something else has its turn with the job first, as the translator says it.
pub(super) fn is_busy(why: &str) -> bool {
    why.starts_with("Another operation is still using this job")
}

/// The looks somebody has asked for since the lines were read.
#[derive(Default)]
pub(super) struct Looks {
    all: Arc<HashMap<RowId, Look>>,
    /// Those that are being found out, and what was typed in the meantime.
    asked: HashMap<RowId, Option<Vec<Draft>>>,
}

impl Looks {
    pub(super) fn shown(&self) -> Arc<HashMap<RowId, Look>> {
        self.all.clone()
    }

    /// Says that it is found out. False when it is already: then these words come after.
    fn ask(&mut self, row: &RowId, texts: &[Draft]) -> bool {
        if let Some(next) = self.asked.get_mut(row) {
            *next = Some(texts.to_vec());
            return false;
        }
        self.asked.insert(row.clone(), None);
        let all = Arc::make_mut(&mut self.all);
        match all.get_mut(row) {
            Some(Look::Ready { refreshing, .. }) => *refreshing = true,
            _ => {
                all.insert(row.clone(), Look::Loading);
            }
        }
        true
    }

    /// What is asked for once it may have its turn: what was typed since, or else the same.
    fn after(&mut self, row: &RowId, texts: Vec<Draft>) -> Vec<Draft> {
        let since = self.asked.get_mut(row).and_then(Option::take);
        since.unwrap_or(texts)
    }

    /// What is to be asked for next, if something was typed since.
    fn hear(&mut self, row: &RowId, look: Look) -> Option<Vec<Draft>> {
        let next = self.asked.remove(row).flatten();
        Arc::make_mut(&mut self.all).insert(row.clone(), look);
        next
    }
}

/// What is asked of the map. It is read once for all of it, which takes a while for a big one, and then goes through it one
/// after the other.
#[derive(Default)]
pub(super) struct Map {
    /// The last one goes first: that is where somebody looks now.
    asks: Vec<(RowId, Vec<Draft>, Letters)>,
    wants_fonts: bool,
    is_open: bool,
    /// So many percent of it are read.
    far: Option<u8>,
    /// Something is done with it right now.
    is_busy: bool,
    /// Nobody goes over the lines any more, so it needn't be read to its end.
    left: Arc<AtomicBool>,
}

enum Step {
    Read,
    Look(RowId, Vec<Draft>, Letters),
    /// Nobody waits for those.
    Fonts,
}

impl Map {
    /// What is done with it now, unless something is or there is nothing to do.
    fn next(&mut self) -> Option<Step> {
        if self.is_busy || self.asks.is_empty() && !self.wants_fonts {
            return None;
        }
        self.is_busy = true;
        if !self.is_open {
            return Some(Step::Read);
        }
        let look = self.asks.pop();
        Some(match look {
            Some((row, texts, letters)) => Step::Look(row, texts, letters),
            None => {
                self.wants_fonts = false;
                Step::Fonts
            }
        })
    }

    fn is_read(&self) -> bool {
        self.is_busy && !self.is_open
    }
}

impl Drop for Map {
    fn drop(&mut self) {
        self.left.store(true, Ordering::Relaxed)
    }
}

/// The pictures somebody has looked at since the lines were read.
#[derive(Default)]
pub(super) struct Pictures {
    all: Arc<HashMap<SharedString, Picture>>,
    /// Those that are being drawn, and whether they have to be once more.
    asked: HashMap<SharedString, bool>,
}

impl Pictures {
    pub(super) fn shown(&self) -> Arc<HashMap<SharedString, Picture>> {
        self.all.clone()
    }

    fn ask(&mut self, name: &SharedString) -> bool {
        if let Some(again) = self.asked.get_mut(name) {
            *again = true;
            return false;
        }
        self.asked.insert(name.clone(), false);
        let all = Arc::make_mut(&mut self.all);
        match all.get_mut(name) {
            Some(Picture::Ready { redrawing, .. }) => *redrawing = true,
            _ => {
                all.insert(name.clone(), Picture::Loading);
            }
        }
        true
    }

    /// It has to wait for its turn, and stays asked for.
    fn wait(&mut self, name: &SharedString) {
        let all = Arc::make_mut(&mut self.all);
        if !matches!(all.get(name), Some(Picture::Ready { .. })) {
            all.insert(name.clone(), Picture::Waits);
        }
    }

    /// Whether it has to be drawn once more.
    fn hear(&mut self, name: &SharedString, drawn: Result<Shown, String>) -> bool {
        let again = self.asked.remove(name).unwrap_or_default();
        let all = Arc::make_mut(&mut self.all);
        let picture = match (drawn, all.remove(name)) {
            (Ok(shown), _) => Picture::Ready {
                shown: Arc::new(shown),
                redrawing: false,
                problem: None,
            },
            // The one from before is better than none.
            (Err(error), Some(Picture::Ready { shown, .. })) => Picture::Ready {
                shown,
                redrawing: false,
                problem: Some(error.into()),
            },
            (Err(error), _) => Picture::Failed(error.into()),
        };
        all.insert(name.clone(), picture);
        again
    }
}

impl Engine {
    /// `texts` are lines as they are being typed.
    pub(super) fn look_at_line(
        &mut self,
        id: &str,
        row: RowId,
        texts: Vec<Draft>,
        letters: Letters,
        cx: &mut Context<Self>,
    ) {
        let Some(lines) = self.lines(id) else { return };
        if lines.looks_in(letters).ask(&row, &texts) {
            lines.map.asks.push((row, texts, letters));
            self.go_through_map(id, cx);
        }
    }

    /// Asks which fonts of the map lack letters of the translation as it is now. Most maps bring none.
    pub(super) fn ask_fonts(&mut self, id: &str, cx: &mut Context<Self>) {
        let is_map = self.translating.job(id).is_some_and(|job| job.is_map);
        let Some(lines) = self.lines(id).filter(|_| is_map) else {
            return;
        };
        lines.map.wants_fonts = true;
        self.go_through_map(id, cx);
    }

    fn go_through_map(&mut self, id: &str, cx: &mut Context<Self>) {
        match self.lines(id).and_then(|lines| lines.map.next()) {
            Some(Step::Read) => self.read_map(id, cx),
            Some(Step::Look(row, texts, letters)) => self.find_look(id, row, texts, letters, cx),
            Some(Step::Fonts) => self.find_fonts(id, cx),
            None => {}
        }
    }

    fn read_map(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(bench) = self.bench() else { return };
        let Some(lines) = self.lines(id) else { return };
        let (visit, left) = (lines.visit, lines.map.left.clone());
        lines.map.far = None;
        // What is over in a moment needs no words.
        self.soon(id.to_owned(), visit, cx, Self::tell_reading);
        let (tell, mut told) = unbounded_channel();
        let (id, asked, of) = (id.to_owned(), id.to_owned(), id.to_owned());
        cx.spawn(async move |engine, cx| {
            while let Some(percent) = told.recv().await {
                let hear = |engine: &mut Self, cx: &mut Context<Self>| {
                    let Some(lines) = engine.lines_of(&of, visit) else {
                        return;
                    };
                    lines.map.far = Some(percent);
                    if lines.shown.map_waits.is_some() {
                        engine.tell_reading(&of, cx);
                    }
                };
                if engine.update(cx, hear).is_err() {
                    return;
                }
            }
        })
        .detach();
        self.work(
            async move || {
                let is_left = move || left.load(Ordering::Relaxed);
                let tell = move |percent| {
                    tell.send(percent).ok();
                };
                bench.open_map(asked, is_left, tell).await
            },
            cx,
            move |engine, read, cx| {
                let Some(lines) = engine.lines_of(&id, visit) else {
                    return;
                };
                lines.map.is_busy = false;
                match read {
                    Ok(()) => {
                        lines.map.is_open = true;
                        lines.now().map_waits = None;
                    }
                    Err(why) if is_busy(&why) => return engine.wait_for_others(id, visit, cx),
                    Err(error) => {
                        log::warn!("the map of job {id}: {error}");
                        lines.now().map_waits = None;
                        lines.map.wants_fonts = false;
                        for (row, _, letters) in std::mem::take(&mut lines.map.asks) {
                            let look = Look::Failed(error.as_str().into());
                            lines.looks_in(letters).hear(&row, look);
                        }
                    }
                }
                engine.go_through_map(&id, cx);
                engine.show_translating(cx);
            },
        );
    }

    /// Says how far the map is, as long as it is read. Behind other work that is said until something of it is.
    fn tell_reading(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(lines) = self.lines(id).filter(|lines| lines.map.is_read()) else {
            return;
        };
        let far = lines.map.far;
        if far.is_some() || lines.shown.map_waits.is_none() {
            lines.now().map_waits = Some(MapWaits::Reading(far));
            self.stir(cx);
        }
    }

    /// Something else is done with the job first. After that it goes on by itself.
    fn wait_for_others(&mut self, id: String, visit: u64, cx: &mut Context<Self>) {
        if let Some(lines) = self.lines_of(&id, visit) {
            lines.now().map_waits = Some(MapWaits::OtherWork);
        }
        self.show_translating(cx);
        self.soon(id, visit, cx, Self::go_through_map);
    }

    fn find_look(
        &mut self,
        id: &str,
        row: RowId,
        texts: Vec<Draft>,
        letters: Letters,
        cx: &mut Context<Self>,
    ) {
        let Some(bench) = self.bench() else { return };
        let Some(lines) = self.lines(id) else { return };
        let visit = lines.visit;
        // Somebody may have gone on typing before it was its turn.
        let texts = lines.looks_in(letters).after(&row, texts);
        let (id, asked, typed) = (id.to_owned(), id.to_owned(), texts.clone());
        let (file, key) = (row.file.to_string(), row.key.to_string());
        self.work(
            async move || {
                let plain = Some(letters == Letters::Games);
                let look = bench.map_look(asked, file, key, typed, plain).await;
                look.map(found)
            },
            cx,
            move |engine, look, cx| {
                let Some(lines) = engine.lines_of(&id, visit) else {
                    return;
                };
                lines.map.is_busy = false;
                if look.as_ref().is_err_and(|why| is_busy(why)) {
                    lines.map.asks.push((row, texts, letters));
                    return engine.wait_for_others(id, visit, cx);
                }
                // It is another map than the one that was read.
                let is_changed = look.as_ref().is_err_and(|why| why.starts_with("world-"));
                lines.map.is_open &= !is_changed;
                lines.now().map_waits = None;
                let look = look.unwrap_or_else(|error| Look::Failed(error.into()));
                if let Some(texts) = lines.looks_in(letters).hear(&row, look) {
                    engine.look_at_line(&id, row, texts, letters, cx);
                }
                engine.go_through_map(&id, cx);
                engine.show_translating(cx);
            },
        );
    }

    /// Once more a little later, if somebody still goes through the job's lines then.
    pub(super) fn soon(
        &self,
        id: String,
        visit: u64,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, &str, &mut Context<Self>) + 'static,
    ) {
        cx.spawn(async move |engine, cx| {
            cx.background_executor().timer(AGAIN).await;
            let then = |engine: &mut Self, cx: &mut Context<Self>| {
                if engine.lines_of(&id, visit).is_some() {
                    then(engine, &id, cx);
                }
            };
            engine.update(cx, then).ok();
        })
        .detach();
    }

    fn find_fonts(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(bench) = self.bench() else { return };
        let Some(lines) = self.lines(id) else { return };
        let visit = lines.visit;
        let (id, asked) = (id.to_owned(), id.to_owned());
        self.work(
            async move || bench.map_lacking(asked).await.map(fonts),
            cx,
            move |engine, found, cx| {
                let Some(lines) = engine.lines_of(&id, visit) else {
                    return;
                };
                lines.map.is_busy = false;
                match found {
                    Ok(fonts) if *lines.shown.fonts != *fonts => lines.now().fonts = fonts.into(),
                    Ok(_) => {}
                    Err(why) if is_busy(&why) => {
                        return engine.soon(id, visit, cx, Self::ask_fonts);
                    }
                    Err(error) => log::warn!("the fonts of job {id}: {error}"),
                }
                engine.go_through_map(&id, cx);
                engine.show_translating(cx);
            },
        );
    }

    /// Lets go of the map, which takes a lot of memory, once nobody goes over its lines.
    pub(super) fn close_map(&self, id: &str, cx: &mut Context<Self>) {
        let is_map = self.translating.job(id).is_some_and(|job| job.is_map);
        let Some(bench) = self.bench().filter(|_| is_map) else {
            return;
        };
        let id = id.to_owned();
        self.work(
            async move || bench.close_map(id).await,
            cx,
            |_, closed, _| {
                if let Err(error) = closed {
                    log::warn!("a map stays open: {error}");
                }
            },
        );
    }

    /// Has the game's letters stand in for those that a font of the map doesn't have, or not any more. What is seen of its
    /// lines changes with it.
    pub(super) fn fill_font(
        &mut self,
        id: &str,
        font: SharedString,
        on: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(bench) = self.bench() else { return };
        let Some(lines) = self.lines(id) else { return };
        let visit = lines.visit;
        // It is seen at once that the switch was heard.
        let switch = move |lines: &mut Lines, font: &SharedString, on: bool| {
            let mut fonts = lines.shown.fonts.to_vec();
            for known in fonts.iter_mut().filter(|known| known.id == *font) {
                known.filled = on && known.fills;
            }
            let review = lines.now();
            review.fonts = fonts.into();
            review.looks += 1;
        };
        lines.now().problem = None;
        let (id, asked, name) = (id.to_owned(), id.to_owned(), font.to_string());
        self.work(
            async move || bench.keep_map_font(asked, name, !on).await.map(drop),
            cx,
            move |engine, done, cx| {
                let Some(lines) = engine.lines_of(&id, visit) else {
                    return;
                };
                match done {
                    Ok(()) => switch(lines, &font, on),
                    Err(error) => {
                        log::warn!("a font of job {id}: {error}");
                        lines.now().problem = Some(error.into())
                    }
                }
                engine.show_translating(cx);
            },
        );
    }

    pub(super) fn look_at_picture(&mut self, id: &str, name: SharedString, cx: &mut Context<Self>) {
        let Some(lines) = self.lines(id) else { return };
        if lines.pictures.ask(&name) {
            self.draw_picture(id, name, cx);
        }
    }

    fn draw_picture(&mut self, id: &str, name: SharedString, cx: &mut Context<Self>) {
        let Some(bench) = self.bench() else { return };
        let folder = self.launcher.root().join(SHOWN);
        let Some(lines) = self.lines(id) else { return };
        let visit = lines.visit;
        let (id, asked, picture) = (id.to_owned(), id.to_owned(), name.to_string());
        let draw = async move || {
            let drawn = bench.picture(asked, picture).await?;
            put(&folder, drawn).map_err(|error| error.to_string())
        };
        self.work(draw, cx, move |engine, drawn, cx| {
            let Some(lines) = engine.lines_of(&id, visit) else {
                return;
            };
            if drawn.as_ref().is_err_and(|why| is_busy(why)) {
                lines.pictures.wait(&name);
                engine.soon(id, visit, cx, |engine, id, cx| {
                    engine.draw_picture(id, name, cx);
                });
            } else if lines.pictures.hear(&name, drawn) {
                engine.look_at_picture(&id, name, cx);
            }
            engine.show_translating(cx);
        });
    }
}

pub(super) fn lay(folder: &Path, png: &[u8]) -> io::Result<SharedString> {
    fs::create_dir_all(folder)?;
    let mut content = DefaultHasher::new();
    png.hash(&mut content);
    let file = folder.join(format!("{:016x}.png", content.finish()));
    if !file.is_file() {
        let part = file.with_extension("part");
        fs::write(&part, png)?;
        fs::rename(part, &file)?;
    }
    Ok(file.to_string_lossy().into_owned().into())
}

/// Lays a picture down as files, each under what is in it: one that has changed is another file.
pub(super) fn put(folder: &Path, drawn: translator::Picture) -> io::Result<Shown> {
    let lay = |png: &[u8]| lay(folder, png);
    Ok(Shown {
        width: drawn.width as f32,
        height: drawn.height as f32,
        before: lay(&drawn.before)?,
        after: drawn.after.as_deref().map(lay).transpose()?,
        coarse: drawn.coarse,
        left: drawn
            .left
            .into_iter()
            .map(|(key, why)| (key.into(), why.into()))
            .collect(),
    })
}

/// Each font that lacks letters, with the lines that do in the order they have.
fn fonts(lacking: Vec<Lacking>) -> Vec<Font> {
    let mut fonts: Vec<Font> = Vec::new();
    for Lacking {
        row,
        font,
        fills,
        filled,
        ..
    } in lacking
    {
        let row = RowId {
            file: row.file.into(),
            key: row.key.into(),
        };
        match fonts.iter_mut().find(|known| *known.id == *font) {
            Some(known) => known.rows.push(row),
            None => fonts.push(Font {
                id: font.into(),
                rows: vec![row],
                fills,
                filled,
            }),
        }
    }
    fonts
}

fn found(look: RowLook) -> Look {
    if look.places.is_empty() {
        return Look::Gone;
    }
    Look::Ready {
        found: Arc::new(Found {
            places: look.places.into_iter().map(place).collect(),
            count: look.count,
        }),
        refreshing: false,
    }
}

fn place(place: drawn::PlaceLook) -> Place {
    Place {
        dimension: place.dimension.map(Into::into),
        at: place.at,
        file: place.file.map(Into::into),
        line: place.line,
        rows: place
            .rows
            .into_iter()
            .map(|row| RowId {
                file: row.file.into(),
                key: row.key.into(),
            })
            .collect(),
        before: shape(place.before),
        after: place.after.map(shape),
        refused: place
            .refused
            .into_iter()
            .map(|refused| Refused {
                row: refused.row,
                why: refused.why.into(),
            })
            .collect(),
    }
}

fn piece(span: drawn::Span) -> Piece {
    Piece {
        text: span.text.into(),
        color: span.color.into(),
        bold: span.bold,
        italic: span.italic,
        underlined: span.underlined,
        strikethrough: span.strikethrough,
        obfuscated: span.obfuscated,
        font: span.font.map(Into::into),
        x: span.x,
        width: span.width,
        row: span.row,
        value: span.value.map(value),
        missing: span.missing.into(),
        pictures: span.pictures,
    }
}

fn value(value: drawn::Value) -> Value {
    match value.kind {
        drawn::ValueKind::Score => Value::Score,
        drawn::ValueKind::Selector => Value::Selector,
        drawn::ValueKind::Nbt => Value::Nbt,
        drawn::ValueKind::Key => Value::Key,
        drawn::ValueKind::Argument => Value::Argument,
        drawn::ValueKind::Translation => Value::Translation,
        drawn::ValueKind::Object => Value::Object,
    }
}

fn line(line: drawn::Line) -> Line {
    Line {
        pieces: line.spans.into_iter().map(piece).collect(),
        width: line.width,
        cut: line.cut.into_iter().map(piece).collect(),
    }
}

fn lines(lines: Vec<drawn::Line>) -> Vec<Line> {
    lines.into_iter().map(line).collect()
}

fn button(button: drawn::Button) -> Button {
    Button {
        width: button.width as f32,
        label: line(button.label),
    }
}

fn shape(look: drawn::Look) -> Shape {
    match look {
        drawn::Look::Sign {
            wood,
            hanging,
            wall,
            back,
            dye: _,
            glowing,
            outline,
            width,
            line_height,
            lines: of,
        } => Shape::Sign {
            wood: wood.map(Into::into),
            hanging,
            wall,
            back,
            glowing,
            outline: outline.map(Into::into),
            width: width as f32,
            line_height: line_height as f32,
            lines: lines(of),
        },
        drawn::Look::Book {
            signed,
            title,
            author,
            generation,
            page,
            pages,
            width,
            line_height,
            lines: of,
            over,
        } => Shape::Book {
            signed,
            title: title.map(line),
            author: author.map(line),
            generation,
            page,
            pages,
            width: width as f32,
            line_height: line_height as f32,
            lines: lines(of),
            over: lines(over),
        },
        drawn::Look::Item {
            id,
            name,
            lore,
            line_height,
        } => Shape::Item {
            id: id.map(Into::into),
            name: name.map(line),
            lore: lines(lore),
            line_height: line_height as f32,
        },
        drawn::Look::Display {
            width,
            line_height,
            align,
            background,
            opacity,
            shadow,
            see_through: _,
            lines: of,
        } => Shape::Display {
            width: width as f32,
            line_height: line_height as f32,
            align: match align {
                drawn::Align::Left => Align::Left,
                drawn::Align::Center => Align::Center,
                drawn::Align::Right => Align::Right,
            },
            background: background.map(Into::into),
            opacity: opacity.into(),
            shadow,
            lines: lines(of),
        },
        drawn::Look::Name { of, id, line: name } => Shape::Name {
            of: match of {
                drawn::Named::Entity => Named::Entity,
                drawn::Named::Container => Named::Container,
                drawn::Named::Map => Named::Map,
            },
            id: id.map(Into::into),
            line: line(name),
        },
        drawn::Look::Chat {
            width,
            line_height,
            lines: of,
        } => Shape::Chat {
            width: width as f32,
            line_height: line_height as f32,
            lines: lines(of),
        },
        drawn::Look::Title { title, subtitle } => Shape::Title {
            title: title.map(line),
            subtitle: subtitle.map(line),
        },
        drawn::Look::ActionBar { line: said } => Shape::ActionBar { line: line(said) },
        drawn::Look::BossBar {
            line: name,
            color,
            overlay,
        } => Shape::BossBar {
            line: line(name),
            color: color.into(),
            overlay: overlay.into(),
        },
        drawn::Look::Sidebar {
            title,
            entries,
            width,
            line_height,
        } => Shape::Sidebar {
            title: title.map(line),
            entries: entries
                .into_iter()
                .map(|entry| (line(entry.name), entry.score.map(line)))
                .collect(),
            width,
            line_height: line_height as f32,
        },
        drawn::Look::Dialog {
            title,
            body,
            inputs,
            buttons,
            columns,
            exit,
        } => Shape::Dialog {
            title: title.map(line),
            body: body
                .into_iter()
                .map(|part| Body {
                    item: part.item.map(Into::into),
                    width: part.width as f32,
                    lines: lines(part.lines),
                })
                .collect(),
            inputs: inputs
                .into_iter()
                .map(|input| Entry {
                    of: match &*input.of {
                        "boolean" => Input::Boolean,
                        "single_option" => Input::SingleOption,
                        "number_range" => Input::NumberRange,
                        _ => Input::Text,
                    },
                    width: input.width as f32,
                    label: input.label.map(line),
                    options: lines(input.options),
                })
                .collect(),
            buttons: buttons.into_iter().map(button).collect(),
            columns: columns as usize,
            exit: exit.map(button),
        },
        drawn::Look::Advancement {
            frame,
            icon,
            title,
            width,
            description,
            description_width,
        } => Shape::Advancement {
            frame: match &*frame {
                "challenge" => Goal::Challenge,
                "goal" => Goal::Goal,
                _ => Goal::Task,
            },
            icon: icon.map(Into::into),
            title: lines(title),
            description: lines(description),
            width: width as f32,
            description_width: description_width as f32,
        },
        drawn::Look::Tooltip {
            width,
            line_height,
            lines: of,
        } => Shape::Tooltip {
            width: width as f32,
            line_height: line_height as f32,
            lines: lines(of),
        },
        drawn::Look::Text { lines: of } => Shape::Text { lines: lines(of) },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(key: &'static str) -> RowId {
        RowId {
            file: "world".into(),
            key: key.into(),
        }
    }

    fn typed(text: &str) -> Vec<Draft> {
        vec![Draft {
            file: "world".into(),
            key: "sign".into(),
            text: text.into(),
        }]
    }

    #[test]
    fn of_all_that_is_typed_meanwhile_only_the_last_is_asked_for() {
        let (mut looks, sign) = (Looks::default(), row("sign"));
        assert!(looks.ask(&sign, &typed("a")));
        assert!(!looks.ask(&sign, &typed("ab")));
        assert!(!looks.ask(&sign, &typed("abc")));
        assert_eq!(looks.hear(&sign, Look::Gone), Some(typed("abc")));
        assert!(looks.ask(&sign, &typed("abc")));
        assert_eq!(looks.hear(&sign, Look::Gone), None);
    }

    #[test]
    fn a_look_that_waits_for_its_turn_comes_with_what_was_typed_since() {
        let (mut looks, sign) = (Looks::default(), row("sign"));
        looks.ask(&sign, &typed("a"));
        // Nobody asks a second time beside it.
        assert!(!looks.ask(&sign, &typed("ab")));
        assert_eq!(looks.after(&sign, typed("a")), typed("ab"));
        assert_eq!(looks.after(&sign, typed("ab")), typed("ab"));
        assert_eq!(looks.hear(&sign, Look::Gone), None);
        assert!(matches!(looks.shown()[&sign], Look::Gone));
    }

    #[test]
    fn a_map_is_read_once_and_shows_where_somebody_is_before_its_fonts() {
        let mut map = Map::default();
        assert!(map.next().is_none());
        map.wants_fonts = true;
        for key in ["sign", "book"] {
            map.asks.push((row(key), typed(key), Letters::Maps));
        }
        assert!(matches!(map.next(), Some(Step::Read)));
        assert!(map.next().is_none(), "one after the other");
        map.is_open = true;
        let mut next = || {
            map.is_busy = false;
            map.next()
        };
        for key in ["book", "sign"] {
            assert!(matches!(next(), Some(Step::Look(at, ..)) if at == row(key)));
        }
        assert!(matches!(next(), Some(Step::Fonts)));
        assert!(next().is_none());
        let left = map.left.clone();
        drop(map);
        assert!(left.load(Ordering::Relaxed), "nobody waits for it");
    }

    #[test]
    fn a_picture_that_cannot_be_drawn_anew_stays() {
        let (mut pictures, name) = (Pictures::default(), SharedString::from("menu"));
        let shown = Shown {
            width: 1.,
            height: 1.,
            before: "before.png".into(),
            after: None,
            coarse: false,
            left: Vec::new(),
        };
        pictures.ask(&name);
        assert!(!pictures.hear(&name, Ok(shown)));
        pictures.ask(&name);
        pictures.hear(&name, Err("world-open: it is played".into()));
        assert!(matches!(
            &pictures.shown()[&name],
            Picture::Ready {
                problem: Some(_),
                ..
            }
        ));
    }
}
