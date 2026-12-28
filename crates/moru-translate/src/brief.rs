//! What everyone who works on a job agrees on before the first row: what the
//! pack or map is about and who speaks how. The lead model writes it once
//! from a sample, and every translator and reviewer gets the same one.

use std::collections::{HashMap, HashSet};
use std::fmt::Write;
use std::fs;
use std::io;

use indexmap::IndexMap;
use moru_core::entry::{EntryAction, classify_entry};
use moru_core::placeholder;
use moru_core::scene::{SAID_BY, Scene, SceneKind};
use moru_core::world;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::budget::Role;
use crate::caller::Caller;
use crate::job::{JobControl, JobDir, JobError, Pause};
use crate::lane::{
    EventSink, LaneEvent, LaneFile, RequestSample, Stage, TransportPolicy, WorkerFailure,
    WorkerStage, WorkerStatus,
};
use crate::model::TranslationModel;
use crate::prompt::{self, ParseError};
use crate::run::PackFacts;

const BRIEF_FILE: &str = "brief.json";

/// Fewer rows than this explain each other.
const MIN_ROWS: usize = 20;
const ROW_CHARS: usize = 300;
const ROWS_PER_SCENE: usize = 8;
/// Of what somebody says, who may have a hundred lines.
const LINES_PER_SPEAKER: usize = 8;
const SAID_CHARS: usize = 160;
/// Speakers who are heard, as a part of the sample.
const CAST_SHARE: usize = 3;
const MAX_ABOUT_CHARS: usize = 700;
const MAX_LINE_CHARS: usize = 200;
/// The voices of a job, and those of one where many people talk.
const VOICES: usize = 14;
const MANY_VOICES: usize = 26;
const MAX_RULES: usize = 4;
const MAX_WORDS: usize = 16;
/// Ordinary words the lead model is told of, and how many rows have one that
/// comes up all over.
const COMMON_WORDS: usize = 40;
const COMMON_CHARS: usize = 70;
const COMMON_ROWS: usize = 4;
const TRIES: usize = 2;

/// How someone, or a kind of text, sounds in the target language.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Voice {
    /// For the models: in English, or as the lines call a speaker.
    pub who: String,
    pub how: String,
    /// `who` for the person, in the target language; like `tone`, empty when
    /// nobody said.
    #[serde(default)]
    pub name: String,
    /// `how` for the person, in a few words of the target language.
    #[serde(default)]
    pub tone: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Brief {
    /// The setting and the story, in a few sentences.
    pub about: String,
    #[serde(default)]
    pub voices: Vec<Voice>,
    /// What holds everywhere, such as how chapter titles are written.
    #[serde(default)]
    pub rules: Vec<String>,
    /// Ordinary words that come up all over, and the one word for each.
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    pub words: IndexMap<String, String>,
    /// What the pack is, for the person: a sentence in the target language,
    /// empty when nobody wrote one.
    #[serde(default)]
    pub told: String,
}

/// What writing a brief uses besides the job.
pub struct BriefRun<'a> {
    pub files: &'a [LaneFile],
    pub scenes: &'a [Scene],
    /// What the pack says about itself.
    pub pack: Option<&'a PackFacts>,
    /// The lead model.
    pub model: &'a dyn TranslationModel,
    pub control: &'a JobControl,
    pub events: EventSink<'a>,
    pub transport: &'a TransportPolicy,
}

impl Brief {
    /// The job's own; `None` before one is written.
    pub fn load(job: &JobDir) -> Result<Option<Brief>, JobError> {
        let path = job.dir.join(BRIEF_FILE);
        let text = match fs::read(&path) {
            Ok(text) => text,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(JobError::Io(path, error)),
        };
        serde_json::from_slice(&text)
            .map(Some)
            .map_err(|error| JobError::Corrupt(path, error.to_string()))
    }

    pub fn save(&self, job: &JobDir) -> Result<(), JobError> {
        let path = job.dir.join(BRIEF_FILE);
        let text = serde_json::to_vec_pretty(self).expect("a brief serializes");
        crate::job::write_atomic(&path, &text).map_err(|error| JobError::Io(path, error))
    }

    /// The brief as a prompt has it; empty when it says nothing.
    pub fn text(&self) -> String {
        let voices = self
            .voices
            .iter()
            .map(|voice| format!("- {}: {}", voice.who, voice.how));
        let rules = self.rules.iter().map(|rule| format!("- {rule}"));
        let words = self.words.iter().map(|(word, to)| format!("{word}: {to}"));
        let words = words.collect::<Vec<_>>().join(", ");
        let words = (!words.is_empty()).then(|| format!("- One word everywhere for: {words}"));
        std::iter::once(self.about.clone())
            .chain(voices)
            .chain(rules)
            .chain(words)
            .filter(|line| !line.is_empty())
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// What a model answered, held to a size every prompt can carry.
    fn read(answer: &str, most: usize) -> Result<Brief, ParseError> {
        let object = prompt::parse_object(answer)?;
        let line = |value: &Value, most: usize| -> Option<String> {
            let line = clean_line(value.as_str()?, most);
            (!line.is_empty()).then_some(line)
        };
        let items = |name: &str| {
            object
                .get(name)
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
        };
        let brief = Brief {
            about: object
                .get("about")
                .and_then(|about| line(about, MAX_ABOUT_CHARS))
                .unwrap_or_default(),
            voices: items("voices")
                .filter_map(|voice| {
                    let said = |name: &str, most| line(voice.get(name)?, most);
                    Some(Voice {
                        who: said("who", 160)?,
                        how: match (said("level", 80), said("how", MAX_LINE_CHARS)) {
                            (Some(level), Some(how)) => format!("{level}. {how}"),
                            (level, how) => level.or(how)?,
                        },
                        name: said("name", 80).unwrap_or_default(),
                        tone: said("tone", 80).unwrap_or_default(),
                    })
                })
                .take(most)
                .collect(),
            rules: items("rules")
                .filter_map(|rule| line(rule, MAX_LINE_CHARS))
                .take(MAX_RULES)
                .collect(),
            words: object
                .get("words")
                .and_then(Value::as_object)
                .into_iter()
                .flatten()
                .filter_map(|(word, to)| Some((clean_line(word, 40), line(to, 40)?)))
                .take(MAX_WORDS)
                .collect(),
            told: object
                .get("told")
                .and_then(|told| line(told, MAX_LINE_CHARS))
                .unwrap_or_default(),
        };
        if brief.text().is_empty() {
            return Err(ParseError {
                message: "the answer has no brief".to_owned(),
            });
        }
        Ok(brief)
    }
}

/// One line of at most `most` characters, cut behind a word.
fn clean_line(text: &str, most: usize) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    match line.char_indices().nth(most) {
        Some((end, _)) => {
            let cut = line[..end]
                .rsplit_once(' ')
                .map_or(&line[..end], |(cut, _)| cut);
            format!("{cut}…")
        }
        None => line,
    }
}

/// Reads a sample of the job's rows, has the lead model write the brief and
/// keeps it with the job, so a resumed run and a reviewer have the same one.
/// `None` when there is little to know, the model gave none, or the person
/// stopped it: translating goes on without. `Err` when the provider or the
/// budget ended the run.
pub async fn write(job: &JobDir, run: BriefRun<'_>) -> Result<Option<Brief>, Pause> {
    let record = &job.record;
    let Some(sample) = sample(&run, &record.target) else {
        return Ok(None);
    };
    (run.events)(&LaneEvent::Stage {
        stage: Stage::Brief,
        done: 0,
        total: 1,
    });
    let style = prompt::style_directives(
        &record.target,
        record.options.speech_level,
        record.options.term_style,
    );
    let pair = (record.source.as_str(), record.target.as_str());
    let messages = prompt::brief(pair, &style, sample.voices, &sample.text);
    let caller = Caller::new(
        job,
        run.model,
        Role::Terms,
        run.control,
        run.events,
        run.transport,
        1,
    );
    // No other call runs beside it, so its number needs only to differ.
    let started = LaneEvent::BatchStarted {
        request_id: 0,
        file: String::new(),
        key: String::new(),
        entries: sample.rows,
        stage: WorkerStage::Brief,
        samples: sample.first,
    };
    (run.events)(&started);
    let mut brief = None;
    for _ in 0..TRIES {
        match caller.ask(&messages).await {
            Some(Ok(answer)) => {
                brief = Brief::read(&answer, sample.voices).ok();
                if brief.is_some() {
                    break;
                }
            }
            Some(Err(_)) => {}
            None => break,
        }
    }
    let status = match &brief {
        Some(_) => WorkerStatus::Success,
        None if run.control.is_stopping() => WorkerStatus::Cancelled,
        None => WorkerStatus::Error,
    };
    (run.events)(&LaneEvent::BatchFinished {
        request_id: 0,
        status,
        reason: (status == WorkerStatus::Error).then_some(WorkerFailure::Output),
        samples: Vec::new(),
    });
    if let Some(pause) = caller.pause() {
        return Err(pause);
    }
    let Some(brief) = brief else {
        return Ok(None);
    };
    if let Err(error) = brief.save(job) {
        moru_core::warn!("keeping the brief: {error}");
    }
    (run.events)(&LaneEvent::Stage {
        stage: Stage::Brief,
        done: 1,
        total: 1,
    });
    Ok(Some(brief))
}

/// How much of a job with so many `rows` is read for its brief.
pub(crate) fn sample_chars(rows: usize) -> usize {
    (rows * 4).clamp(14_000, 40_000)
}

struct Sample {
    text: String,
    rows: usize,
    /// How many voices the brief may tell apart.
    voices: usize,
    first: Vec<RequestSample>,
}

/// How much of a sample each kind of scene gets: who speaks and what
/// happens is in the first ones, and names tell nothing.
fn share(kind: SceneKind) -> usize {
    match kind {
        SceneKind::Dialogue | SceneKind::World => 6,
        SceneKind::Quest => 5,
        SceneKind::Book => 4,
        SceneKind::Advancement | SceneKind::Tooltip => 2,
        SceneKind::Interface => 1,
        SceneKind::Names => 0,
    }
}

/// Scenes from all over the job, more of those that tell more. `None` when
/// the job has too few rows for it to matter.
fn sample(run: &BriefRun<'_>, target: &str) -> Option<Sample> {
    let files: HashMap<&str, &LaneFile> = run
        .files
        .iter()
        .map(|file| (file.path.as_str(), file))
        .collect();
    let row = |file: &str, key: &str| -> Option<String> {
        let file = files.get(file)?;
        let text = file.source.get(key)?;
        let existing = file.existing.get(key).map(String::as_str);
        (classify_entry(target, key, text, existing) == EntryAction::Translate)
            .then(|| clean_line(&placeholder::outline(text), ROW_CHARS))
    };
    // The signs of a map tell its story, those in the buildings of a pack
    // hardly anything.
    let kind_of = |scene: &Scene| match scene.kind {
        SceneKind::World if !world::is_rows(&scene.rows[0].file) => SceneKind::Interface,
        kind => kind,
    };
    let mut kinds: Vec<(SceneKind, Vec<&Scene>)> = Vec::new();
    let mut rows = 0;
    let mut words: HashMap<String, Common> = HashMap::new();
    for scene in run.scenes {
        let lines = scene.rows.iter().filter_map(|at| row(&at.file, &at.key));
        let mut pending = 0;
        for line in lines {
            pending += 1;
            for word in plain_words(&line) {
                let word = words.entry(word).or_default();
                word.rows += 1;
                // The first line and the last are the farthest apart.
                let place = usize::from(word.rows > 1);
                word.lines[place].clone_from(&line);
            }
        }
        rows += pending;
        let own = kind_of(scene);
        if pending == 0 || share(own) == 0 {
            continue;
        }
        match kinds.iter_mut().find(|(kind, _)| *kind == own) {
            Some((_, scenes)) => scenes.push(scene),
            None => kinds.push((own, vec![scene])),
        }
    }
    if rows < MIN_ROWS || kinds.is_empty() {
        return None;
    }
    let mut text = String::new();
    if let Some(pack) = run.pack {
        text.push_str(&facts(pack));
    }
    kinds.sort_by_key(|(kind, _)| std::cmp::Reverse(share(*kind)));
    let shares: usize = kinds.iter().map(|(kind, _)| share(*kind)).sum();
    let whole = sample_chars(rows);
    let said = cast(run.scenes, row);
    let voices = (VOICES / 2 + said.len()).clamp(VOICES, MANY_VOICES);
    let told = text.len();
    text.push_str(&heard(&said, whole / CAST_SHARE));
    text.push_str(&common(words));
    let whole = whole - (text.len() - told).min(whole / CAST_SHARE);
    let mut first = Vec::new();
    for (kind, scenes) in kinds {
        let most = whole * share(kind) / shares;
        // Evenly over the job, not only its beginning.
        let wanted = (most / 900).clamp(1, scenes.len());
        let mut used = 0;
        let mut shown: HashSet<&str> = HashSet::new();
        for scene in (0..wanted).map(|at| scenes[at * scenes.len() / wanted]) {
            let rows = ROWS_PER_SCENE * 2;
            if used >= most {
                break;
            }
            if !shown.insert(&scene.id) {
                continue;
            }
            let mut part = format!("## {}\n", scene.about);
            for (index, at) in scene.rows.iter().enumerate().take(rows) {
                let Some(line) = row(&at.file, &at.key) else {
                    continue;
                };
                if first.len() < 3 {
                    first.push(RequestSample {
                        key: at.key.clone(),
                        source: line.clone(),
                    });
                }
                match scene.notes.get(index).filter(|note| !note.is_empty()) {
                    Some(note) => part.push_str(&format!("[{note}] {line}\n")),
                    None => part.push_str(&format!("{line}\n")),
                }
                if part.len() > most.max(1200) {
                    break;
                }
            }
            used += part.len();
            text.push_str(&part);
            text.push('\n');
        }
    }
    Some(Sample {
        text,
        rows,
        voices,
        first,
    })
}

/// The words of a line that are written small, each once.
fn plain_words(line: &str) -> HashSet<String> {
    let words = line.split(|c: char| !c.is_alphabetic() && c != '\'');
    let words =
        words.filter(|word| word.chars().count() > 3 && word.chars().all(char::is_lowercase));
    words.map(str::to_owned).collect()
}

/// How often an ordinary word comes up, and two lines that have it: a
/// platform is where a train stops and what one jumps on.
#[derive(Default)]
struct Common {
    rows: usize,
    lines: [String; 2],
}

/// The words that come up most, for whoever settles which of them need one
/// word everywhere.
fn common(words: HashMap<String, Common>) -> String {
    let mut words: Vec<(String, Common)> = words.into_iter().collect();
    words.retain(|(word, of)| of.rows >= COMMON_ROWS && !FILLERS.contains(&word.as_str()));
    words.sort_by(|(a, one), (b, other)| other.rows.cmp(&one.rows).then_with(|| a.cmp(b)));
    words.truncate(COMMON_WORDS);
    if words.is_empty() {
        return String::new();
    }
    let mut text = String::from("## Words that come up often, and in how many rows\n");
    for (word, Common { rows, lines }) in &words {
        let [first, last] = lines.each_ref().map(|line| clean_line(line, COMMON_CHARS));
        let _ = writeln!(text, "{word} {rows}: \"{first}\" / \"{last}\"");
    }
    text.push('\n');
    text
}

/// Words that say nothing about what a text is about.
const FILLERS: &[&str] = &[
    "about", "after", "again", "against", "all", "also", "always", "another", "because", "been",
    "before", "being", "between", "both", "came", "cannot", "come", "comes", "could", "does",
    "down", "each", "even", "ever", "every", "from", "gave", "give", "goes", "going", "have",
    "here", "into", "itself", "just", "know", "like", "made", "make", "many", "might", "more",
    "most", "much", "must", "never", "only", "other", "over", "same", "seem", "should", "some",
    "still", "such", "take", "than", "that", "their", "them", "then", "there", "these", "they",
    "this", "those", "through", "till", "under", "until", "upon", "very", "were", "what", "when",
    "which", "with", "your",
];

/// Everyone who talks in `scenes` with all their lines, whoever says the most
/// first. `row` gives a line that is to be translated.
fn cast(scenes: &[Scene], row: impl Fn(&str, &str) -> Option<String>) -> Vec<(&str, Vec<String>)> {
    let mut cast: IndexMap<&str, Vec<String>> = IndexMap::new();
    for scene in scenes {
        for (at, note) in scene.rows.iter().zip(&scene.notes) {
            let who = note.strip_prefix(SAID_BY);
            if let Some(who) = who.and_then(|who| who.split([',', ';']).next())
                && let Some(line) = row(&at.file, &at.key)
            {
                cast.entry(who).or_default().push(line);
            }
        }
    }
    let mut cast: Vec<(&str, Vec<String>)> = cast.into_iter().collect();
    cast.sort_by_key(|(_, lines)| std::cmp::Reverse(lines.len()));
    cast
}

/// The `cast` with some lines of each, from the first to the last, in at most
/// `most` bytes; who has no room there is only named.
fn heard(cast: &[(&str, Vec<String>)], most: usize) -> String {
    let mut text = String::new();
    let mut unheard = Vec::new();
    for (who, lines) in cast {
        let count = lines.len().min(LINES_PER_SPEAKER);
        let mut part = format!("{who}, {} lines:\n", lines.len());
        for at in 0..count {
            let line = &lines[at * lines.len() / count];
            let _ = writeln!(part, "- {}", clean_line(line, SAID_CHARS));
        }
        if text.len() + part.len() <= most {
            text.push_str(&part);
        } else {
            unheard.push(format!("{who} ({})", lines.len()));
        }
    }
    if text.is_empty() {
        return text;
    }
    if !unheard.is_empty() {
        let unheard = clean_line(&unheard.join(", "), 1_000);
        let _ = writeln!(text, "Others with their lines: {unheard}");
    }
    format!("## Who talks\n{text}\n")
}

/// What the pack says about itself, in a few lines.
fn facts(pack: &PackFacts) -> String {
    let mut text = format!("# {}\n", clean_line(&pack.name, 120));
    if let Some(summary) = &pack.summary {
        text.push_str(&format!("{}\n", clean_line(summary, 600)));
    }
    if !pack.mods.is_empty() {
        let mods = pack.mods.iter().map(|name| clean_line(name, 60));
        let mods = mods.take(60).collect::<Vec<_>>().join(", ");
        text.push_str(&format!("Mods: {mods}\n"));
    }
    text.push('\n');
    text
}

#[cfg(test)]
mod tests;
