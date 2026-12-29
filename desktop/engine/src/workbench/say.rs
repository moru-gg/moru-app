//! What the translator says, in the words of the screen.

use std::{collections::BTreeMap, sync::Arc};

use gpui::{App, SharedString};
use moru_core::{purpose::Purpose, world::MapWay};
use moru_frame::{Both, Language, Wait, Word, is_korean, words::object};
use moru_translate::{
    Preset, ReviewDepth, TextKind,
    lane::WorkerStage,
    prompt::{SpeechLevel, TermStyle},
    review::FindingCategory,
    scope::{Scope, Unit},
};
use moru_workbench::data;
use translator::{
    AiConnection, AiKind, Basis, Hold, Need, Pays, Quote, RunCrew, WaitsFor, WayView,
};

use crate::words::both;

pub(super) const NOT_DELETED: Word = Word("작업을 지우지 못했어요", "We couldn’t delete the job");
pub(super) const NO_MAP: Word = Word(
    "맵과 리소스팩을 하나씩 놓아 주세요",
    "Drop one map or one resource pack",
);
pub(super) const OUT_OF_WORLD: Word = Word(
    "월드에서 번역을 뺐어요",
    "Removed the translation from your world",
);
pub(super) const COPY_SAVED: Word = Word(
    "맵을 따로 하나 더 저장했어요",
    "Saved another copy of the map",
);
pub(super) const PACK_SAVED: Word = Word(
    "번역한 줄로 리소스팩을 따로 저장했어요",
    "Saved a separate resource pack using the existing translation",
);
pub(super) const FREE: Word = Word("무료", "Free");
pub(super) const NOT_MORE: Word = Word("추가 비용은 없어요", "No extra cost");
pub(super) const NOT_USED: Word = Word("이 AI를 쓸 수 없어요", "You can’t use this AI");
pub(super) const YES: Word = Word("네", "Yes");
pub(super) const NO: Word = Word("아니요", "No");
pub(super) const LOG_SAVED: Word = Word("번역 기록을 저장했어요", "Translation log saved");
pub(super) const QUIT_TO_TAKE_OUT: Word = Word(
    "게임을 끄면 번역을 뺄 수 있어요",
    "You can remove the translation after you quit the game",
);
pub(super) const NOT_SHARED: Word = Word(
    "이번 번역은 올리지 않아요",
    "This translation won’t be uploaded",
);
pub(super) const FIXES_SENT: Word = Word(
    "고친 내용으로 번역을 바꿨어요",
    "We updated the translation with your edits",
);

pub(super) const NO_TERMS: Word = Word(
    "용어집을 읽거나 저장하지 못했어요",
    "We couldn’t read or save the glossary",
);
pub(super) const UNDONE: Word = Word("되돌렸어요", "Undone");

/// 「용어집에서 Aether Ward를 지웠어요」
pub(super) fn term_removed(term: &str, cx: &App) -> SharedString {
    match is_korean(cx) {
        true => format!("용어집에서 {term}{} 지웠어요", object(term)),
        false => format!("Removed {term} from the glossary"),
    }
    .into()
}

pub(super) const CLAUDE_CODE: &str = "claude-code";
/// Signed in to instead of paid by a key.
const ACCOUNTS: [&str; 3] = ["chatgpt", "openai-codex", CLAUDE_CODE];
pub(super) const LOCAL: [&str; 5] = ["ollama", "lm-studio", "vllm", "llama.cpp", "litellm"];

/// 「바탕 번역: pkh_ · https://moru.gg/ko/pack/…」, for the page of a translation that has lines of this one. Whoever put that
/// up without a name has none here either.
pub(super) fn based_on(basis: &Basis) -> Both {
    let from = match &basis.by {
        Some(by) => format!("{by} · {}", basis.url),
        None => basis.url.clone(),
    };
    both(format!("바탕 번역: {from}"), format!("Based on: {from}"))
}

/// 「COBBLEVERSE 번역 작업을 지웠어요」
pub(super) fn deleted(pack: &str) -> Both {
    both(
        format!("{pack} 번역 작업을 지웠어요"),
        format!("Deleted the translation job for {pack}"),
    )
}

pub(super) fn is_back(pack: &str) -> Both {
    both(
        format!("{pack} 번역 작업을 되돌렸어요"),
        format!("Restored the translation job for {pack}"),
    )
}

/// 「Documents에 내보냈어요」
pub(super) fn exported(folder: &str) -> Both {
    both(
        format!("{folder}에 내보냈어요"),
        format!("Exported to {folder}"),
    )
}

/// As the translator would say it.
pub(super) const NO_PACK: &str = "map-pack-invalid: This is no resource pack.";

/// What an AI is called, by the id it has in a model's name.
const AIS: [(&str, &str); 36] = [
    ("chatgpt", "ChatGPT"),
    ("openai-codex", "ChatGPT (Codex)"),
    (CLAUDE_CODE, "Claude Code"),
    ("ollama", "Ollama"),
    ("lm-studio", "LM Studio"),
    ("vllm", "vLLM"),
    ("llama.cpp", "llama.cpp"),
    ("litellm", "LiteLLM"),
    ("openai", "OpenAI"),
    ("anthropic", "Claude (Anthropic)"),
    ("google", "Google Gemini"),
    ("deepseek", "DeepSeek"),
    ("dashscope", "Qwen (DashScope)"),
    ("moonshot", "Moonshot Kimi"),
    ("zai", "Zhipu GLM"),
    ("minimax", "MiniMax"),
    ("xai", "xAI"),
    ("mistral", "Mistral"),
    ("groq", "Groq"),
    ("cerebras", "Cerebras"),
    ("openrouter", "OpenRouter"),
    ("together", "Together"),
    ("fireworks", "Fireworks"),
    ("huggingface", "Hugging Face"),
    ("minimax-cn", "MiniMax (China)"),
    ("deepinfra", "DeepInfra"),
    ("nvidia", "NVIDIA"),
    ("baseten", "Baseten"),
    ("novita", "Novita AI"),
    ("inception", "Inception"),
    ("liquid", "Liquid AI"),
    ("sambanova", "SambaNova"),
    ("stepfun", "StepFun"),
    ("venice", "Venice"),
    ("vercel-ai-gateway", "Vercel AI Gateway"),
    ("custom", "Custom"),
];

pub(super) fn word(Word(korean, english): Word, language: Language) -> String {
    let word = match language {
        Language::Korean => korean,
        Language::English => english,
    };
    word.to_owned()
}

/// The AI of a `provider/model`.
pub(super) fn provider(model: &str) -> &str {
    model
        .split_once('/')
        .map_or(model, |(provider, _)| provider)
}

pub(crate) fn ai(provider: &str) -> SharedString {
    let known = AIS.iter().find(|(id, _)| *id == provider);
    known.map_or_else(|| provider.into(), |(_, name)| (*name).into())
}

/// Whose account it is that somebody signs in to: 「ChatGPT」, 「Google」.
pub(super) fn account(provider: &str) -> SharedString {
    let name = ai(provider);
    let name = name.split(" (").next().unwrap_or_default();
    name.strip_suffix(" Gemini")
        .unwrap_or(name)
        .to_owned()
        .into()
}

pub(crate) fn is_account(provider: &str) -> bool {
    ACCOUNTS.contains(&provider)
}

/// As its maker calls it: 「Gemini 2.5 Flash」 for `google/gemini-2.5-flash`.
pub(crate) fn model(id: &str) -> SharedString {
    let Some((provider, name)) = id.split_once('/') else {
        return id.into();
    };
    let listed = moru_llm::registry::models(provider);
    let listed = listed.and_then(|models| models.iter().find(|model| model.id == name));
    let called = listed.map(|model| model.name.trim());
    let called = called.filter(|called| !called.is_empty());
    called.unwrap_or(name).into()
}

/// 「NeoForge 21.1.172」 for what launchers write: `neoforge-21.1.172`, `1.20.1-forge-47.2.0`.
pub(super) fn loader(raw: &str) -> Option<SharedString> {
    const LOADERS: [&str; 4] = ["NeoForge", "Forge", "Fabric", "Quilt"];
    let mut words = raw.split(['-', '_', ' ']).filter(|word| !word.is_empty());
    let known = |word: &str| {
        let mut loaders = LOADERS.into_iter();
        loaders.find(|loader| loader.eq_ignore_ascii_case(word))
    };
    let Some(name) = words.by_ref().find_map(known) else {
        return (!raw.trim().is_empty()).then(|| raw.trim().into());
    };
    // The game's version, which some write behind it, is never the first.
    let version = words.find(|word| word.starts_with(|first: char| first.is_ascii_digit()));
    Some(match version {
        Some(version) => format!("{name} {version}").into(),
        None => name.into(),
    })
}

/// The translator writes `code: words`; everything else is its raw text alone.
pub(super) fn problem(error: &str) -> data::Problem {
    let is_code = |code: &&str| {
        let ends = |byte: Option<u8>| byte.is_some_and(|byte| byte.is_ascii_lowercase());
        let of_code = |byte: u8| byte.is_ascii_lowercase() || byte == b'-';
        let mut bytes = code.bytes();
        code.len() > 1 && ends(bytes.next()) && ends(bytes.next_back()) && bytes.all(of_code)
    };
    let code = error.split_once(": ").map(|(code, _)| code);
    data::Problem {
        code: code.filter(is_code).unwrap_or("failed").into(),
        detail: error.into(),
    }
}

/// What only the mod shows, in the words moru.gg has for it too.
pub(super) fn only_mod(kinds: &BTreeMap<String, usize>) -> Option<data::OnlyMod> {
    let name = |kind: &str| match kind {
        "code" => Word("코드 속 글자", "Text in code"),
        "names" => Word("설정 속 이름", "Names in settings"),
        "language" => Word("이름과 설명", "Names and descriptions"),
        "pages" => Word("안내서", "Guide books"),
        "quests" => Word("퀘스트", "Quests"),
        "menus" => Word("메뉴", "Menus"),
        "tips" => Word("도움말", "Tips"),
        "scripts" => Word("스크립트", "Scripts"),
        "data" => Word("모드 속 데이터", "Data inside mods"),
        "messages" => Word("서버가 보내는 글", "Messages from servers"),
        "pictures" => Word("그림 속 글자", "Text in pictures"),
        _ => Word("그 밖의 글", "Other text"),
    };
    let mut kinds: Vec<_> = kinds.iter().filter(|(_, lines)| **lines > 0).collect();
    kinds.sort_by_key(|(_, lines)| std::cmp::Reverse(**lines));
    let lines = kinds.iter().map(|(_, lines)| **lines).sum();
    (lines > 0).then(|| data::OnlyMod {
        lines,
        kinds: kinds
            .into_iter()
            .map(|(kind, lines)| (name(kind).into(), *lines))
            .collect(),
    })
}

pub(super) fn kind(kind: TextKind) -> data::Kind {
    match kind {
        TextKind::Language => data::Kind::Language,
        TextKind::Quests => data::Kind::Quests,
        TextKind::Books => data::Kind::Books,
        TextKind::Scripts => data::Kind::Scripts,
        TextKind::Menus => data::Kind::Menus,
        TextKind::Data => data::Kind::Data,
        TextKind::World => data::Kind::World,
        TextKind::Pictures => data::Kind::Pictures,
        TextKind::Code => data::Kind::Code,
    }
}

/// The same by what somebody reads it for.
pub(super) fn purpose_of(kind: TextKind) -> data::Purpose {
    match kind {
        TextKind::Quests => data::Purpose::Quests,
        TextKind::Books => data::Purpose::Books,
        TextKind::Scripts => data::Purpose::Scripts,
        TextKind::Menus => data::Purpose::Menus,
        TextKind::Pictures => data::Purpose::Pictures,
        TextKind::Code => data::Purpose::Code,
        TextKind::Language | TextKind::Data | TextKind::World => data::Purpose::Things,
    }
}

const PURPOSES: [(Purpose, data::Purpose); 6] = [
    (Purpose::Things, data::Purpose::Things),
    (Purpose::Menus, data::Purpose::Menus),
    (Purpose::Books, data::Purpose::Books),
    (Purpose::Quests, data::Purpose::Quests),
    (Purpose::Scripts, data::Purpose::Scripts),
    (Purpose::Code, data::Purpose::Code),
];

pub(super) fn purpose(purpose: Purpose) -> data::Purpose {
    let mut known = PURPOSES.iter();
    let known = known.find(|(known, _)| *known == purpose);
    known.map_or(data::Purpose::Menus, |(_, shown)| *shown)
}

pub(super) fn way(way: MapWay) -> data::MapWay {
    match way {
        MapWay::Overwrite => data::MapWay::Overwrite,
        MapWay::Pack => data::MapWay::Pack,
        MapWay::Both => data::MapWay::Both,
    }
}

pub(super) fn chosen_way(way: data::MapWay) -> MapWay {
    match way {
        data::MapWay::Overwrite => MapWay::Overwrite,
        data::MapWay::Pack => MapWay::Pack,
        data::MapWay::Both => MapWay::Both,
    }
}

/// Without a word of the text in code where nobody is asked about that: `hides_code`.
pub(super) fn scope(scope: &Scope, is_map: bool, hides_code: bool) -> data::Scope {
    let shared = |names: &std::collections::BTreeSet<String>| {
        names.iter().map(|name| name.clone().into()).collect()
    };
    let has = |kind| scope.kinds.contains(&kind);
    let code = (has(TextKind::Code) && !hides_code).then_some(data::Purpose::Code);
    let pictures = has(TextKind::Pictures).then_some(data::Purpose::Pictures);
    let purposes = scope.purposes.iter().copied().map(purpose);
    data::Scope {
        mods: shared(&scope.mods),
        purposes: purposes.chain(code).chain(pictures).collect(),
        files: shared(&scope.files),
        // A modpack has only one.
        way: is_map.then(|| way(scope.way)),
    }
}

pub(super) fn chosen_scope(scope: &data::Scope) -> Scope {
    let owned = |names: &[SharedString]| names.iter().map(ToString::to_string).collect();
    let has = |purpose| scope.purposes.contains(&purpose);
    let code = has(data::Purpose::Code).then_some(TextKind::Code);
    let pictures = has(data::Purpose::Pictures).then_some(TextKind::Pictures);
    // The text in code was a kind of its own before anything else was.
    let purposes = PURPOSES
        .iter()
        .filter(|(purpose, _)| *purpose != Purpose::Code);
    Scope {
        mods: owned(&scope.mods),
        kinds: code.into_iter().chain(pictures).collect(),
        purposes: purposes
            .filter(|(_, shown)| has(*shown))
            .map(|(purpose, _)| *purpose)
            .collect(),
        files: owned(&scope.files),
        way: scope.way.map(chosen_way).unwrap_or_default(),
    }
}

/// The mods and places of a pack with what is left in them.
pub(super) fn units(units: &[Unit], hides_code: bool) -> Arc<[data::Unit]> {
    let unit = |unit: &Unit| {
        let files = unit.files.iter();
        let files = files.filter(|file| !hides_code || file.kind != TextKind::Code);
        let parts = files.flat_map(|file| {
            let path = SharedString::from(&file.path);
            let purposes = file.purposes.iter().filter(|(_, lines)| *lines > 0);
            purposes.map(move |(of, lines)| data::ScopeFile {
                path: path.clone(),
                purpose: purpose(*of),
                lines: *lines,
            })
        });
        data::Unit {
            ids: unit.ids.iter().map(|id| id.clone().into()).collect(),
            root: unit.root.clone().into(),
            name: unit.name.clone().map(Into::into),
            files: parts.collect(),
        }
    };
    let units = units.iter().map(unit);
    units.filter(|unit| !unit.files.is_empty()).collect()
}

/// What of it is read once more, and by whom.
pub(super) fn reads(crew: &RunCrew) -> data::Reads {
    match crew.depth {
        ReviewDepth::Off | ReviewDepth::Flagged => data::Reads::Odd,
        ReviewDepth::Full => {
            data::Reads::All((crew.terms == crew.review).then(|| model(&crew.review)))
        }
    }
}

pub(super) fn way_out(view: &WayView, cost: Option<data::Cost>) -> data::Way {
    let work = &view.work;
    data::Way {
        way: way(work.way),
        lines: work.lines,
        pictures: work.pictures,
        stays: most_first(work.stays.iter().map(|stay| (&*stay.list, stay.count))),
        cost,
        blocked: work.blocked.map(|why| match (why, &view.room) {
            ("disk-short", Some(room)) => data::WayBlocked::NoRoom {
                needs: room.needs,
                free: room.free,
            },
            ("map-missing", _) => data::WayBlocked::NoMap,
            _ => data::WayBlocked::Empty,
        }),
    }
}

pub(super) fn most_first<'a>(
    counts: impl Iterator<Item = (&'a str, usize)>,
) -> Vec<(SharedString, usize)> {
    let mut counts: Vec<_> = counts
        .filter(|(_, count)| *count > 0)
        .map(|(name, count)| (name.into(), count))
        .collect();
    counts.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
    counts
}

pub(super) fn preset(preset: Preset) -> data::Preset {
    match preset {
        Preset::Quick => data::Preset::Quick,
        Preset::Balanced => data::Preset::Balanced,
        Preset::Best => data::Preset::Best,
    }
}

pub(super) fn chosen_preset(preset: data::Preset) -> Preset {
    match preset {
        data::Preset::Quick => Preset::Quick,
        data::Preset::Balanced => Preset::Balanced,
        data::Preset::Best => Preset::Best,
    }
}

pub(super) fn speech(level: SpeechLevel) -> data::Speech {
    match level {
        SpeechLevel::Auto => data::Speech::Auto,
        SpeechLevel::Polite => data::Speech::Polite,
        SpeechLevel::Banmal => data::Speech::Banmal,
        SpeechLevel::Hage => data::Speech::Hage,
    }
}

pub(super) fn chosen_speech(speech: data::Speech) -> SpeechLevel {
    match speech {
        data::Speech::Auto => SpeechLevel::Auto,
        data::Speech::Polite => SpeechLevel::Polite,
        data::Speech::Banmal => SpeechLevel::Banmal,
        data::Speech::Hage => SpeechLevel::Hage,
    }
}

pub(super) fn terms(style: TermStyle) -> data::TermStyle {
    match style {
        TermStyle::Auto => data::TermStyle::Auto,
        TermStyle::Translate => data::TermStyle::Translate,
        TermStyle::Transliterate => data::TermStyle::Transliterate,
    }
}

pub(super) fn chosen_terms(style: data::TermStyle) -> TermStyle {
    match style {
        data::TermStyle::Auto => TermStyle::Auto,
        data::TermStyle::Translate => TermStyle::Translate,
        data::TermStyle::Transliterate => TermStyle::Transliterate,
    }
}

pub(super) fn fault(category: FindingCategory) -> data::Fault {
    match category {
        FindingCategory::Format => data::Fault::Format,
        FindingCategory::Terminology => data::Fault::Terminology,
        FindingCategory::Style => data::Fault::Style,
        FindingCategory::Translation => data::Fault::Translation,
    }
}

pub(super) fn need(need: Need) -> (data::Trouble, data::Remedy) {
    use data::{Remedy, Trouble};
    match need {
        Need::Approval => (Trouble::Approval, Remedy::SeePrice),
        Need::Budget => (Trouble::Budget, Remedy::SeePrice),
        Need::Credit => (Trouble::Credit, Remedy::TopUp),
        Need::SignIn => (Trouble::SignIn, Remedy::SignIn),
        Need::Model => (Trouble::Model, Remedy::ChooseAi),
        Need::Folder => (Trouble::Folder, Remedy::FindFolder),
        Need::MapPack => (Trouble::MapPack, Remedy::FindPack),
        // Looked at anew, it is translated from what it was before.
        Need::Version => (Trouble::Version, Remedy::CheckAgain),
        Need::Nothing => (Trouble::Nothing, Remedy::OtherPack),
        Need::Batch => (Trouble::Batch, Remedy::Resume),
        Need::Disk => (Trouble::Disk, Remedy::CheckAgain),
        Need::Trouble => (Trouble::Trouble, Remedy::Resume),
    }
}

pub(super) fn hold(hold: Hold) -> data::Hold {
    match hold {
        Hold::Game => data::Hold::Game,
        Hold::World => data::Hold::World,
        Hold::GameUnsure => data::Hold::GameUnsure,
        Hold::Folder => data::Hold::Folder,
        Hold::Network => data::Hold::Network,
        Hold::Site => data::Hold::Site,
        Hold::Name => data::Hold::Name,
        Hold::Busy => data::Hold::Busy,
    }
}

/// `is_cut_off`: nobody can be reached, and not only its AI.
pub(super) fn waits(why: WaitsFor, is_cut_off: bool) -> data::Wait {
    match why {
        WaitsFor::Limit => data::Wait::Limit,
        WaitsFor::Network if is_cut_off => data::Wait::Network,
        WaitsFor::Network => data::Wait::Silent,
        WaitsFor::Retry => data::Wait::Retry,
    }
}

/// The same two for wherever the pack stands.
pub(super) fn waits_for(why: WaitsFor, is_cut_off: bool) -> Wait {
    match why {
        WaitsFor::Limit => Wait::Limit,
        WaitsFor::Network if is_cut_off => Wait::Network,
        WaitsFor::Network => Wait::Silent,
        WaitsFor::Retry => Wait::Retry,
    }
}

pub(super) fn needs(need: Need) -> moru_frame::Need {
    use moru_frame::Need as Shown;
    match need {
        Need::Approval | Need::Budget => Shown::Budget,
        Need::Credit => Shown::Credit,
        Need::SignIn => Shown::SignIn,
        Need::Model => Shown::Model,
        Need::Folder | Need::MapPack => Shown::Folder,
        // Nothing is left of it in the version that is here now.
        Need::Version | Need::Nothing => Shown::Version,
        Need::Disk => Shown::Disk,
        Need::Batch | Need::Trouble => Shown::Trouble,
    }
}

/// The part of a job a request belongs to.
pub(super) fn part(stage: WorkerStage) -> data::Part {
    match stage {
        WorkerStage::Pictures => data::Part::Pictures,
        WorkerStage::Brief => data::Part::Brief,
        WorkerStage::Terms => data::Part::Terms,
        WorkerStage::Review | WorkerStage::Merge => data::Part::Review,
        WorkerStage::Redo => data::Part::Redo,
        WorkerStage::Translate
        | WorkerStage::Missing
        | WorkerStage::Refine
        | WorkerStage::Unchanged
        | WorkerStage::Rules => data::Part::Translate,
    }
}

/// Who pays when this AI answers.
pub(super) fn payer(provider: &str, found: &[AiConnection]) -> data::Payer {
    let row = found.iter().find(|row| row.provider == provider);
    let kind = match row.map(|row| row.kind) {
        Some(AiKind::Local) => data::PayerKind::Free,
        _ if LOCAL.contains(&provider) => data::PayerKind::Free,
        Some(AiKind::Plan) => data::PayerKind::Plan,
        None if is_account(provider) => data::PayerKind::Plan,
        Some(AiKind::Key) if provider == CLAUDE_CODE => data::PayerKind::Organization,
        Some(AiKind::Key) | None => data::PayerKind::Key,
    };
    data::Payer {
        kind,
        provider: ai(provider),
        account: row.and_then(|row| row.account.clone()).map(Into::into),
    }
}

/// What is left of a quote to pay, as the likely sum with room to both sides.
pub(super) fn cost(quote: &Quote, payer: data::Payer) -> data::Cost {
    let left = quote.cap_usd.map(|cap| cap - quote.spent_usd);
    let within = |usd: f64| left.map_or(usd, |left| usd.min(left));
    data::Cost {
        payer: match quote.pays {
            Pays::Nothing => data::Payer {
                kind: data::PayerKind::Free,
                ..payer
            },
            Pays::Money if matches!(payer.kind, data::PayerKind::Plan | data::PayerKind::Free) => {
                data::Payer {
                    kind: data::PayerKind::Key,
                    provider: "API".into(),
                    account: None,
                }
            }
            Pays::Plan | Pays::Money => payer,
        },
        usd: quote
            .expected_usd
            .map(|usd| data::Span(within(usd * 0.8), within(usd * 1.3))),
        cap: quote.cap_usd,
        share: None,
        unpriced: quote.unpriced.clone().map(Into::into),
    }
}

/// What a button with this quote on it agrees to.
pub(super) fn price(quote: &Quote) -> translator::SeenPrice {
    translator::SeenPrice {
        cap_usd: quote.cap_usd,
        unpriced: quote.unpriced.is_some(),
    }
}

pub(super) fn minutes(minutes: Option<(f64, f64)>) -> Option<data::Span> {
    minutes.map(|(low, high)| data::Span(low, high))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_code_in_front_is_a_code() {
        for (error, code) in [
            ("folder-gone: C:\\packs\\a", "folder-gone"),
            ("disk-full: ", "disk-full"),
            ("Another native dialog is open.", "failed"),
            ("No: that is a word", "failed"),
            ("a: too short", "failed"),
            ("-gone: no", "failed"),
            ("C:\\packs: access denied", "failed"),
        ] {
            assert_eq!(problem(error).code, code, "{error}");
            assert_eq!(problem(error).detail, error);
        }
    }

    #[test]
    fn a_loader_goes_by_its_name_and_its_own_version() {
        for (raw, said) in [
            ("neoforge-21.1.172", "NeoForge 21.1.172"),
            ("1.20.1-forge-47.2.0", "Forge 47.2.0"),
            ("fabric-loader-0.15.11-1.20.1", "Fabric 0.15.11"),
            ("Quilt", "Quilt"),
            ("LiteLoader 1.12", "LiteLoader 1.12"),
        ] {
            assert_eq!(loader(raw).as_deref(), Some(said));
        }
    }

    #[test]
    fn paid_supporting_roles_are_not_shown_as_included_in_a_subscription() {
        let quote = Quote {
            lines: 12,
            remembered: 0,
            pays: Pays::Money,
            expected_usd: Some(0.4),
            cap_usd: Some(1.2),
            spent_usd: 0.,
            unpriced: None,
            minutes: None,
            parts: Vec::new(),
            asks_first: true,
            sees: true,
        };
        let shown = cost(&quote, payer("openai-codex", &[]));
        assert_eq!(shown.payer.kind, data::PayerKind::Key);
        assert_eq!(shown.payer.provider, "API");
        assert_eq!(shown.usd, Some(data::Span(0.4 * 0.8, 0.4 * 1.3)));
        assert_eq!(shown.cap, Some(1.2));
    }

    #[test]
    fn a_quote_never_says_more_than_its_cap_leaves() {
        let quote = Quote {
            lines: 10,
            remembered: 0,
            pays: Pays::Money,
            expected_usd: Some(1.),
            cap_usd: Some(1.5),
            spent_usd: 0.6,
            unpriced: None,
            minutes: None,
            parts: Vec::new(),
            asks_first: false,
            sees: true,
        };
        let cost = cost(&quote, payer("openrouter", &[]));
        assert_eq!(cost.usd, Some(data::Span(0.8, 0.9)));
        assert_eq!(cost.payer.kind, data::PayerKind::Key);
        assert_eq!(cost.payer.provider, "OpenRouter");
    }
}
