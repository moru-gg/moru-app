//! What the rows about starting a game say.

use gpui::{App, SharedString};

use crate::{Word, is_korean};

pub const ADD: Word = Word("추가하기", "Add");
pub const REMOVE: Word = Word("지우기", "Remove");
pub const OPTIONAL: Word = Word("비워 둬도 돼요", "Optional");

pub const WINDOW: Word = Word("게임 창", "Game window");
pub const WINDOW_FOR: Word = Word(
    "게임을 켤 때 창 크기를 정해요",
    "Choose the window size at launch",
);
pub const PLAIN: Word = Word("게임에서 정한 대로", "Game default");
pub const SIZED: Word = Word("크기 정하기", "Custom size");
pub const FULL: Word = Word("전체 화면", "Fullscreen");
pub const WIDTH: Word = Word("너비", "Width");
pub const HEIGHT: Word = Word("높이", "Height");

pub const OFFICIAL: Word = Word(
    "공식 런처는 전체 화면, 명령, 환경 변수를 쓰지 않아요",
    "The official launcher ignores fullscreen, commands and variables",
);

pub const ARGS: Word = Word("JVM 인자", "JVM arguments");
pub const ARGS_FOR: Word = Word(
    "자바가 램을 쓰는 방식을 조정해요",
    "Tune how Java manages memory",
);

pub fn refused(why: &str, cx: &App) -> SharedString {
    match is_korean(cx) {
        true => format!("자바가 이대로는 켜지지 않아요: {why}"),
        false => format!("Java won’t start like this: {why}"),
    }
    .into()
}

pub const BEFORE: Word = Word("켜기 전 명령", "Before launch");
pub const BEFORE_FOR: Word = Word(
    "게임을 켜기 전에 실행할 명령을 적어요",
    "Run a command before the game starts",
);
pub const AFTER: Word = Word("끈 뒤 명령", "After exit");
pub const AFTER_FOR: Word = Word(
    "게임이 끝난 뒤 백업 같은 일을 실행해요",
    "Run a task such as a backup when the game closes",
);
/// They are the same in every launcher that has them.
pub const KNOWN: &str =
    "$INST_NAME  $INST_ID  $INST_DIR  $INST_MC_DIR  $INST_JAVA  $INST_JAVA_ARGS";

pub const VARIABLES: Word = Word("환경 변수", "Environment variables");
pub const VARIABLES_FOR: Word = Word(
    "게임이 시작할 때 읽을 이름과 값을 정해요",
    "Set names and values for the game to read at launch",
);
pub const NAME: Word = Word("이름", "Name");
pub const VALUE: Word = Word("값", "Value");
