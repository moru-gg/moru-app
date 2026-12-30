//! What a person calls things in one modpack alone:
//! `{dir}/packs/{source}_{target}.json` = `{"source_lang", "target_lang",
//! "packs": {name: rows}}`, with rows as the pair's own document has them and
//! each pack under the name its maker gave it.
//!
//! Earlier versions read the pair's own document too and would hold every
//! modpack to such a row, so they are kept apart from it.

use std::collections::{BTreeMap, HashSet};
use std::fs::File;
use std::io;
use std::path::PathBuf;

use serde_json::{Map, Value, json};

use super::store::{GlossaryStore, StoreError, check_scopes, read_document, row, saved, write};
use super::{LangPair, TermOrigin, TermRule};

/// By the name of the pack. The term that was added last comes last.
pub type PackTerms = BTreeMap<String, Vec<TermRule>>;

impl GlossaryStore {
    fn packs_path(&self, pair: &LangPair) -> Result<PathBuf, StoreError> {
        let own = self.path(pair)?;
        let name = own.file_name().expect("it is named after the pair");
        Ok(self.dir().join("packs").join(name))
    }

    /// One that can't be read is an error: saved over, it would be gone.
    pub fn load_packs(&self, pair: &LangPair) -> Result<PackTerms, StoreError> {
        let path = self.packs_path(pair)?;
        let doc = match File::open(&path) {
            Ok(file) => read_document::<Value>(file, &|| false).map_err(io::Error::from),
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(PackTerms::new()),
            Err(error) => Err(error),
        };
        let doc = doc.map_err(|error| StoreError::Io { path, error })?;
        let packs = doc.get("packs").and_then(Value::as_object);
        let packs = packs.into_iter().flatten().map(|(pack, rows)| {
            let rows = rows.as_array().into_iter().flatten();
            (pack.clone(), rows.filter_map(row).collect())
        });
        Ok(packs.collect())
    }

    /// Replace the document of `pair` atomically.
    pub fn save_packs(&self, pair: &LangPair, packs: &PackTerms) -> Result<(), StoreError> {
        check_scopes(packs.values().flatten())?;
        let named = packs.iter().filter(|(_, terms)| !terms.is_empty());
        let named: Map<String, Value> = named
            .map(|(pack, terms)| (pack.clone(), terms.iter().map(saved).collect()))
            .collect();
        let doc = json!({
            "source_lang": pair.source,
            "target_lang": pair.target,
            "packs": named,
        });
        write(&self.packs_path(pair)?, &doc)
    }

    /// Has the terms that are for `pack` alone among `rules`, in place of what
    /// the person calls the same thing everywhere else.
    pub(super) fn add_pack(&self, pair: &LangPair, pack: &str, rules: &mut Vec<TermRule>) {
        let own = match self.load_packs(pair) {
            Ok(mut packs) => packs.remove(pack).unwrap_or_default(),
            Err(error) => {
                crate::warn!("{error}; continuing without the terms of one pack");
                return;
            }
        };
        {
            let named: HashSet<_> = own.iter().map(identity).collect();
            // Any other row already comes after one that somebody wrote.
            rules.retain(|rule| {
                rule.origin != TermOrigin::Manual || !named.contains(&identity(rule))
            });
        }
        rules.extend(own);
    }
}

fn identity(rule: &TermRule) -> (String, &[String]) {
    (rule.source.trim().to_lowercase(), &rule.key_scope)
}
