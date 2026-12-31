//! What the engine has to say itself: why something didn't work, and what would help.

use gpui::{App, SharedString};
use moru_frame::{Both, Folder, NoCurseForge, Word, is_korean};
use moru_launcher::{AccountError, Error, Site, Unfit};

use crate::{Waits, accounts::refused, play::NoStart};

pub const WITHOUT_MANGCHI: Word = Word(
    "망치 모드를 넣지 못해 번역이 안 보일 수 있어요",
    "Mangchi couldn’t be added, so translations may not show",
);
/// Also of a game that is starting: it began without the answer.
pub const MANGCHI_COMES: Word = Word(
    "다음에 켤 때부터 망치 모드를 써요",
    "Mangchi will be used the next time you launch",
);
pub const NO_MANGCHI: Word = Word("망치 모드를 넣지 않아요", "Mangchi won’t be added");
pub const TAKEN_OUT_AT_ONCE: Word = Word(
    "게임에서 바로 되돌렸어요",
    "Reverted in the game right away",
);
pub const TAKEN_OUT: Word = Word("번역을 되돌렸어요", "Translation undone");
pub const SHORTCUT: Word = Word(
    "바탕화면에 바로가기를 만들었어요",
    "We added a shortcut to your desktop",
);
pub const DOWNLOAD_STOPPED: Word = Word("받기를 그만뒀어요", "Download stopped");
pub const NO_SUCH_PACK: Word = Word("이미 지운 모드팩이에요", "This modpack was deleted");
pub const MOVING: Word = Word(
    "모드팩 폴더를 다 옮기면 켤 수 있어요",
    "You can play once the modpack folder has moved",
);
pub const JOINED: Word = Word("로그인을 마쳤어요", "Signed in");
pub const LEFT: Word = Word("moru.gg에서 로그아웃했어요", "Signed out of moru.gg");
pub const NOT_JOINED: Word = Word(
    "moru.gg에 연결하지 못했어요",
    "We couldn’t connect to moru.gg",
);
pub const NOT_LEFT: Word = Word(
    "계정 설정을 바꾸지 못했어요",
    "We couldn’t change your account settings",
);
/// 「Google AI Studio 연결을 끊었어요」
pub fn disconnected(ai: &str, cx: &App) -> SharedString {
    both(
        format!("{ai} 연결을 끊었어요"),
        format!("Disconnected {ai}"),
    )
    .say(cx)
}

pub fn connected_again(ai: &str, cx: &App) -> SharedString {
    both(
        format!("{ai}에 다시 연결했어요"),
        format!("Reconnected to {ai}"),
    )
    .say(cx)
}

pub const NO_OFFICIAL: Word = Word(
    "공식 런처를 찾지 못했어요",
    "We couldn’t find the official launcher",
);
const SIGN_IN_AGAIN: Word = Word(
    "Microsoft 계정에 다시 로그인해 주세요",
    "Sign in to your Microsoft account again",
);
const OFFLINE: Word = Word("인터넷에 연결되지 않았어요", "You’re offline");
const COMING: Word = Word("아직 파일을 받고 있어요", "Files are still downloading");
const RUNS: Word = Word("게임이 켜져 있어요", "The game is running");
const NO_ROOM: Word = Word("저장 공간이 모자라요", "There isn’t enough disk space");
const BLOCKED: Word = Word(
    "직접 받아야 하는 파일이 있어요",
    "You’ll need to download some files yourself",
);
const STOPPED: Word = Word("그만뒀어요", "Stopped");
const BUSY: Word = Word(
    "사이트가 붐벼요. 잠시 뒤 다시 해 보세요.",
    "The site is busy. Try again in a moment.",
);
const BROKEN: Word = Word("받은 파일이 깨졌어요", "A downloaded file is damaged");
const UNREADABLE: Word = Word("파일을 읽지 못했어요", "We couldn’t read the file");
const NO_VERSION: Word = Word(
    "맞는 버전을 찾지 못했어요",
    "We couldn’t find a compatible version",
);
const NO_ACCESS: Word = Word(
    "이 사이트에서는 아직 받을 수 없어요",
    "moru can’t download from this site yet",
);
const ELSEWHERE: Word = Word(
    "다른 런처의 모드팩이에요. 복제한 뒤 복사본을 바꿔 주세요.",
    "It’s another launcher’s modpack. Edit a copy instead.",
);
pub const DOES_NOT_RUN: Word = Word(
    "새 버전이 여기서 켜지지 않아 지금 버전을 그대로 뒀어요",
    "The new version won’t run here, so we kept yours",
);
const NO_LOADER: Word = Word(
    "모드 로더를 준비하지 못했어요",
    "We couldn’t set up the mod loader",
);

pub(crate) fn both(ko: impl Into<SharedString>, en: impl Into<SharedString>) -> Both {
    Both {
        ko: ko.into(),
        en: en.into(),
    }
}

pub fn site(site: Site) -> &'static str {
    match site {
        Site::Modrinth => "Modrinth",
        Site::CurseForge => "CurseForge",
        Site::Ftb => "FTB",
        Site::File => "",
    }
}

/// What people call whoever has this site.
pub(crate) fn name_of(host: &str) -> Option<&'static str> {
    let named = [
        ("minecraftforge.net", "Forge"),
        ("neoforged.net", "NeoForge"),
        ("fabricmc.net", "Fabric"),
        ("quiltmc.org", "Quilt"),
        ("mojang.com", "Mojang"),
        ("minecraft.net", "Mojang"),
        ("modrinth.com", "Modrinth"),
        ("forgecdn.net", "CurseForge"),
        ("curseforge.com", "CurseForge"),
    ];
    let is_of = |site: &str| {
        let above = host.strip_suffix(site);
        above.is_some_and(|above| above.is_empty() || above.ends_with('.'))
    };
    let mut named = named.into_iter();
    named.find(|(site, _)| is_of(site)).map(|(_, name)| name)
}

/// Why CurseForge gave nothing. None for what may go wrong with any site.
pub fn no_curseforge(error: &Error) -> Option<NoCurseForge> {
    match error {
        Error::NoAccess { .. } | Error::KeyRefused { .. } => Some(NoCurseForge::Closed),
        Error::TooOften { .. } => Some(NoCurseForge::Busy),
        Error::Offline { .. } | Error::NoAnswer { .. } => Some(NoCurseForge::Silent),
        Error::Gone { .. } => Some(NoCurseForge::Gone),
        _ => None,
    }
}

/// 「Modrinth가 답하지 않아요」
pub fn no_answer(who: &str, cx: &App) -> SharedString {
    both(
        format!("{who}가 답하지 않아요"),
        format!("{who} isn't answering"),
    )
    .say(cx)
}

/// 「Forge 서버가 답하지 않아요」
pub(crate) fn no_server(who: &str, cx: &App) -> SharedString {
    both(
        format!("{who} 서버가 답하지 않아요"),
        format!("The {who} server isn’t answering"),
    )
    .say(cx)
}

/// Short, for the line at the bottom of the window. What it is exactly is in the log.
pub fn error(error: &Error, cx: &App) -> SharedString {
    log::warn!("{error}");
    why(error, cx)
}

/// The same without the log, for what is asked over and over while it is on the screen.
pub fn why(error: &Error, cx: &App) -> SharedString {
    match error {
        Error::Offline { .. } => OFFLINE.say(cx),
        Error::NoAnswer { file, .. } => both(
            format!("받는 곳이 답하지 않아 {file} 파일을 받지 못했어요"),
            format!("The source isn’t answering, so {file} couldn’t be downloaded"),
        )
        .say(cx),
        Error::Coming => COMING.say(cx),
        Error::Running { .. } => RUNS.say(cx),
        Error::DiskFull { .. } => NO_ROOM.say(cx),
        Error::Blocked { .. } => BLOCKED.say(cx),
        Error::Open { program } => both(
            format!("먼저 {program} 창을 닫아 주세요"),
            format!("Close {program} first"),
        )
        .say(cx),
        Error::Refused { status, .. } => both(
            format!("사이트에서 파일 요청을 거절했어요 ({status})"),
            format!("The site declined the file request ({status})"),
        )
        .say(cx),
        Error::File { path, .. } => {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            both(
                format!("{name} 파일을 저장하지 못했어요"),
                format!("We couldn’t save {name}"),
            )
            .say(cx)
        }
        Error::Cancelled => STOPPED.say(cx),
        Error::Busy { .. } => BUSY.say(cx),
        Error::WrongFile { .. } => BROKEN.say(cx),
        Error::Unreadable { .. } => UNREADABLE.say(cx),
        Error::NoVersion { .. } => NO_VERSION.say(cx),
        Error::Gone { files, names } => gone(*files, names).say(cx),
        Error::UnfitJava { has, needs, why } => unfit(*why, *has, Some(*needs)).say(cx),
        Error::JavaRefused { said } => both(
            format!("자바가 이렇게는 켜지지 않아요: {}", first_line(said)),
            format!("Java won't start like this: {}", first_line(said)),
        )
        .say(cx),
        Error::TooMuchMemory { wants_mb, has_mb } => both(
            format!(
                "이 컴퓨터의 램은 {}GB예요. {}GB보다 낮춰 주세요.",
                gigabytes(*has_mb),
                gigabytes(*wants_mb)
            ),
            format!(
                "This computer has {}GB of memory. Set less than {}GB.",
                gigabytes(*has_mb),
                gigabytes(*wants_mb)
            ),
        )
        .say(cx),
        Error::Errand {
            is_before, said, ..
        } => {
            let said = first_line(said);
            match is_before {
                true => both(
                    format!("켜기 전 명령이 끝나지 않아 게임을 켜지 않았어요: {said}"),
                    format!(
                        "The command before the start went wrong, so the game didn't start: {said}"
                    ),
                ),
                false => both(
                    format!("게임을 끈 뒤의 명령이 끝나지 않았어요: {said}"),
                    format!("The command after the game went wrong: {said}"),
                ),
            }
            .say(cx)
        }
        Error::NoAccess { .. } => NO_ACCESS.say(cx),
        Error::KeyRefused { .. } => NoCurseForge::Closed.say(cx),
        Error::TooOften { .. } => NoCurseForge::Busy.say(cx),
        Error::Elsewhere => ELSEWHERE.say(cx),
        Error::Installer { .. } => NO_LOADER.say(cx),
    }
}

/// Why a Java doesn't do for the version of the game.
pub fn unfit(why: Unfit, has: u32, needs: Option<u32>) -> Both {
    let needs = needs.map_or(String::new(), |needs| needs.to_string());
    match why {
        Unfit::TooOld => both(
            format!("지금은 자바 {has} 버전이에요. {needs} 버전부터 켤 수 있어요."),
            format!("You have Java {has}. The game needs Java {needs} or newer."),
        ),
        Unfit::TooNew => both(
            format!("자바 {has}로는 켤 수 없어요. 자바 {needs}로 켜야 해요."),
            format!("Java {has} is too new. It needs Java {needs}."),
        ),
        Unfit::Narrow => both(
            "32비트 자바라 램을 1.5GB까지만 써요",
            "It's a 32-bit Java, which can't use more than 1.5GB",
        ),
    }
}

/// Which files of a pack CurseForge doesn't have any more: how many, unless all their names are known.
fn gone(files: usize, names: &[String]) -> Both {
    const NAMED: usize = 3;
    if names.len() < files {
        return both(
            format!("CurseForge에서 지워진 파일이 {files}개 있어 설치할 수 없어요"),
            format!("This modpack can’t be installed: CurseForge has removed {files} of its files"),
        );
    }
    let first = names[..files.min(NAMED)].join(", ");
    let (ko, en) = match files.saturating_sub(NAMED) {
        0 => (String::new(), String::new()),
        more => (format!(" 외 {more}개"), format!(" and {more} more")),
    };
    both(
        format!("CurseForge에서 지워진 파일이 있어 설치할 수 없어요: {first}{ko}"),
        format!("This modpack can’t be installed: CurseForge has removed {first}{en}"),
    )
}

/// Of what a program said, without the rest that is for a bug report.
fn first_line(said: &str) -> &str {
    said.lines().next().unwrap_or_default()
}

pub const UNUSED_CLEARED: Word = Word("쓰지 않는 파일을 비웠어요", "Unused files cleared");

pub fn no_start(why: &NoStart, cx: &App) -> SharedString {
    match why {
        NoStart::Error(why) => error(why, cx),
        NoStart::NoOfficial | NoStart::Nobody(_) => NO_OFFICIAL.say(cx),
        NoStart::Account(why) => no_player(why).0.say(cx),
    }
}

/// Why an account can't play, and what can be done about it where that isn't said already.
pub fn no_player(why: &AccountError) -> (Word, Option<Word>) {
    if matches!(why, AccountError::NoAccount | AccountError::SignInAgain) {
        return (SIGN_IN_AGAIN, None);
    }
    let (what, then) = moru_accounts::refusal(refused(why).0);
    (what, Some(then))
}

/// 「AnvilWalker 계정으로 로그인했어요」
pub fn signed_in(name: &str, cx: &App) -> SharedString {
    both(
        format!("{name} 계정으로 로그인했어요"),
        format!("You’re signed in as {name}"),
    )
    .say(cx)
}

/// 「AnvilWalker 계정에서 로그아웃했어요」
pub fn signed_out(name: &str, cx: &App) -> SharedString {
    both(
        format!("{name} 계정에서 로그아웃했어요"),
        format!("Signed out of {name}"),
    )
    .say(cx)
}

/// Why a newer moru can't take this one's place now.
pub fn renews_after(waits: Waits, cx: &App) -> SharedString {
    match waits {
        Waits::Game => Word(
            "게임을 끄면 업데이트할 수 있어요",
            "You can update after you quit the game",
        ),
        Waits::Work => Word(
            "받기가 끝나면 업데이트할 수 있어요",
            "You can update when downloads finish",
        ),
        Waits::Translating => Word(
            "번역이 끝나면 업데이트할 수 있어요",
            "You can update when translation finishes",
        ),
        Waits::WorkAndTranslating => Word(
            "받기와 번역이 끝나면 업데이트할 수 있어요",
            "You can update when downloads and translation finish",
        ),
        Waits::All => Word(
            "게임을 끄고 작업이 끝나면 업데이트할 수 있어요",
            "You can update after you quit the game and your jobs finish",
        ),
    }
    .say(cx)
}

/// 「음악과 음반, Minecraft 1.21.1」
pub fn music_of(game: &str, cx: &App) -> SharedString {
    both(
        format!("음악과 음반, Minecraft {game}"),
        format!("Music and discs, Minecraft {game}"),
    )
    .say(cx)
}

/// 「COBBLEVERSE의 게임 폴더를 열었어요」
pub fn folder_is_open(pack: &str, folder: Folder, cx: &App) -> SharedString {
    let name = folder.say(cx);
    let words = match (folder, is_korean(cx)) {
        (Folder::Game, true) => format!("{pack}의 게임 폴더를 열었어요"),
        (Folder::Game, false) => format!("Opened the game folder for {pack}"),
        (_, true) => format!("{pack}에서 {name} 폴더를 열었어요"),
        (_, false) => format!("Opened the {name} folder for {pack}"),
    };
    words.into()
}

/// 「다운로드에 내보냈어요」
pub fn exported_to(folder: &str, cx: &App) -> SharedString {
    both(
        format!("{folder}에 내보냈어요"),
        format!("Exported to {folder}"),
    )
    .say(cx)
}

/// 「모드팩 5개를 가져왔어요」
pub fn brought_in(count: usize, cx: &App) -> SharedString {
    let packs = if count == 1 { "modpack" } else { "modpacks" };
    both(
        format!("모드팩 {count}개를 가져왔어요"),
        format!("Imported {count} {packs}"),
    )
    .say(cx)
}

fn gigabytes(mb: u32) -> u32 {
    (mb + 512) / 1024
}
