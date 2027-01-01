//! What a pack's page shows of its count, and the lines of the mod that is open there.

use std::{cmp::Reverse, collections::BTreeSet, path::Path, sync::Arc};

use gpui::{App, Context, Entity, SharedString};
use moru_frame::Desk;
use moru_launcher::{
    Error, Languages, Lines as Count, Purpose, Speaker, Speech, Stands, Stays, What, Whose, Wording,
};
use moru_rate::data::{
    self, Act, Kind, Line, Lines, Now, Of, Part, Pictures, Price, Rate, Source, UnderWay,
};

use super::Unfolded;
use crate::{Ask, Changed, Engine, Shows, connect, pack::language_name};

/// The kinds in the order they are shown in.
const KINDS: [Purpose; 6] = [
    Purpose::Things,
    Purpose::Menus,
    Purpose::Books,
    Purpose::Quests,
    Purpose::Scripts,
    Purpose::Code,
];

pub fn rate(engine: &Entity<Engine>, cx: &mut App) -> Entity<Desk<dyn Source>> {
    let of = &[Changed::Packs, Changed::Page, Changed::Translating];
    connect::<dyn Source, _>(engine, cx, of, shown, |shows, ask| {
        Box::new(Screen { shows, ask })
    })
}

struct Screen {
    shows: Shows<Shown>,
    ask: Ask,
}

#[derive(PartialEq)]
struct Shown {
    /// By the ids of their packs.
    packs: Vec<(String, Known)>,
    open: Option<(String, Of, Lines)>,
    price: Option<(String, BTreeSet<Of>, Price)>,
}

#[derive(Clone, PartialEq)]
struct Known {
    rate: Arc<Rate>,
    now: Now,
    pictures: Pictures,
}

fn shown(engine: &Engine, cx: &App) -> Shown {
    let (_, into) = engine.usual_languages(cx);
    let known = engine.rates.known.iter();
    let known = known.filter_map(|(id, known)| {
        let known = Known {
            rate: known.rate.clone()?,
            now: now(engine, id, &into),
            pictures: engine.pictures_read(id, &into),
        };
        Some((id.clone(), known))
    });
    let mut packs: Vec<_> = known.collect();
    packs.sort_unstable_by(|(a, _), (b, _)| a.cmp(b));
    let open = engine.rates.open.as_ref();
    Shown {
        packs,
        open: open.map(|open| (open.pack.clone(), open.of.clone(), open.lines.clone())),
        price: engine.price_of_picked(),
    }
}

/// What happens to the lines of a pack.
fn now(engine: &Engine, id: &str, into: &str) -> Now {
    if engine.unfinished(id).is_some() {
        let by_mod = engine.shows_by_mod(id);
        return Now::Translating(UnderWay {
            by_mod: by_mod.then(|| engine.when_seen(id, into, true)),
            recounts: engine.is_counting(id),
        });
    }
    match engine.counts_again(id) || engine.changes_files(id) {
        true => Now::Changing,
        false if !engine.takes_parts(id) => Now::Whole,
        false => Now::Nothing,
    }
}

impl Screen {
    fn of(&self, pack: &str) -> Option<Known> {
        let shown = self.shows.now();
        let there = shown.packs.iter().find(|(id, _)| id == pack);
        there.map(|(_, known)| known.clone())
    }
}

impl Source for Screen {
    fn rate(&self, pack: &str) -> Option<Arc<Rate>> {
        self.of(pack).map(|known| known.rate)
    }

    fn lines(&self, pack: &str, of: &Of) -> Lines {
        let shown = self.shows.now();
        let open = shown.open.as_ref();
        let open = open.filter(|(id, open, _)| id == pack && open == of);
        open.map_or_else(Lines::default, |(.., lines)| lines.clone())
    }

    fn now(&self, pack: &str) -> Now {
        self.of(pack).map_or_else(Now::default, |known| known.now)
    }

    fn pictures(&self, pack: &str) -> Pictures {
        let known = self.of(pack);
        known.map_or_else(Pictures::default, |known| known.pictures)
    }

    fn price(&self, pack: &str, of: &BTreeSet<Of>) -> Price {
        let shown = self.shows.now();
        let price = shown.price.as_ref();
        let price = price.filter(|(id, picked, _)| id == pack && picked == of);
        price.map_or_else(Price::default, |(.., price)| price.clone())
    }

    fn act(&mut self, pack: &str, act: Act) -> Option<SharedString> {
        let pack = pack.to_owned();
        self.ask.of(move |engine, cx| match act {
            Act::Open(of) => engine.unfold(pack, of, cx),
            Act::Price(parts) => engine.price_parts(&pack, parts, cx),
            Act::Translate(parts) => engine.translate_parts(&pack, parts, cx),
            Act::TranslateKind(kind) => engine.translate_kind(&pack, kind, cx),
            Act::PutMangchi => engine.answer_offer(pack, true, cx),
        });
        None
    }
}

/// What the page says of a count. `runs_mangchi`: it could be put into the pack.
pub(super) fn shown_of(speech: &Speech, languages: &Languages, runs_mangchi: bool) -> Rate {
    let hidden = speech.stays.get(&Stays::NeedsMangchi);
    let kinds = KINDS.iter().filter_map(|purpose| kind(*purpose, speech));
    let mut parts: Vec<Part> = speech.speakers.iter().filter_map(part).collect();
    parts.sort_by_key(|part| Reverse(part.count.left()));
    Rate {
        languages: data::Languages {
            from: language_name(&languages.from),
            to: language_name(&languages.to),
        },
        kinds: kinds.collect(),
        needs_mangchi: hidden
            .filter(|_| runs_mangchi)
            .map_or(0, |lines| *lines as u32),
        pictures: speech.pictures as u32,
        parts,
    }
}

fn kind(of: Purpose, speech: &Speech) -> Option<Kind> {
    let speakers = speech.speakers.iter();
    let speakers = speakers.filter_map(|speaker| Some((speaker, speaker.lines.get(&of)?)));
    let lines: Count = speakers.clone().map(|(_, lines)| *lines).sum();
    // What has the most of them left stands for the rest.
    let most = speakers.max_by_key(|(_, lines)| lines.left());
    let example = most.and_then(|(speaker, _)| speaker.examples.get(&of));
    (lines.all > 0).then(|| Kind {
        purpose: purpose(of),
        count: count(&lines),
        example: example.map(SharedString::from),
    })
}

fn part(speaker: &Speaker) -> Option<Part> {
    let of = match &speaker.whose {
        Whose::Mod(file) => Of::Mod(file.clone().into()),
        Whose::Pack(file) => Of::Pack(file.clone().into()),
        // Its quests and menus stand among the kinds.
        Whose::Itself => return None,
    };
    let count = count(&speaker.all());
    if count.left() == 0 {
        return None;
    }
    let name = speaker.name.clone().unwrap_or_else(|| {
        let stem = Path::new(of.file().as_ref()).file_stem();
        stem.unwrap_or_default().to_string_lossy().into_owned()
    });
    Some(Part {
        name: name.into(),
        of,
        count,
        example: speaker.examples.values().next().map(SharedString::from),
    })
}

fn count(lines: &Count) -> data::Count {
    data::Count {
        done: lines.there() as u32,
        all: lines.all as u32,
    }
}

fn purpose(purpose: Purpose) -> data::Purpose {
    match purpose {
        Purpose::Things => data::Purpose::Things,
        Purpose::Menus => data::Purpose::Menus,
        Purpose::Books => data::Purpose::Books,
        Purpose::Quests => data::Purpose::Quests,
        Purpose::Scripts => data::Purpose::Scripts,
        Purpose::Code => data::Purpose::Code,
    }
}

fn what(wording: &Wording) -> data::What {
    match What::of(wording.purpose, &wording.key) {
        What::Item => data::What::Item,
        What::Block => data::What::Block,
        What::Creature => data::What::Creature,
        What::Effect => data::What::Effect,
        What::Advancement => data::What::Advancement,
        What::About => data::What::About,
        What::Menu => data::What::Menu,
        What::Book => data::What::Book,
        What::Quest => data::What::Quest,
        What::Script => data::What::Script,
        What::Code => data::What::Code,
        What::Other => data::What::Other,
    }
}

fn line(wording: Wording) -> Line {
    Line {
        what: what(&wording),
        source: wording.source.into(),
        translation: wording.translation.map(SharedString::from),
        stands: match wording.stands {
            Stands::In(_) => data::Stands::There,
            Stands::Free => data::Stands::Offered,
            Stands::Open => data::Stands::Open,
        },
    }
}

impl Engine {
    /// Reads the lines of one of those that speak in a pack.
    fn unfold(&mut self, pack: String, of: Of, cx: &mut Context<Self>) {
        self.rates.open = Some(Unfolded {
            pack,
            of,
            lines: Lines::Looking,
        });
        self.read_unfolded(cx);
        cx.emit(Changed::Page);
    }

    /// They may be others after a count. Those from before stay until then.
    pub(super) fn read_lines_again(&mut self, pack: &str, cx: &mut Context<Self>) {
        let open = self.rates.open.as_ref();
        if open.is_some_and(|open| open.pack == pack) {
            self.read_unfolded(cx);
        }
    }

    fn read_unfolded(&self, cx: &mut Context<Self>) {
        let Some(Unfolded { pack, of, .. }) = &self.rates.open else {
            return;
        };
        let Some((languages, _)) = self.rates.of.clone() else {
            return;
        };
        let (launcher, pack, of) = (self.launcher.clone(), pack.clone(), of.clone());
        let read = async move || {
            let whose = match &of {
                Of::Mod(file) => Whose::Mod(file.to_string()),
                Of::Pack(file) => Whose::Pack(file.to_string()),
            };
            let read = launcher.wording(&pack, &languages, &whose).await;
            (pack, of, read)
        };
        self.work(read, cx, |engine, (pack, of, read), cx| {
            let open = engine.rates.open.as_mut();
            // Another one was unfolded meanwhile.
            let Some(open) = open.filter(|open| open.pack == pack && open.of == of) else {
                return;
            };
            open.lines = match read {
                Ok(lines) => Lines::Here(lines.into_iter().map(line).collect()),
                Err(error) => failed(&pack, &error),
            };
            cx.emit(Changed::Page);
        });
    }
}

fn failed(pack: &str, error: &Error) -> Lines {
    log::warn!("the lines of {pack} can't be read: {error}");
    Lines::Failed
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    #[test]
    fn a_page_tells_of_the_lines_that_only_mangchi_shows_where_it_runs() {
        let speech = Speech {
            stays: BTreeMap::from([(Stays::NeedsMangchi, 675), (Stays::Wordless, 38)]),
            ..Speech::default()
        };
        let languages = Languages {
            from: "en_us".into(),
            to: "ko_kr".into(),
        };
        let told = |runs| shown_of(&speech, &languages, runs).needs_mangchi;
        assert_eq!((told(true), told(false)), (675, 0));
    }
}
