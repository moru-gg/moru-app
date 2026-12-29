//! `workbench.json`: the person's settings and this installation's id.
//!
//! moru 2.0 refuses a file whose `settings` hold a name it does not know, and
//! then opens nothing at all. What came after it is kept beside them, under
//! `later`, by the path it has in [`Settings`].

use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use uuid::Uuid;

use crate::{Settings, detail, read_json, write_json};

/// Every setting 2.0 does not know.
const LATER: [&str; 13] = [
    "theme",
    "target",
    "notify",
    "ai",
    "claude_path",
    "pictures_model",
    "role_efforts",
    "preset",
    "review",
    "auto_apply",
    "translation.skip_mods",
    "translation.auto_resume",
    "seen",
];

/// 2.0 to 2.2 count this one in whole dollars, and refuse the file for a part
/// of one. They read the whole ones in it, and the exact sum is kept with what
/// came later.
const BUDGET: &str = "translation.budget_usd";

/// What moru 2 has a setting for as well and this program decides for itself.
/// The file keeps both: whoever goes back finds his own as he left them.
const OWN: [&str; 3] = ["auto_upload", "ui_locale", "translation.skip_mods"];

fn own(path: &str) -> String {
    format!("own.{path}")
}

/// Among what somebody has seen: nothing is shared before he was asked.
pub const ASKS_TO_SHARE: &str = "asks_to_share";

const PRIVATE_BEFORE: &str = "private_before_ms";
const TOLD_BACKGROUND: &str = "told_background";

/// What the first window speaks: the system's language.
pub(crate) fn first_language() -> &'static str {
    #[cfg(feature = "native")]
    return sys_locale::get_locale().map_or("en", |locale| spoken(&locale));
    #[cfg(not(feature = "native"))]
    "ko"
}

/// The language of the app's own for a system in `locale`: `ko-KR`,
/// `zh_Hans_CN.UTF-8`.
#[cfg(any(feature = "native", test))]
fn spoken(locale: &str) -> &'static str {
    let language = locale.split(['-', '_', '.']).next().unwrap_or_default();
    match language.to_ascii_lowercase().as_str() {
        "ko" => "ko",
        "ja" => "ja",
        "zh" => "zh-CN",
        _ => "en",
    }
}

impl Settings {
    /// These settings with `patch` over them. `translation` is a group: a
    /// patch of it holds what changed in it alone, too.
    pub(crate) fn patched(&self, patch: &Map<String, Value>) -> Result<Settings, String> {
        let mut all = serde_json::to_value(self).map_err(detail)?;
        for (name, value) in patch {
            match (&mut all[name.as_str()], value) {
                (Value::Object(group), Value::Object(changed)) if name == "translation" => {
                    group.extend(changed.clone());
                }
                (setting, value) => *setting = value.clone(),
            }
        }
        serde_json::from_value(all).map_err(detail)
    }
}

#[derive(Clone, Default)]
pub(crate) struct Preferences {
    pub(crate) settings: Settings,
    pub(crate) installation_id: Uuid,
    /// When the person turned sharing off: nothing they approved before goes
    /// to moru.gg by itself.
    pub(crate) private_before_ms: u64,
    /// The person was told once that a closed window leaves its jobs going.
    pub(crate) told_background: bool,
    /// What moru 2 has for each of [`OWN`].
    pub(crate) before: Map<String, Value>,
}

#[derive(Deserialize, Serialize)]
struct Stored {
    settings: Value,
    #[serde(default)]
    later: Map<String, Value>,
    installation_id: Uuid,
}

impl Preferences {
    pub(crate) fn read(path: &Path) -> Result<Option<Self>, String> {
        let Some(Stored {
            mut settings,
            mut later,
            installation_id,
        }) = read_json(path)?
        else {
            return Ok(None);
        };
        let private_before_ms = later.remove(PRIVATE_BEFORE).and_then(|ms| ms.as_u64());
        let told_background = later.remove(TOLD_BACKGROUND).is_some();
        // moru 2 leaves out what it doesn't know. Its word on sharing isn't one given here.
        let is_by_moru_2 = !later.contains_key(&own("auto_upload"));
        let ours = OWN.map(|path| later.remove(&own(path)));
        for (path, value) in later {
            // One a still newer version wrote means nothing here.
            if (LATER.contains(&path.as_str()) || path == BUDGET)
                && let Some((group, name)) = place(&mut settings, &path)
            {
                group.insert(name, value);
            }
        }
        let mut before = Map::new();
        for (path, ours) in OWN.into_iter().zip(ours) {
            if let Some((group, name)) = place(&mut settings, path)
                && let Some(kept) = group.get_mut(&name)
            {
                let ours = ours.unwrap_or_else(|| kept.clone());
                before.insert(path.to_owned(), std::mem::replace(kept, ours));
            }
        }
        let mut settings: Settings = serde_json::from_value(settings).map_err(detail)?;
        settings.translation.forget_old_skips();
        if is_by_moru_2 {
            settings.seen.remove(ASKS_TO_SHARE);
        }
        Ok(Some(Self {
            settings,
            installation_id,
            private_before_ms: private_before_ms.unwrap_or(0),
            told_background,
            before,
        }))
    }

    pub(crate) fn write(&self, path: &Path) -> Result<(), String> {
        let mut settings = serde_json::to_value(&self.settings).map_err(detail)?;
        let mut later = Map::new();
        for path in OWN {
            if let Some((group, name)) = place(&mut settings, path)
                && let Some(kept) = group.get_mut(&name)
            {
                later.insert(own(path), kept.clone());
                if let Some(before) = self.before.get(path) {
                    kept.clone_from(before);
                }
            }
        }
        for path in LATER {
            if let Some((group, name)) = place(&mut settings, path)
                && let Some(value) = group.remove(&name)
            {
                later.insert(path.to_owned(), value);
            }
        }
        if let Some(usd) = self.settings.translation.budget_usd
            && let Some((group, name)) = place(&mut settings, BUDGET)
        {
            // None at all would be a limit it refuses, too.
            let whole = usd.floor().max(1.0);
            group.insert(name, (whole as u32).into());
            if whole != usd {
                later.insert(BUDGET.to_owned(), usd.into());
            }
        }
        if self.private_before_ms > 0 {
            later.insert(PRIVATE_BEFORE.to_owned(), self.private_before_ms.into());
        }
        if self.told_background {
            later.insert(TOLD_BACKGROUND.to_owned(), true.into());
        }
        write_json(
            path,
            &Stored {
                settings,
                later,
                installation_id: self.installation_id,
            },
        )
    }
}

/// The object holding `path` in `settings`, and its name there.
fn place<'a>(settings: &'a mut Value, path: &str) -> Option<(&'a mut Map<String, Value>, String)> {
    let (group, name) = match path.split_once('.') {
        Some((group, name)) => (settings.get_mut(group)?, name),
        None => (settings, path),
    };
    Some((group.as_object_mut()?, name.to_owned()))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use moru_translate::Preset;

    #[test]
    fn the_first_window_speaks_the_systems_language_or_english() {
        let systems = ["ko-KR", "ja", "zh_Hant_TW.UTF-8", "en-GB", "de_DE", "C", ""];
        let spoken = systems.map(spoken);
        assert_eq!(spoken, ["ko", "ja", "zh-CN", "en", "en", "en", "en"]);
    }

    #[test]
    fn one_damaged_job_keeps_nobody_from_a_new_version_and_only_damaged_ones_do() {
        let folder = tempfile::tempdir().unwrap();
        let data = folder.path();
        assert_eq!(crate::can_read(data), Ok(()));
        let lay = |name: &str, text: &str| {
            let path = data.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        lay("jobs/a/job.json", "{ \"id\": 5 }");
        assert!(crate::can_read(data).is_err());
        // As the first ones were written.
        let first = json!({
            "id": "b", "modpack": "/packs/b", "source": "en_us", "target": "ko_kr",
            "model": "openai/gpt", "state": "completed", "created_ms": 1, "updated_ms": 1,
            "options": {
                "batch_size": 30, "max_batch_chars": 8000, "max_concurrent": 4,
                "max_refine": 2, "use_graph": true,
            },
        });
        lay("jobs/b/job.json", &first.to_string());
        assert_eq!(crate::can_read(data), Ok(()));
        lay("workbench.json", "{ \"settings\": ");
        assert!(crate::can_read(data).is_err());
    }

    #[test]
    fn a_patch_changes_what_it_names_and_nothing_else() {
        let mut settings = Settings {
            auto_upload: false,
            ..Settings::default()
        };
        settings.translation.batch_size = 7;
        let patch = |patch: Value| settings.patched(patch.as_object().unwrap());
        let changed = patch(json!({"target": "ja_jp", "translation": {"slow": true}})).unwrap();
        assert_eq!(changed.target, "ja_jp");
        assert!(!changed.auto_upload && changed.translation.slow);
        assert_eq!(changed.translation.batch_size, 7);
        assert!(patch(json!({"autoUpload": true})).is_err());
        assert!(patch(json!({"translation": {"fast": true}})).is_err());
    }

    /// The names 2.0.1 accepts; it refuses the file for any other.
    const V2_0: [&str; 21] = [
        "lead_model",
        "translate_model",
        "review_model",
        "terms_model",
        "summarize_model",
        "review_merge_model",
        "fallbacks",
        "presets",
        "compaction",
        "model_efforts",
        "approved_chat_models",
        "custom_server",
        "compact_short_batches",
        "translation",
        "check_existing",
        "auto_upload",
        "share_mods",
        "report_errors",
        "report_untranslatable",
        "propose_terms",
        "ui_locale",
    ];
    const V2_0_TRANSLATION: [&str; 13] = [
        "max_concurrent",
        "batch_size",
        "max_batch_chars",
        "max_refine",
        "use_graph",
        "no_tm",
        "speech_level",
        "term_style",
        "curate_terms",
        "term_questions",
        "reuse_previous",
        "budget_usd",
        "slow",
    ];

    #[test]
    fn the_older_app_still_opens_what_this_one_saves() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("workbench.json");
        let mut saved = Preferences {
            installation_id: Uuid::new_v4(),
            private_before_ms: 7,
            ..Preferences::default()
        };
        saved.settings.ai = "anthropic".into();
        saved.settings.preset = Preset::Best;
        saved.settings.auto_apply = false;
        saved.settings.translation.auto_resume = false;
        saved.settings.translation.skip_mods = vec!["jade".into()];
        saved.settings.translation.budget_usd = Some(3.42);
        saved.write(&path).unwrap();

        let file: Value = read_json(&path).unwrap().unwrap();
        let names =
            |value: &Value| -> Vec<String> { value.as_object().unwrap().keys().cloned().collect() };
        for name in names(&file["settings"]) {
            assert!(V2_0.contains(&name.as_str()), "{name} belongs in LATER");
        }
        for name in names(&file["settings"]["translation"]) {
            assert!(
                V2_0_TRANSLATION.contains(&name.as_str()),
                "{name} belongs in LATER"
            );
        }

        let read = Preferences::read(&path).unwrap().unwrap();
        assert_eq!(read.installation_id, saved.installation_id);
        assert_eq!(read.private_before_ms, 7);
        assert_eq!(
            serde_json::to_value(&read.settings).unwrap(),
            serde_json::to_value(&saved.settings).unwrap()
        );

        // A limit there is a whole number from 1 on, never above the person's
        // own where that is possible.
        for (limit, older) in [(3.42, 3), (5.0, 5), (0.5, 1), (1_000.0, 1_000)] {
            saved.settings.translation.budget_usd = Some(limit);
            saved.write(&path).unwrap();
            let file: Value = read_json(&path).unwrap().unwrap();
            let read = file["settings"]["translation"]["budget_usd"].as_u64();
            assert_eq!(read, Some(older), "{limit}");
            let read = Preferences::read(&path).unwrap().unwrap();
            assert_eq!(read.settings.translation.budget_usd, Some(limit));
        }
    }

    /// 2.2 wrote this list down as if everybody had chosen it.
    const BY_2_2: [&str; 10] = [
        "jade",
        "modernfix",
        "craftpresence",
        "kiwi",
        "clumps",
        "sodium",
        "entityculling",
        "fancymenu",
        "chunky",
        "bookshelf",
    ];

    #[test]
    fn whoever_goes_back_to_moru_2_finds_his_own_choices() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("workbench.json");
        let chosen = json!({"auto_upload": true, "ui_locale": "ja", "translation": {}});
        let later = json!({"translation.skip_mods": BY_2_2});
        let older = json!({"settings": chosen, "later": later, "installation_id": Uuid::new_v4()});
        write_json(&path, &older).unwrap();
        let open = || {
            let read = Preferences::read(&path).unwrap().unwrap();
            let is_asked = read.settings.seen.contains(ASKS_TO_SHARE);
            let language = read.settings.ui_locale.clone();
            let shares = read.settings.auto_upload;
            assert!(read.settings.translation.skip_mods.is_empty());
            (read, (shares, language, is_asked))
        };
        let (mut here, found) = open();
        assert_eq!(found, (true, "ja".to_owned(), false));

        here.settings.auto_upload = false;
        here.settings.ui_locale = "en".into();
        here.settings.seen.insert(ASKS_TO_SHARE.into());
        // However often it is written.
        for _ in 0..2 {
            here.write(&path).unwrap();
            let file: Value = read_json(&path).unwrap().unwrap();
            assert_eq!(file["settings"]["auto_upload"], true);
            assert_eq!(file["settings"]["ui_locale"], "ja");
            assert_eq!(file["later"]["translation.skip_mods"], json!(BY_2_2));
            let found;
            (here, found) = open();
            assert_eq!(found, (false, "en".to_owned(), true));
        }

        // Once moru 2 has written it, he is asked anew before anything is shared.
        let mut file: Value = read_json(&path).unwrap().unwrap();
        let later = file["later"].as_object_mut().unwrap();
        later.retain(|name, _| LATER.contains(&name.as_str()));
        write_json(&path, &file).unwrap();
        assert_eq!(open().1, (true, "ja".to_owned(), false));
    }

    #[test]
    fn all_role_choices_from_2_2_survive_and_new_efforts_stay_beside_the_old_shape() {
        use moru_llm::Effort;
        use moru_translate::budget::Role;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("workbench.json");
        std::fs::write(&path, include_str!("preferences/fixtures/v2.2.0.json")).unwrap();
        let mut kept = Preferences::read(&path).unwrap().unwrap();
        let s = &kept.settings;
        assert_eq!(
            [
                &*s.translate_model,
                &*s.terms_model,
                &*s.pictures_model,
                &*s.review_model,
                &*s.review_merge_model
            ],
            [
                "openai-codex/gpt-6-luna",
                "google/gemini-3.8-flash",
                "openai-codex/gpt-6.2-sol",
                "anthropic/claude-sonnet-5-5",
                "openai/gpt-6.1-terra"
            ],
        );
        assert_eq!(s.model_efforts["google/gemini-3.8-flash"], Effort::High);
        assert_eq!(
            s.fallbacks[&crate::Role::TermsModel],
            ["openai/gpt-6-luna", "anthropic/claude-haiku-5-5"]
        );
        assert_eq!(
            (
                s.translation.batch_size,
                s.translation.max_concurrent,
                s.translation.budget_usd
            ),
            (18, Some(6), Some(7.))
        );
        assert_eq!(s.translation.skip_mods, ["jade"]);
        assert!(
            !s.notify
                && !s.share_mods
                && !s.propose_terms
                && !s.report_errors
                && s.report_untranslatable
        );
        assert_eq!(s.target, "ja_jp");
        kept.settings
            .role_efforts
            .insert(Role::Terms, Some(Effort::Low));
        kept.settings.role_efforts.insert(Role::Translate, None);
        kept.write(&path).unwrap();

        let file: Value = read_json(&path).unwrap().unwrap();
        assert!(file["settings"].get("role_efforts").is_none());
        assert_eq!(
            file["later"]["role_efforts"],
            json!({"terms": "low", "translate": null})
        );
        assert_eq!(
            file["settings"]["model_efforts"]["google/gemini-3.8-flash"],
            "high"
        );
        for name in file["settings"].as_object().unwrap().keys() {
            assert!(V2_0.contains(&name.as_str()), "{name}");
        }
        let again = Preferences::read(&path).unwrap().unwrap();
        assert_eq!(again.settings.role_efforts, kept.settings.role_efforts);
        assert_eq!(again.settings.terms_model, "google/gemini-3.8-flash");
        assert_eq!(again.settings.fallbacks, kept.settings.fallbacks);
    }

    #[test]
    fn older_and_newer_files_open_with_the_rest_as_it_is_new() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("workbench.json");
        let id = Uuid::new_v4();
        // 2.0's file, with choices a person made there.
        write_json(
            &path,
            &json!({
                "settings": {"translate_model": "anthropic/claude-haiku-5-5", "auto_upload": false,
                    "translation": {"budget_usd": 7}},
                "installation_id": id,
            }),
        )
        .unwrap();
        let read = Preferences::read(&path).unwrap().unwrap();
        assert_eq!(read.installation_id, id);
        let settings = read.settings;
        assert_eq!(settings.translate_model, "anthropic/claude-haiku-5-5");
        assert_eq!(settings.translation.budget_usd, Some(7.0));
        assert!(!settings.auto_upload);
        assert_eq!((settings.preset, settings.review), (Preset::Balanced, None));
        assert!(settings.auto_apply && settings.translation.auto_resume);

        write_json(
            &path,
            &json!({"settings": {}, "later": {"ai": "ollama", "moon_phase": 3}, "installation_id": id}),
        )
        .unwrap();
        assert_eq!(
            Preferences::read(&path).unwrap().unwrap().settings.ai,
            "ollama"
        );

        for (saved, kept) in [(&BY_2_2[..], &[][..]), (&BY_2_2[1..], &BY_2_2[1..])] {
            let later = json!({"translation.skip_mods": saved});
            let settings = json!({"translation": {}});
            let file = json!({"settings": settings, "later": later, "installation_id": id});
            write_json(&path, &file).unwrap();
            let read = Preferences::read(&path).unwrap().unwrap();
            assert_eq!(read.settings.translation.skip_mods, kept);
        }
    }
}
