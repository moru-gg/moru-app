//! What the bar at the top says of all that is on its way.

use gpui::{App, Entity, Subscription, WeakEntity};
use moru_frame::{Desk, OnItsWay, Shell, speed, words as frame};

use crate::{
    data::{Download, Source, State},
    words,
};

/// Whether it waits for others, or for the person to go on.
pub fn rests(download: &Download) -> bool {
    matches!(download.state, State::Waiting | State::Paused | State::Done)
}

/// None once everything is here.
fn on_its_way(downloads: &[Download], cx: &App) -> Option<OnItsWay> {
    let open = || downloads.iter().filter(|download| !download.is_done());
    // The first that moves speaks for all of them.
    let lead = open()
        .find(|download| !rests(download))
        .or_else(|| open().next())?;
    let starts = open().filter(|download| download.is_start()).count();
    let comes = lead.state == State::Active && !lead.is_start();
    let now = lead.far.speed.filter(|_| comes);
    Some(OnItsWay {
        says: words::all_in_short(lead, open().count() - starts, starts, cx),
        speed: now.map(|now| speed(now, cx)).unwrap_or_default(),
        percent: lead.far.percent,
        count: open().count(),
        is_start: lead.is_start(),
    })
}

/// Keeps the bar at what there is, whether the drawer was opened yet or not.
pub fn follow(
    desk: &Entity<Desk<dyn Source>>,
    shell: WeakEntity<Shell>,
    cx: &mut App,
) -> Subscription {
    let change = move |desk: &Entity<Desk<dyn Source>>, cx: &mut App| {
        let now = on_its_way(&desk.read(cx).downloads(), cx);
        shell
            .update(cx, |shell, cx| {
                shell.change_bar(|bar| bar.on_its_way = now, cx)
            })
            .ok();
    };
    let (changed, spoken) = (change.clone(), change.clone());
    let (of, desk) = (desk.clone(), desk);
    let watch = Subscription::join(
        cx.observe(desk, move |desk, cx| changed(&desk, cx)),
        frame::follow(cx, move |cx| spoken(&of, cx)),
    );
    // The window may be in the middle of being made.
    let desk = desk.clone();
    cx.defer(move |cx| change(&desk, cx));
    watch
}

#[cfg(test)]
mod tests {
    use gpui::TestAppContext;
    use moru_frame::Language;
    use moru_ui::Tone;

    use super::*;
    use crate::sample::Sample;

    #[gpui::test]
    fn one_speaks_for_all_of_them(cx: &mut TestAppContext) {
        cx.update(|cx| {
            moru_frame::init(Tone::Dark, Language::Korean, cx).unwrap();
            let mut sample = Sample::default();
            let mut says = |state: &str| {
                sample.show(state);
                let now = on_its_way(&sample.downloads(), cx)?;
                let (says, speed) = (now.says.to_string(), now.speed.to_string());
                Some((says, speed, now.percent, now.count))
            };
            let words = |says: &str, speed: &str, percent, count| {
                Some((says.to_owned(), speed.to_owned(), percent, count))
            };
            assert_eq!(says("busy"), words("받는 중 2개", "9.4MB/s", 59, 2));
            assert_eq!(
                says("crowd"),
                words("받기 3개, 켜는 중 1개", "11.8MB/s", 94, 4)
            );
            // While the first one stands still nothing comes.
            assert_eq!(says("paused"), words("받기 멈춤", "", 59, 2));
            // What is through is nothing to say up there.
            assert_eq!(says("done"), None);
        });
    }
}
