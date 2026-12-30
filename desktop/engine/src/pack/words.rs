//! What is said on a pack's page that the screen doesn't know the words for.

use gpui::SharedString;
use jiff::{Timestamp, ZonedDateTime, tz::TimeZone};
use moru_frame::{
    Both, Word,
    words::{object, toward},
};
use moru_launcher::Problem;
use moru_pack::data::Kind;

pub const JAVA_IS_GONE: Word = Word(
    "골라 둔 자바가 없어졌어요. 게임에 맞는 자바로 켜요.",
    "The Java you chose is gone. The game starts with its own.",
);
pub const DUPLICATED: Word = Word("모드팩을 복제했어요", "We duplicated the modpack");
pub const BACKUP_STOPPED: Word = Word(
    "백업을 그만뒀어요. 월드는 그대로예요.",
    "Backup stopped. Your world hasn’t changed.",
);
pub const NO_ROOM_TO_BACK_UP: Word = Word(
    "공간이 모자라 백업하지 못했어요. 지금 월드는 그대로예요.",
    "There isn’t enough space for a backup. Your current world hasn’t changed.",
);
pub const COPY: Word = Word("복사본", "copy");

pub const SAME_VERSION: Word = Word(
    "이미 쓰고 있는 버전이에요",
    "You’re already using this version",
);

fn both(ko: impl Into<SharedString>, en: impl Into<SharedString>) -> Both {
    Both {
        ko: ko.into(),
        en: en.into(),
    }
}

pub const AFTER_THE_BACKUP: Word = Word(
    "백업이 끝나면 할 수 있어요",
    "Wait for the backup to finish",
);
pub const STOPPED_MODS_STAY: Word = Word(
    "백업을 그만뒀어요. 모드는 그대로예요.",
    "Backup stopped. Your mods haven’t changed.",
);
pub const NO_ROOM_MODS_STAY: Word = Word(
    "공간이 모자라 월드를 백업하지 못했어요. 모드는 그대로예요.",
    "There isn’t enough space to back up your worlds. Your mods haven’t changed.",
);
pub const STOPPED_VERSION_STAYS: Word = Word(
    "백업을 그만뒀어요. 버전은 그대로예요.",
    "Backup stopped. The version hasn’t changed.",
);
pub const NO_ROOM_VERSION_STAYS: Word = Word(
    "공간이 모자라 월드를 백업하지 못했어요. 버전은 그대로예요.",
    "There isn’t enough space to back up your worlds. The version hasn’t changed.",
);

pub const STOPPED_LOADER_STAYS: Word = Word(
    "백업을 그만뒀어요. 모드 로더는 그대로예요.",
    "Backup stopped. Your mod loader hasn’t changed.",
);
pub const NO_ROOM_LOADER_STAYS: Word = Word(
    "공간이 모자라 월드를 백업하지 못했어요. 모드 로더는 그대로예요.",
    "There isn’t enough space to back up your worlds. Your mod loader hasn’t changed.",
);

/// 「모드 로더를 Forge로 바꿨어요. 월드는 백업해 뒀어요.」
pub fn has_loader(name: &str, are_kept: bool) -> Both {
    let ko = format!("모드 로더를 {name}{} 바꿨어요", toward(name));
    safely(ko, format!("Switched to {name}"), are_kept)
}

/// The same with what it means for the worlds, where they were backed up first.
fn safely(ko: String, en: String, are_kept: bool) -> Both {
    match are_kept {
        true => both(
            format!("{ko}. 월드는 백업해 뒀어요."),
            format!("{en}. Your worlds are backed up."),
        ),
        false => both(ko, en),
    }
}

/// 「Mine and Slash 모드를 껐어요. 월드는 백업해 뒀어요.」
pub fn have_gone(kind: Kind, names: &[SharedString], is_removed: bool, are_kept: bool) -> Both {
    let (does, did) = match is_removed {
        true => ("지웠어요", "Deleted"),
        false => ("껐어요", "Disabled"),
    };
    let (what, whats) = match kind {
        Kind::Mods => ("모드", "mods"),
        _ => ("파일", "files"),
    };
    let (ko, en) = match names {
        [name] => (
            format!("{name} {what}{} {does}", object(what)),
            format!("{did} {name}"),
        ),
        names => {
            let count = names.len();
            (
                format!("{what} {count}개를 {does}"),
                format!("{did} {count} {whats}"),
            )
        }
    };
    safely(ko, en, are_kept)
}

/// 「Prominence II 모드팩을 지웠어요」
pub fn in_the_trash(name: &str) -> Both {
    both(
        format!("{name} 모드팩을 지웠어요"),
        format!("Deleted {name}"),
    )
}

pub fn all_worlds() -> Both {
    both("전체 월드", "All worlds")
}

/// 「보스 실험장을 백업했어요」
pub fn backed_up(world: &str) -> Both {
    both(
        format!("{world}{} 백업했어요", object(world)),
        format!("Backed up {world}"),
    )
}

/// 「2026-12-26 16:30 백업으로 되돌렸어요」
pub fn restored(made: &str) -> Both {
    both(
        format!("{made} 백업으로 되돌렸어요"),
        format!("Restored the backup from {made}"),
    )
}

pub fn problem(problem: &Problem) -> Both {
    match problem {
        Problem::Broken => both("파일이 깨졌어요", "The file is damaged"),
        Problem::OtherLoader => both("모드 로더가 안 맞아요", "For another mod loader"),
        Problem::Missing(needs) => {
            let first = needs.first().map_or("", |need| &need.id);
            let (more, besides) = match needs.len().saturating_sub(1) {
                0 => Default::default(),
                more => (format!(" 외 {more}개"), format!(" and {more} more")),
            };
            both(
                format!("필요한 모드가 빠졌어요 ({first}{more})"),
                format!("A required mod is missing ({first}{besides})"),
            )
        }
        Problem::Twice => both("같은 모드가 두 개예요", "Added twice"),
    }
}

fn local(at: u64) -> ZonedDateTime {
    let at = i64::try_from(at).ok();
    let at = at.and_then(|at| Timestamp::from_millisecond(at).ok());
    at.unwrap_or_default().to_zoned_datetime(TimeZone::system())
}

/// 「2026-12-26」, by the clock on the wall.
pub fn day(at: u64) -> SharedString {
    local(at).strftime("%Y-%m-%d").to_string().into()
}

/// 「2026-12-26 14:20」
pub fn moment(at: u64) -> SharedString {
    local(at).strftime("%Y-%m-%d %H:%M").to_string().into()
}

/// `off` are mods added since that don't run in the version there was before.
pub fn back_to(version: &str, off: usize) -> Both {
    match off {
        0 => both(
            format!("{version} 버전으로 되돌렸어요"),
            format!("You’re back on {version}"),
        ),
        off => both(
            format!("{version} 버전으로 되돌리고 맞지 않는 모드 {off}개를 껐어요"),
            format!("We switched back to {version} and turned off {off} of your mods"),
        ),
    }
}

pub fn new_pack(name: &str) -> Both {
    both(
        format!("{name} 모드팩을 따로 준비하고 있어요"),
        format!("We’re setting up {name} as a separate modpack"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_moment_is_as_long_as_it_is_drawn() {
        assert_eq!(day(1_798_206_763_595).len(), "2026-12-26".len());
        assert_eq!(moment(1_798_206_763_595).len(), "2026-12-26 14:20".len());
        // Nothing breaks on a file from nowhere.
        assert_eq!(day(u64::MAX).len(), "1970-01-01".len());
    }
}
