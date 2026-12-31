//! What there is no window to say it in, so the system does: that none can be opened, and that another moru doesn't answer.

use moru_engine::{Ground, Kept, chosen_before};
use moru_frame::{Language, Word};

use crate::alone::Question;

#[cfg(not(windows))]
mod programs;
#[cfg(windows)]
mod windows;

#[cfg(not(windows))]
use programs::{ask, show};
#[cfg(windows)]
use windows::{ask, show};

const NONE: Word = Word("모루 창을 열지 못했어요", "moru couldn’t open its window");
const HANGS: Word = Word(
    "모루가 응답하지 않아요. 끝내고 다시 켤까요?",
    "moru isn’t responding. End it and start it again?",
);
const END: Word = Word("끝내고 다시 켜기", "End and start again");
const WAIT: Word = Word("기다리기", "Wait");
const STAYS: Word = Word("모루를 끝내지 못했어요", "moru couldn’t be ended");
const RESTART: Word = Word(
    "컴퓨터를 다시 켠 다음 모루를 열어 주세요",
    "Restart the computer, then open moru",
);

/// Comes back once it was read.
pub fn no_window(why: &str) {
    let words = say(NONE);
    eprintln!("{words}: {why}");
    // A box runs a loop of its own, and the thread that ends here may be in the middle of the program's.
    let why = why.to_owned();
    std::thread::spawn(move || show(words, &why)).join().ok();
}

/// Whether the moru that is there and doesn't answer shall end. None when nothing here can ask.
pub fn to_end() -> Option<impl Question> {
    ask(say(HANGS), say(END), say(WAIT))
}

/// It was to end, and didn't.
pub fn not_ended() {
    show(say(STAYS), say(RESTART));
}

/// The clock can't measure another program's window.
#[cfg(feature = "frames")]
pub fn another_runs() {
    show(
        say(Word(
            "모루가 켜져 있어서 시간을 재지 못했어요",
            "moru is running, so nothing was measured",
        )),
        say(Word(
            "모루를 닫은 다음 moru-clock을 다시 켜 주세요",
            "Close moru, then start moru-clock again",
        )),
    );
}

/// In the language that was chosen for the program, which may not have begun to speak yet.
fn say(word: Word) -> &'static str {
    let chosen = Kept::read(&Ground::root()).now().language;
    match crate::speaks(chosen.or_else(|| chosen_before().language)) {
        Language::Korean => word.0,
        Language::English => word.1,
    }
}
