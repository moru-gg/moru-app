//! How the rows of a job's map look in the game, with what its review has now
//! and what a person is typing.

use std::collections::HashMap;

use moru_core::world::look::{Lacking, Looks, RowLook};
use moru_translate::JobDir;
use moru_translate::review::{Review, ReviewFilter};
use serde::Deserialize;

/// A row's text that its review doesn't have yet.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Draft {
    pub file: String,
    pub key: String,
    pub text: String,
}

/// A job's map, open for as long as someone goes through its rows.
pub struct MapLooks {
    looks: Looks,
    /// By list and key, as the review had them at `stamp`.
    texts: HashMap<String, HashMap<String, String>>,
    stamp: Option<String>,
}

impl MapLooks {
    /// `interrupted` and `progress` as with [`Looks::open_controlled`].
    pub fn open(
        job: &JobDir,
        interrupted: &(dyn Fn() -> bool + Sync),
        progress: &(dyn Fn(u64, u64) + Sync),
    ) -> Result<Self, String> {
        let (source, target) = (&job.record.source, &job.record.target);
        let in_it = job.in_its_map();
        let map = job.map_source(in_it.as_deref());
        Ok(MapLooks {
            looks: Looks::open_controlled(map, source, target, interrupted, progress)?,
            texts: HashMap::new(),
            stamp: None,
        })
    }

    /// The row `key` of `file` in its first places: as the map has it, and
    /// with the job's translations and `drafts` instead of them. `in_games_font`:
    /// all of it in the game's own font, whatever the map says.
    pub fn of(
        &mut self,
        job: &JobDir,
        file: &str,
        key: &str,
        drafts: &[Draft],
        in_games_font: bool,
    ) -> Result<RowLook, String> {
        self.read(job)?;
        self.looks.in_games_font(in_games_font);
        let texts = &self.texts;
        let translated = |file: &str, key: &str| {
            let mut drafts = drafts.iter();
            let draft = drafts.find(|draft| draft.file == file && draft.key == key);
            match draft {
                Some(draft) => Some(draft.text.as_str()),
                None => texts.get(file)?.get(key).map(String::as_str),
            }
        };
        let look = self.looks.of(file, key, &translated)?;
        look.ok_or_else(|| "look-gone: The map has no such row any more.".to_owned())
    }

    /// The rows whose translation has letters that their font doesn't have.
    pub fn lacking(&mut self, job: &JobDir) -> Result<Vec<Lacking>, String> {
        self.read(job)?;
        let texts = &self.texts;
        let translated = |file: &str, key: &str| texts.get(file)?.get(key).map(String::as_str);
        Ok(self.looks.lacking(&translated))
    }

    /// Take the review's texts, unless they are the same as last time, and the
    /// fonts that stay without the game's letters.
    fn read(&mut self, job: &JobDir) -> Result<(), String> {
        self.looks.keep_fonts(&job.record.options.kept_fonts);
        let review = Review::new(job);
        let stamp = review.stamp().map_err(|error| error.to_string())?;
        if stamp.is_some() && stamp == self.stamp {
            return Ok(());
        }
        let rows = review.list(ReviewFilter::default());
        self.texts.clear();
        for row in rows.map_err(|error| error.to_string())? {
            // A text that failed a check is one to look at.
            if let Some(text) = row.translated_text {
                let texts = self.texts.entry(row.id.file).or_default();
                texts.insert(row.id.key, text);
            }
        }
        self.stamp = stamp;
        Ok(())
    }
}
