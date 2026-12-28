use gpui::{SharedString, TestAppContext};
use moru_frame::{Language, Place, words::init};

use super::{
    Jobs, Line,
    question::{Answer, Question, Said},
};
use crate::{
    data::{Act, Headway, Job, Problem, Status},
    sample::all_jobs,
    seat::{Seat, sit},
};

const PROMINENCE: &str = "job-prominence-2-fabric";

fn job(id: &str) -> Job {
    let all = all_jobs();
    all.iter().find(|job| job.id == *id).unwrap().clone()
}

/// The names on the cards, and in the first lines below them.
fn shown(seat: &Seat, lines: usize) -> (Vec<SharedString>, Vec<Option<SharedString>>) {
    let screen = seat.screen::<Jobs>();
    screen.read_with(&seat.cx, |screen, _| {
        let name = |job: &Job| job.id.clone();
        let cards = screen.on_cards().0.iter();
        let cards = cards.filter_map(|id| screen.job(id)).map(name).collect();
        let lines = screen.lines.iter().take(lines).map(|line| match line {
            Line::Job(at) => Some(name(&screen.jobs[*at])),
            Line::Gone => None,
        });
        (cards, lines.collect())
    })
}

#[gpui::test]
fn what_needs_somebody_comes_after_what_goes_on_by_itself(cx: &mut TestAppContext) {
    let of = |id: &str, status| Job {
        id: id.to_owned().into(),
        status,
        ..job(PROMINENCE)
    };
    // As the engine has them: the newest first. The one that waits longest has the next turn.
    let mut jobs = vec![
        of("paused", Status::Paused),
        of("done", Status::Done),
        of("second in line", Status::Queued),
        of("needs", Status::Needs),
        of("first in line", Status::Queued),
        of("stopped", Status::Stopped),
        of("runs", Status::Running),
    ];
    let newest = jobs[0].changed;
    for (ix, job) in jobs.iter_mut().enumerate() {
        job.changed = newest - std::time::Duration::from_secs(ix as u64 * 60);
    }
    let seat = sit(Place::Jobs, jobs.into(), cx);
    let (cards, lines) = shown(&seat, 9);
    assert_eq!(cards, ["runs", "needs", "first in line"]);
    // There is room for three cards. The others come first in the list, and what is through after them.
    let names = ["second in line", "paused", "done", "stopped"];
    assert_eq!(lines, names.map(|name| Some(name.into())));
}

#[gpui::test]
fn nothing_moves_whatever_becomes_of_the_jobs(cx: &mut TestAppContext) {
    let mut seat = sit(Place::Jobs, all_jobs(), cx);
    let before = shown(&seat, 3);
    let [first, second, third] = [PROMINENCE, "job-better-mc-forge-bmc4", "job-cobbleverse"];
    let names = |ids: [&str; 3]| ids.map(|id| Some(SharedString::from(id.to_owned())));
    assert_eq!(before.1, names([first, second, third]));
    // The one that runs is through, one of the others is gone, and somebody has begun another one.
    seat.have(|jobs| {
        jobs[0].status = Status::Done;
        jobs.retain(|job| job.id != *second);
        let new = Job {
            id: "new".into(),
            status: Status::Running,
            ..job(PROMINENCE)
        };
        jobs.insert(0, new);
    });
    let (cards, lines) = shown(&seat, 3);
    assert_eq!(cards[..2], before.0[..]);
    assert_eq!(cards[2], "new");
    assert_eq!(
        lines,
        [Some(first.into()), None, Some(third.to_owned().into())]
    );
    // It is brought back.
    seat.have(|jobs| jobs.push(job(second)));
    assert_eq!(shown(&seat, 3).1, before.1);
}

#[gpui::test]
fn whoever_deletes_a_translation_knows_what_goes_with_it(cx: &mut TestAppContext) {
    let plain = |words: &str| Said::Plain(words.to_owned().into());
    let loud = |words: &str| Said::Loud(words.to_owned().into());
    let with = |by_hand: Option<usize>| Job {
        applied: false,
        headway: by_hand.map(|by_hand| Headway {
            by_hand,
            ..Headway::default()
        }),
        ..job(PROMINENCE)
    };
    let says = |job: Job, language, cx: &mut TestAppContext| {
        cx.update(|cx| {
            init(language, cx);
            Question::of(job).says(cx)
        })
    };

    let nothing = says(with(Some(0)), Language::Korean, cx);
    assert_eq!(
        nothing.title,
        "Prominence II: Hasturian Era 번역 작업을 지울까요?"
    );
    let stays = "AI가 번역한 줄은 남겨 둬요. 다시 번역할 때 대부분의 줄은 요금이 들지 않아요.";
    assert_eq!(
        nothing.lines,
        [
            plain("퀘스트, 영어 → 한국어"),
            loud("번역 파일도 함께 지워져요"),
            plain(stays),
        ]
    );
    let note = nothing.note.unwrap();
    assert_eq!(note, "30일 동안 설정에서 되돌릴 수 있어요");
    assert_eq!(nothing.answer, Answer::Delete { can: true });

    for (lines, language, words) in [
        (
            1,
            Language::Korean,
            "번역 파일과 직접 고친 1줄도 함께 지워져요",
        ),
        (
            1_204,
            Language::Korean,
            "번역 파일과 직접 고친 1,204줄도 함께 지워져요",
        ),
        (
            1,
            Language::English,
            "This also deletes the translation files and the line you edited",
        ),
        (
            12,
            Language::English,
            "This also deletes the translation files and the 12 lines you edited",
        ),
    ] {
        let edited = says(with(Some(lines)), language, cx);
        assert_eq!(edited.lines[1], loud(words));
    }

    // As long as nobody has counted them there is nothing to agree to.
    let unknown = says(with(None), Language::Korean, cx);
    assert_eq!(unknown.answer, Answer::Delete { can: false });
    assert!(
        !unknown
            .lines
            .iter()
            .any(|line| matches!(line, Said::Loud(_)))
    );

    let installed = says(job(PROMINENCE), Language::Korean, cx);
    assert_eq!(installed.title, "이 번역은 게임에 들어 있어요");
    let first = "게임에서 번역을 먼저 빼야 작업을 지울 수 있어요";
    assert_eq!(
        installed.lines,
        [loud("Prominence II: Hasturian Era"), plain(first)]
    );
    assert_eq!((installed.note, installed.answer), (None, Answer::TakeOut));
}

#[gpui::test]
fn one_in_the_game_is_only_taken_out_of_it(cx: &mut TestAppContext) {
    let mut seat = sit(Place::Jobs, all_jobs(), cx);
    let screen = seat.screen::<Jobs>();
    let ask = |seat: &mut Seat| {
        screen.update_in(&mut seat.cx, |screen, window, cx| {
            screen.ask(PROMINENCE, window, cx)
        });
        seat.settle();
    };
    let answer = |seat: &mut Seat| {
        screen.update_in(&mut seat.cx, |screen, window, cx| screen.answer(window, cx));
        seat.settle();
    };
    let trouble = |seat: &Seat| {
        screen.read_with(&seat.cx, |screen, cx| {
            Some(screen.question.as_ref()?.says(cx).trouble)
        })
    };
    let change = |seat: &mut Seat, change: &dyn Fn(&mut Job)| {
        seat.have(|jobs| change(jobs.iter_mut().find(|job| job.id == *PROMINENCE).unwrap()))
    };

    ask(&mut seat);
    answer(&mut seat);
    assert_eq!(seat.asked(), [Act::Detach(PROMINENCE.into())]);
    // A game that runs keeps it, which is said where it was asked.
    change(&mut seat, &|job| {
        job.problem = Some(Problem {
            code: "game-running".into(),
            detail: "The game is running.".into(),
        })
    });
    let quit = "게임을 끄면 번역을 뺄 수 있어요";
    assert_eq!(trouble(&seat), Some(Some(quit.into())));
    answer(&mut seat);
    change(&mut seat, &|job| (job.applied, job.problem) = (false, None));
    // It is out, and nothing has deleted it.
    assert_eq!(trouble(&seat), None);
    assert_eq!(seat.asked(), [Act::Detach(PROMINENCE.into())]);

    ask(&mut seat);
    // Escape leaves it alone.
    seat.press("escape");
    assert_eq!((trouble(&seat), seat.asked()), (None, vec![]));
    assert_eq!(seat.place(), Place::Jobs);
    ask(&mut seat);
    answer(&mut seat);
    assert_eq!(seat.asked(), [Act::Delete(PROMINENCE.into())]);
}

#[gpui::test]
fn a_price_nobody_has_seen_is_shown_before_it_goes_on(cx: &mut TestAppContext) {
    let mut seat = sit(Place::Jobs, all_jobs(), cx);
    let screen = seat.screen::<Jobs>();
    let id = "now-craft-to-exile-2";
    screen.update_in(&mut seat.cx, |screen, window, cx| {
        screen.does(id, super::Deed::GoOn, window, cx)
    });
    seat.settle();
    assert_eq!(seat.asked(), [Act::Open(id.into()), Act::Resume]);
    assert_eq!(seat.place(), Place::Jobs);
    seat.have(|jobs| {
        let job = jobs.iter_mut().find(|job| job.id == *id).unwrap();
        job.problem = Some(Problem {
            code: "price-unseen".into(),
            detail: SharedString::default(),
        });
    });
    assert_eq!(seat.place(), Place::Translate("craft-to-exile-2".into()));
}
