//! The lines of the sample, and what is done to them.

use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

use gpui::SharedString;
use serde::Deserialize;

use crate::{
    data::{
        Act, Asked, Cost, Fault, Fix, Letters, Payer, PayerKind, Shown,
        look::{Found, Look, Shape},
        review::{
            Batch, Change, Draft, File, Font, Picture, Refused, Review, Row, RowId, RowStatus,
            Scene, Term, Tool,
        },
    },
    review::text::{marks, tokens},
};

#[derive(Deserialize)]
struct Set {
    rows: Vec<Row>,
    files: HashMap<SharedString, File>,
    scenes: Vec<Scene>,
    #[serde(default)]
    fonts: Vec<Font>,
    terms: Vec<Term>,
}

#[derive(Deserialize)]
struct Sets {
    sets: HashMap<String, Set>,
    batches: Vec<Batch>,
}

#[derive(Deserialize)]
struct LookOf {
    id: RowId,
    look: Option<Found>,
}

#[derive(Deserialize)]
struct Looks {
    rows: Vec<LookOf>,
    /// One of each kind there is.
    #[cfg(feature = "shots")]
    all: Vec<Found>,
}

/// One look of each kind.
#[cfg(feature = "shots")]
pub fn all_looks() -> Vec<Arc<Found>> {
    let looks: Looks = serde_json::from_str(include_str!("../../fixtures/looks.json"))
        .expect("the sample data fits");
    looks.all.into_iter().map(Arc::new).collect()
}

/// What a change took the place of: which row, and how that was.
type Before = Vec<(usize, Row)>;

pub struct Lines {
    review: Arc<Review>,
    past: HashMap<u64, Before>,
    looks: HashMap<RowId, Arc<Found>>,
    /// Looks and pictures come once somebody asks for them.
    asked: HashSet<SharedString>,
}

const BLADES: &str = "mods/simplyblades.jar!/assets/simplyblades/lang/en_us.json";

/// A sign whose fonts have none of the letters of its translation.
fn with_boxes(found: &Found, fonts: &[&SharedString]) -> Found {
    let mut found = found.clone();
    for place in &mut found.places {
        let Some(Shape::Sign { lines, width, .. }) = &mut place.after else {
            continue;
        };
        for line in lines {
            for piece in &mut line.pieces {
                if piece
                    .font
                    .as_ref()
                    .is_some_and(|font| fonts.contains(&font))
                {
                    let wide = 6. * piece.text.chars().count() as f32;
                    piece.missing = piece.text.clone();
                    (piece.x, piece.width) = (Some((*width - wide) / 2.), Some(wide));
                    line.width = Some(wide);
                }
            }
        }
    }
    found
}

impl Lines {
    /// One of the sets of lines the design shows.
    pub fn of(name: &str) -> Self {
        let sets: Sets = serde_json::from_str(include_str!("../../fixtures/review.json"))
            .expect("the sample data fits");
        let Sets { mut sets, batches } = sets;
        let mut set = sets.remove(name).expect("there are such lines");
        if name == "pack" {
            let at = set.rows.iter().position(|row| *row.id.file == *BLADES);
            let at = at.map_or(set.rows.len(), |at| at + 1);
            set.rows.splice(at..at, (0..160).map(blade));
        }
        let looks: Looks = serde_json::from_str(include_str!("../../fixtures/looks.json"))
            .expect("the sample data fits");
        Self {
            review: Arc::new(Review {
                reading: 1,
                revision: 0,
                rows: set.rows.into(),
                files: Arc::new(set.files),
                scenes: set.scenes.into(),
                fonts: set.fonts.into(),
                map_waits: None,
                looks: 0,
                batches,
                terms: set.terms.into(),
                languages: ("en_us".into(), "ko_kr".into()),
                model: Some("GPT-5.5".into()),
                busy: None,
                problem: None,
                draft: None,
                refused: None,
                retranslating: None,
                price: None,
                receipt: None,
            }),
            past: HashMap::new(),
            looks: looks
                .rows
                .into_iter()
                .filter_map(|of| Some((of.id, Arc::new(of.look?))))
                .collect(),
            asked: HashSet::new(),
        }
    }

    /// As many lines as a large pack has, of several kinds and lengths.
    pub fn many(count: usize) -> Self {
        let mut lines = Self::of("pack");
        let review = lines.now();
        review.files = Arc::new(HashMap::new());
        review.rows = (0..count).map(any).collect();
        review.batches = Vec::new();
        lines
    }

    pub fn review(&self) -> Arc<Review> {
        self.review.clone()
    }

    pub fn now(&mut self) -> &mut Review {
        Arc::make_mut(&mut self.review)
    }

    pub fn look(&self, row: &RowId, letters: Letters) -> Look {
        let key = row.key.as_ref();
        let is_here = self.asked.contains(&row.key) && self.review.map_waits.is_none();
        if !is_here || key == "state.loading" {
            return Look::Loading;
        }
        if key == "state.world-open" {
            return Look::Failed("world-open: session.lock is held by Minecraft".into());
        }
        let fonts = self.review.fonts.iter();
        let boxed = fonts.filter(|font| !font.filled && letters == Letters::Maps);
        let boxed: Vec<_> = boxed.map(|font| &font.id).collect();
        match self.looks.get(row) {
            Some(found) => Look::Ready {
                found: match boxed.is_empty() {
                    true => found.clone(),
                    false => Arc::new(with_boxes(found, &boxed)),
                },
                refreshing: false,
            },
            None => Look::Gone,
        }
    }

    pub fn picture(&self, picture: &str) -> Picture {
        if !self.asked.contains(picture) || picture == "pic-loading" {
            return Picture::Loading;
        }
        let failed = |why: &'static str| Picture::Failed(why.into());
        let (name, width, height) = match picture {
            "pic-gone" => return failed("picture-gone: The map has no such picture any more."),
            "pic-error" => {
                return failed("world-open: /saves/Eldoria/session.lock: permission denied");
            }
            "pic-busy" => return Picture::Waits,
            "pic-plaque" | "pic-untranslated" => ("plaque", 128., 128.),
            "pack-menu" => ("menu", 960., 360.),
            _ => ("banner", 256., 128.),
        };
        let left = match picture {
            "pic-left" => vec![(
                "pic-left.1_text".into(),
                "the letters of this text were not found in its picture".into(),
            )],
            _ => Vec::new(),
        };
        let after = (picture != "pic-untranslated").then(|| format!("workbench/{name}-after.png"));
        Picture::Ready {
            shown: Arc::new(Shown {
                width,
                height,
                before: format!("workbench/{name}-before.png").into(),
                after: after.map(Into::into),
                coarse: name != "menu",
                left,
            }),
            redrawing: false,
            problem: None,
        }
    }

    pub fn act(&mut self, act: Act) -> Option<SharedString> {
        match act {
            Act::Save(rows) => {
                self.now().refused = None;
                let changes: Vec<_> = rows
                    .into_iter()
                    .filter_map(|row| self.changed(row))
                    .collect();
                match changes.iter().find(|change| change.is_blocked()) {
                    Some(change) => {
                        self.now().refused = Some(Refused {
                            id: change.id.clone(),
                            messages: change.issues.iter().map(|(why, _)| why.clone()).collect(),
                        })
                    }
                    None => self.commit(changes),
                }
            }
            Act::Prepare(tool) => self.prepare(tool),
            Act::Apply(rows) => {
                let draft = self.now().draft.take();
                let taken = draft.iter().flat_map(|draft| &draft.changes);
                let taken = taken.filter(|change| rows.contains(&change.id));
                self.commit(taken.cloned().collect())
            }
            Act::DropDraft => self.now().draft = None,
            Act::UndoBatch(id) => self.undo(id),
            Act::AskPrice(rows) => {
                let cost = Cost {
                    payer: Payer {
                        kind: PayerKind::Plan,
                        provider: "ChatGPT".into(),
                        account: None,
                    },
                    usd: None,
                    cap: None,
                    share: None,
                    unpriced: None,
                };
                let asked = Asked {
                    cost: Some(cost),
                    problem: None,
                };
                self.now().price = Some((rows, asked))
            }
            Act::ReadAgain => {
                let review = self.now();
                review.draft = None;
                review.revision += 1
            }
            Act::Look(row, ..) => {
                self.asked.insert(row.key);
            }
            Act::FillFont(id, on) => {
                let review = self.now();
                let mut fonts = review.fonts.to_vec();
                for font in fonts.iter_mut().filter(|font| font.id == id) {
                    font.filled = on;
                }
                review.fonts = fonts.into();
                review.looks += 1;
            }
            Act::Picture(picture) => {
                self.asked.insert(picture);
            }
            _ => {}
        }
        None
    }

    /// What saving these words would do, and what speaks against it.
    fn changed(&self, (id, words): (RowId, SharedString)) -> Option<Change> {
        let row = self.review.rows.iter().find(|row| row.id == id)?;
        let missing = tokens(&row.source).into_iter().filter_map(|(token, literal)| {
            let times = |text: &str| {
                let marks = marks(text).into_iter();
                marks.filter(|mark| text[mark.clone()] == *literal).count()
            };
            let missing = times(&row.source).checked_sub(times(&words)).filter(|n| *n > 0)?;
            let why = format!(
                "placeholder {token} dropped ({missing}x); it must appear exactly as in the source"
            );
            Some((why.into(), true))
        });
        Some(Change {
            before: row.text.clone(),
            issues: missing.collect(),
            after: words,
            id,
        })
    }

    fn prepare(&mut self, tool: Tool) {
        let within = |rows: &Option<Vec<RowId>>, row: &Row| {
            rows.as_ref().is_none_or(|rows| rows.contains(&row.id))
        };
        let swap = |rows: &Option<Vec<RowId>>, find: &str, with: &str| {
            let rows = self.review.rows.iter().filter(|row| within(rows, row));
            rows.filter_map(|row| {
                let text = row.text.as_ref().filter(|text| text.contains(find))?;
                Some((row.id.clone(), text.replace(find, with).into()))
            })
            .collect::<Vec<_>>()
        };
        let edits = match &tool {
            Tool::Replace { find, with, rows } => swap(rows, find, with),
            Tool::Term { term, find, rows } => swap(rows, find, &term.target),
            Tool::Edit(edits) => edits.clone(),
            Tool::Retranslate(rows) => rows
                .iter()
                .filter_map(|id| {
                    let row = self.review.rows.iter().find(|row| row.id == *id)?;
                    let words = match row.source.as_ref() {
                        "Bring the Ember Core to %s to awaken the Pale Blade." => {
                            "창백한 검을 깨우려면 잔불 코어를 %s에게 가져가세요.".into()
                        }
                        "Watcher Claymore" => "감시자의 클레이모어".into(),
                        _ => row.text.clone().unwrap_or_else(|| row.source.clone()),
                    };
                    Some((id.clone(), words))
                })
                .collect(),
        };
        let changes: Vec<_> = edits
            .into_iter()
            .filter_map(|edit| self.changed(edit))
            .collect();
        let mut draft = Draft {
            changes,
            ..Draft::default()
        };
        // What was already prepared stays, unless the same line has a newer change.
        if let Some(before) = self.now().draft.take() {
            let known: HashSet<_> = draft
                .changes
                .iter()
                .map(|change| change.id.clone())
                .collect();
            let others = before
                .changes
                .iter()
                .filter(|change| !known.contains(&change.id));
            draft.changes.extend(others.cloned());
        }
        self.now().draft = Some(Arc::new(draft))
    }

    fn commit(&mut self, changes: Vec<Change>) {
        if changes.is_empty() {
            return;
        }
        let mut rows = self.review.rows.to_vec();
        let mut before = Before::new();
        for change in changes {
            let Some(ix) = rows.iter().position(|row| row.id == change.id) else {
                continue;
            };
            before.push((ix, rows[ix].clone()));
            let row = &mut rows[ix];
            row.changed |= row.text.as_ref() != Some(&change.after);
            row.text = Some(change.after);
            row.status = RowStatus::Passed;
            row.messages = Vec::new();
            row.reviewed = true;
            row.revision += 1;
        }
        let review = self.now();
        let id = review
            .batches
            .iter()
            .map(|batch| batch.id)
            .max()
            .unwrap_or(0)
            + 1;
        let count = before.len();
        review.batches.push(Batch {
            id,
            rows: count,
            undone: false,
        });
        review.receipt = Some((count, false));
        self.past.insert(id, before);
        self.put(rows)
    }

    fn undo(&mut self, id: u64) {
        let mut rows = self.review.rows.to_vec();
        for (ix, before) in self.past.remove(&id).unwrap_or_default() {
            let revision = rows[ix].revision + 1;
            rows[ix] = Row { revision, ..before };
        }
        let review = self.now();
        if let Some(batch) = review.batches.iter_mut().find(|batch| batch.id == id) {
            batch.undone = true;
            review.receipt = Some((batch.rows, true));
        }
        self.put(rows)
    }

    fn put(&mut self, rows: Vec<Row>) {
        let review = self.now();
        review.rows = rows.into();
        review.revision += 1;
        review.price = None;
    }
}

fn line(file: &str, key: String, source: String, text: String) -> Row {
    Row {
        id: RowId {
            file: file.to_owned().into(),
            key: key.into(),
        },
        source: source.into(),
        text: Some(text.into()),
        status: RowStatus::Passed,
        messages: Vec::new(),
        revision: 0,
        reviewed: true,
        changed: false,
        corrected: None,
        drawn: false,
    }
}

/// One of many swords, some of which are called something else elsewhere.
fn blade(ix: usize) -> Row {
    let mut row = line(
        BLADES,
        format!("item.simplyblades.blade_{}", ix + 20),
        format!("Forged Relic Blade #{}", ix + 1),
        format!("벼려낸 유물 검 #{}", ix + 1),
    );
    if ix.is_multiple_of(17) {
        row.status = RowStatus::Warning;
        row.messages = vec!["Translated another way elsewhere: '유물 검'".into()];
        row.reviewed = false;
    }
    row
}

/// A line of a large pack.
fn any(ix: usize) -> Row {
    const THINGS: [(&str, &str); 7] = [
        ("Copper Ingot", "구리 주괴"),
        ("Reinforced Drill", "강화 드릴"),
        ("Ancient Rune", "고대 룬"),
        ("Glowing Lantern", "빛나는 랜턴"),
        ("Frozen Heart", "얼어붙은 심장"),
        ("Clockwork Golem", "태엽 골렘"),
        ("Verdant Seed", "신록의 씨앗"),
    ];
    const SAYS: [(&str, &str); 4] = [
        ("{}", "{}"),
        ("Craft a {} to go on.", "계속하려면 {}을 만드세요."),
        (
            "§6{}§r: right click with it to open the gate that %s left behind, and don't forget to bring food.",
            "§6{}§r: %s이 남긴 문을 열려면 들고 우클릭하고, 먹을 것도 잊지 말고 챙기세요.",
        ),
        ("Better Tools: {}", "더 나은 도구: {}"),
    ];
    let file = ix / 480;
    let (name, translated) = THINGS[ix % THINGS.len()];
    let (source, text) = SAYS[ix % SAYS.len()];
    let text = match ix % 24 {
        3 => "베터 툴즈: {}",
        _ => text,
    };
    let mut row = line(
        &format!("mods/example_{file}.jar!/assets/example_{file}/lang/en_us.json"),
        format!("item.example_{file}.thing_{ix}"),
        source.replace("{}", &format!("{name} {ix}")),
        text.replace("{}", &format!("{translated} {ix}")),
    );
    match ix % 90 {
        7 => {
            row.status = RowStatus::Warning;
            row.reviewed = false;
            row.messages = vec!["Much shorter than its source: something is left out".into()];
        }
        31 => {
            row.status = RowStatus::Failed;
            row.reviewed = false;
            row.messages = vec!["no usable model answer".into()];
        }
        50 => {
            row.corrected = Some(Fix {
                before: Some(format!("{name} {ix}").into()),
                fault: Fault::Translation,
                reason: Some("번역하지 않은 이름이에요".into()),
            })
        }
        _ => {}
    }
    row
}
