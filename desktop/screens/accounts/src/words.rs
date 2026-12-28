//! What this screen says.

use moru_frame::Word;

use crate::data::Refusal;

/// As Mojang wants it said, in these words.
pub const LEGAL: &str =
    "NOT AN OFFICIAL MINECRAFT PRODUCT. NOT APPROVED BY OR ASSOCIATED WITH MOJANG OR MICROSOFT.";

pub const ACCOUNTS: Word = Word("계정", "Accounts");
/// Once there is somebody to choose from.
pub const PICK: Word = Word(
    "마인크래프트를 켤 때 쓸 계정을 골라요",
    "Choose how to sign in to Minecraft",
);
pub const ADD: Word = Word("Microsoft 계정 추가하기", "Add Microsoft account");
pub const MICROSOFT: Word = Word("Microsoft 로그인", "Microsoft sign-in");
/// As long as nobody can sign in here.
pub const ONLY_OFFICIALLY: Word = Word("공식 런처로 켜요", "Play through the official launcher");
pub const OFFICIALLY: Word = Word("공식 런처로 켜기", "Use the official launcher");
pub const OFFICIAL_IS: Word = Word(
    "플레이를 누르면 Minecraft Launcher가 열려요. 로그인은 그 창에서 해 주세요.",
    "Play opens Minecraft Launcher. Sign in there to play.",
);
pub const PICK_THERE: Word = Word(
    "공식 런처에서 계정 고르기",
    "Choose an account in the official launcher",
);
pub const IN_USE: Word = Word("이 계정으로 게임을 켜요", "Used to launch the game");
pub const SWITCH: Word = Word("이 계정 쓰기", "Use this account");
pub const OFFLINE_TOO: Word = Word("인터넷이 없어도 플레이할 수 있어요", "You can play offline");
pub const SIGNED_OUT: Word = Word(
    "다시 로그인하면 쓸 수 있어요",
    "Sign in again to use this account",
);
pub const AGAIN: Word = Word("다시 로그인하기", "Sign in again");
pub const SIGN_OUT: Word = Word("로그아웃", "Sign out");

pub const GOES_ON_THERE: Word = Word(
    "브라우저에서 로그인을 마쳐 주세요",
    "Finish signing in in your browser",
);
pub const LOOKS_FOR_GAME: Word = Word(
    "이 계정으로 마인크래프트를 플레이할 수 있는지 확인하고 있어요",
    "Checking whether you can play Minecraft with this account",
);
pub const WITH_CODE: Word = Word("코드로 로그인하기", "Use a sign-in code");
pub const ENTER_CODE: Word = Word(
    "브라우저에서 아래 코드를 입력해 주세요",
    "Enter this code in your browser",
);
pub const COPY: Word = Word("코드 복사하기", "Copy code");
pub const COPIED: Word = Word("복사했어요", "Copied");
pub const OPEN_ENTRY: Word = Word("입력하는 곳 열기", "Open code entry page");
pub const STOP: Word = Word("그만두기", "Stop");
pub const FAMILY: Word = Word("가족 그룹 열기", "Open family settings");

pub const MORU: Word = Word("moru.gg 계정", "moru.gg account");
pub const TO_SHARE: Word = Word(
    "내 이름으로 번역을 올리고 리뷰를 쓸 때만 써요",
    "Only used to publish translations and write reviews under your name",
);
pub const WITH_DISCORD: Word = Word("Discord로 로그인", "Sign in with Discord");
/// While the page somebody signs in on is open.
pub const IN_BROWSER: Word = Word(
    "브라우저에서 Discord 로그인을 마쳐 주세요",
    "Finish signing in to Discord in your browser",
);

pub const KEYCHAIN: Word = Word(
    "컴퓨터의 암호 저장소가 잠겨 있는지 확인해 주세요",
    "Check whether your computer’s keychain is locked",
);

/// What went wrong, and what can be done about it.
pub fn refusal(why: Refusal) -> (Word, Word) {
    let again = Word(
        "다시 로그인하거나 공식 런처를 열어 보세요",
        "Try signing in again or open the official launcher",
    );
    let another = Word(
        "다른 Microsoft 계정으로 로그인해 보세요",
        "Try signing in with a different Microsoft account",
    );
    let officially = Word(
        "공식 런처로 플레이해 보세요",
        "Try playing through the official launcher",
    );
    let at_xbox = Word(
        "먼저 xbox.com에 로그인해 주세요",
        "Sign in at xbox.com first",
    );
    match why {
        Refusal::Minor => (
            Word(
                "미성년자 계정은 보호자가 가족 그룹에 넣어야 로그인돼요",
                "Child accounts need a family group to sign in",
            ),
            Word(
                "공식 런처로는 지금 바로 게임을 켤 수 있어요",
                "Ask a parent to add you, or use the official launcher now",
            ),
        ),
        Refusal::NoGame => (
            Word(
                "이 계정에서 마인크래프트를 찾지 못했어요",
                "We couldn’t find Minecraft on this account",
            ),
            another,
        ),
        Refusal::NoName => (
            Word(
                "아직 게임에서 쓸 이름이 없어요",
                "You haven’t chosen a player name yet",
            ),
            Word(
                "공식 런처에서 이름을 정해 주세요",
                "Choose a name in the official launcher",
            ),
        ),
        Refusal::NotYet => (
            Word(
                "지금은 공식 런처로만 플레이할 수 있어요",
                "For now, you can only play through the official launcher",
            ),
            Word(
                "모루의 Microsoft 로그인은 Mojang의 승인을 기다리고 있어요",
                "Mojang hasn’t approved Microsoft sign-in for moru yet",
            ),
        ),
        Refusal::Age => (
            Word(
                "로그인하려면 먼저 나이를 확인해야 해요",
                "You need to verify your age to sign in",
            ),
            officially,
        ),
        Refusal::Guardian => (
            Word(
                "보호자가 아직 온라인 플레이를 허용하지 않았어요",
                "A parent hasn’t allowed online play yet",
            ),
            Word(
                "보호자에게 가족 그룹에서 허용해 달라고 해 주세요",
                "Ask a parent to allow it in your family settings",
            ),
        ),
        Refusal::NoXbox => (
            Word(
                "아직 Xbox 프로필이 없어요",
                "You don’t have an Xbox profile yet",
            ),
            at_xbox,
        ),
        Refusal::Terms => (
            Word(
                "로그인하려면 Xbox 약관에 동의해야 해요",
                "You need to accept the Xbox terms to sign in",
            ),
            at_xbox,
        ),
        Refusal::Country => (
            Word(
                "이 계정의 지역에서는 Xbox를 쓸 수 없어요",
                "Xbox isn’t available in this account’s region",
            ),
            another,
        ),
        Refusal::Banned => (
            Word(
                "이 계정은 Xbox 이용이 정지됐어요",
                "Xbox has suspended this account",
            ),
            another,
        ),
        Refusal::Suspended => (
            Word(
                "이 계정은 마인크래프트 이용이 정지됐어요",
                "This account is suspended from Minecraft",
            ),
            another,
        ),
        Refusal::TooOften => (
            Word(
                "짧은 시간에 로그인을 여러 번 시도했어요",
                "There were too many sign-in attempts in a short time",
            ),
            Word(
                "몇 분 뒤에 다시 로그인해 주세요",
                "Try signing in again in a few minutes",
            ),
        ),
        Refusal::Unkept => (
            Word(
                "이 컴퓨터에 로그인 정보를 저장하지 못했어요",
                "We couldn’t save your sign-in details on this computer",
            ),
            KEYCHAIN,
        ),
        Refusal::Offline => (
            Word(
                "인터넷 연결을 확인해 주세요",
                "Check your internet connection",
            ),
            again,
        ),
        Refusal::TooLate => (
            Word(
                "로그인할 시간이 지났어요",
                "Time ran out before you finished signing in",
            ),
            again,
        ),
        Refusal::Broken => (
            Word(
                "로그인을 마치지 못했어요",
                "We couldn’t finish signing you in",
            ),
            again,
        ),
    }
}
