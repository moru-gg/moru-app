//! What there is to say of a pack in one line, and what can be done with it: the same on its card, above all of them and in
//! its menu.

use gpui::{App, SharedString};
use moru_frame::{Going, Side};
use moru_ui::Icon;

use crate::{
    data::{Library, Pack, Puts, Spoken, State},
    words,
};

/// For so many minutes a translation has only just been made.
const JUST: u32 = 60;

/// What a press comes to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Deed {
    Play,
    /// To the start of a translation, or to the page where a free one is offered.
    Translate,
    /// To the one that is under way.
    Follow,
    /// To the one that was paused, which goes on.
    GoOn,
    /// To what has become of the last one.
    Result,
    /// Puts the free one in.
    PutFree,
    Details,
    /// To what is on its way.
    Downloads,
    /// To how far its start is.
    Start,
    /// To why its game ended.
    Why,
}

impl Deed {
    pub fn label(self, cx: &App) -> SharedString {
        match self {
            Self::Play => moru_frame::words::PLAY,
            Self::Translate => words::TRANSLATE,
            Self::Follow => words::FOLLOW,
            Self::GoOn => words::GO_ON,
            Self::Result => words::RESULT,
            Self::PutFree => words::PUT_FREE,
            Self::Details => words::DETAILS,
            Self::Downloads => words::DOWNLOADS,
            Self::Start => words::START,
            Self::Why => words::WHY,
        }
        .say(cx)
    }

    pub fn icon(self) -> Icon {
        match self {
            Self::Play | Self::Start => Icon::Play,
            Self::Translate | Self::GoOn | Self::Result => Icon::Languages,
            Self::Follow => Icon::Jobs,
            Self::PutFree | Self::Downloads => Icon::Download,
            Self::Details => Icon::Eye,
            Self::Why => Icon::Alert,
        }
    }

    /// Whether it only shows what goes on anyway, so that nobody has to be led to it.
    fn is_passive(self) -> bool {
        matches!(self, Self::Downloads | Self::Start)
    }
}

/// How it stands with something.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tone {
    /// It just is so.
    #[default]
    Quiet,
    Good,
    /// Nothing happens until something else does.
    Resting,
    /// Somebody has to look at it.
    Bad,
}

pub struct Status {
    pub words: SharedString,
    pub icon: Option<Icon>,
    pub tone: Tone,
    /// None where there is nothing to press.
    pub deed: Option<Deed>,
}

impl Status {
    fn new(words: SharedString, icon: Icon, tone: Tone, deed: Deed) -> Self {
        Self {
            words,
            icon: Some(icon),
            tone,
            deed: Some(deed),
        }
    }

    fn plain(words: SharedString, tone: Tone) -> Self {
        Self {
            words,
            icon: None,
            tone,
            deed: None,
        }
    }

    pub fn of(pack: &Pack, library: &Library, cx: &App) -> Self {
        if let Some(puts @ (Puts::In | Puts::Out)) = pack.puts {
            return Self::new(
                words::puts(puts, cx),
                Icon::Clock,
                Tone::Quiet,
                Deed::Details,
            );
        }
        let offers = pack.offer.is_some();
        match &pack.state {
            // Where a free one can go in while the game runs, that is worth more to know.
            State::Running(_) if offers => {}
            State::Running(time) => {
                return Self::new(
                    words::playing(time, cx),
                    Icon::Play,
                    Tone::Good,
                    Deed::Details,
                );
            }
            State::Starting(far) => {
                let words = match far {
                    Some(far) => far.brief(cx),
                    None => words::STARTING.say(cx),
                };
                return Self::new(words, Icon::Play, Tone::Good, Deed::Start);
            }
            State::Trouble => {
                return Self::new(words::ENDED.say(cx), Icon::Alert, Tone::Bad, Deed::Why);
            }
            State::Updating { far, .. } => {
                return Self::new(far.brief(cx), Icon::Download, Tone::Quiet, Deed::Downloads);
            }
            State::Ready => {}
        }
        if let Some(of) = &pack.translating {
            let (icon, tone) = match of.now {
                Going::Running => (Icon::Jobs, Tone::Quiet),
                Going::Placing => (Icon::Clock, Tone::Quiet),
                Going::Waiting(_) => (Icon::Clock, Tone::Resting),
                Going::Paused => (Icon::Pause, Tone::Resting),
                Going::Needs(_) => (Icon::Alert, Tone::Bad),
            };
            return Self::new(words::translating(of, cx), icon, tone, Deed::Follow);
        }
        if offers {
            return Self::new(
                words::PUT_FREE.say(cx),
                Icon::Download,
                Tone::Good,
                Deed::PutFree,
            );
        }
        let Some(spoken) = pack.spoken else {
            return Self::plain(words::played_or_from(pack, cx), Tone::Quiet);
        };
        let percent = words::spoken(&library.language, spoken.percent, cx);
        match pack.puts {
            Some(_) => Self::plain(words::just(percent, words::JUST_ADDED, cx), Tone::Good),
            None if pack.result.is_some_and(|minutes| minutes < JUST) => {
                Self::plain(words::just(percent, words::JUST_TRANSLATED, cx), Tone::Good)
            }
            None => {
                let when = pack.result.into_iter().chain(pack.played).min();
                Self::plain(words::and_played(percent, when, cx), Tone::Quiet)
            }
        }
    }
}

/// What playing comes to right now.
pub fn plays(pack: &Pack) -> Deed {
    match pack.state {
        State::Ready => Deed::Play,
        State::Running(_) => Deed::Details,
        State::Starting(_) => Deed::Start,
        State::Trouble => Deed::Why,
        State::Updating { .. } => Deed::Downloads,
    }
}

/// What translating comes to right now.
pub fn translates(pack: &Pack) -> Deed {
    let has_none_left = pack.spoken.is_some_and(|spoken| spoken.left == 0);
    match &pack.translating {
        Some(of) if of.now == Going::Paused => Deed::GoOn,
        Some(_) => Deed::Follow,
        None if pack.result.is_some() => Deed::Result,
        None if has_none_left || matches!(pack.puts, Some(Puts::In | Puts::Out)) => Deed::Details,
        None => Deed::Translate,
    }
}

/// The two things that can be done with it, the one this side is for first.
pub fn deeds(pack: &Pack, side: Side) -> [Deed; 2] {
    let (plays, translates) = (plays(pack), translates(pack));
    match side {
        Side::Play => [plays, translates],
        Side::Translate => [translates, plays],
    }
}

/// What stands above all packs: one of them, how it is, and what there is to do about that.
pub struct Lead {
    pub words: SharedString,
    /// From the left, and whether that is the one thing the screen is for right now.
    pub deeds: Vec<(Deed, bool)>,
}

impl Lead {
    /// `grouped`: there is less room, as the line below says which packs are shown.
    pub fn of(pack: &Pack, library: &Library, side: Side, grouped: bool, cx: &App) -> Self {
        let status = Status::of(pack, library, cx);
        let is_busy = pack.state != State::Ready || matches!(pack.puts, Some(Puts::In | Puts::Out));
        let left = pack.spoken.map(|spoken| spoken.left);
        let deed = match (translates(pack), side) {
            _ if is_busy => match status.deed {
                Some(Deed::PutFree) | None => Deed::Details,
                Some(deed) => deed,
            },
            (deed @ (Deed::Follow | Deed::GoOn | Deed::Result), _) => deed,
            (_, Side::Translate) if left != Some(0) => Deed::Translate,
            _ => Deed::Play,
        };
        // While all of the pack is still coming, nothing can go into it.
        let offer = pack
            .offer
            .filter(|_| !matches!(pack.state, State::Updating { .. }));
        if let Some(offer) = offer {
            // What costs nothing comes before what an AI is paid for, and after the game.
            let is_free_first = side == Side::Translate;
            return Self {
                words: words::offers(&library.language, offer.percent, grouped, cx),
                deeds: vec![
                    (Deed::PutFree, is_free_first),
                    (deed, !is_free_first && !deed.is_passive()),
                ],
            };
        }
        let words = match (&pack.translating, pack.spoken) {
            _ if is_busy => status.words,
            (Some(of), _) => of.say(cx),
            (None, Some(spoken)) if pack.puts.is_some() => {
                let percent = words::spoken(&library.language, spoken.percent, cx);
                words::and_left(percent, spoken.left, cx)
            }
            (
                None,
                Some(Spoken {
                    left: left @ 1.., ..
                }),
            ) if side == Side::Translate && pack.result.is_none() => {
                words::could_be_translated(left, cx)
            }
            _ => status.words,
        };
        Self {
            words,
            deeds: vec![(deed, !deed.is_passive())],
        }
    }

    /// Beside a free translation, translating is what an AI does.
    pub fn label(&self, deed: Deed, cx: &App) -> SharedString {
        match deed {
            Deed::Translate if self.deeds.len() > 1 => words::BY_AI.say(cx),
            deed => deed.label(cx),
        }
    }
}

#[cfg(test)]
mod tests {
    use gpui::TestAppContext;
    use moru_frame::{Language, Translating};
    use moru_ui::Tone as Light;

    use super::*;
    use crate::data::Offer;

    fn pack() -> Pack {
        Pack {
            id: "a".into(),
            name: "A".into(),
            spoken: Some(Spoken {
                percent: 44,
                left: 22103,
            }),
            ..Pack::default()
        }
    }

    /// What the line above says and offers on both sides: translating first, then playing.
    fn leads(pack: &Pack, cx: &mut TestAppContext) -> [(String, Vec<(Deed, bool)>); 2] {
        cx.update(|cx| {
            if !cx.has_global::<moru_ui::Bars>() {
                moru_frame::init(Light::Dark, Language::Korean, cx).unwrap();
                cx.set_global(moru_ui::Bars(false));
            }
            let library = Library {
                language: moru_frame::words::KOREAN.into(),
                ..Library::default()
            };
            [Side::Translate, Side::Play].map(|side| {
                let lead = Lead::of(pack, &library, side, false, cx);
                (lead.words.to_string(), lead.deeds)
            })
        })
    }

    #[gpui::test]
    fn one_thing_is_first_on_each_side(cx: &mut TestAppContext) {
        let [translate, play] = leads(&pack(), cx);
        assert_eq!(translate.0, "22,103줄을 더 번역할 수 있어요");
        assert_eq!(translate.1, [(Deed::Translate, true)]);
        assert_eq!(play.1, [(Deed::Play, true)]);

        let offered = Pack {
            offer: Some(Offer { percent: Some(98) }),
            ..pack()
        };
        let [translate, play] = leads(&offered, cx);
        assert_eq!(translate.0, "무료 번역을 넣으면 한국어가 98%가 돼요");
        assert_eq!(
            translate.1,
            [(Deed::PutFree, true), (Deed::Translate, false)]
        );
        assert_eq!(play.1, [(Deed::PutFree, false), (Deed::Play, true)]);
    }

    #[gpui::test]
    fn what_only_shows_something_is_never_first(cx: &mut TestAppContext) {
        let starting = Pack {
            state: State::Starting(None),
            ..pack()
        };
        for (_, deeds) in leads(&starting, cx) {
            assert_eq!(deeds, [(Deed::Start, false)]);
        }
        let ended = Pack {
            state: State::Trouble,
            ..pack()
        };
        for (words, deeds) in leads(&ended, cx) {
            assert_eq!(words, "게임이 꺼졌어요");
            assert_eq!(deeds, [(Deed::Why, true)]);
        }
    }

    #[gpui::test]
    fn a_finished_translation_leads_to_what_it_came_to(cx: &mut TestAppContext) {
        let running = Pack {
            translating: Some(Translating::default()),
            ..pack()
        };
        let finished = Pack {
            result: Some(3),
            ..pack()
        };
        for side in 0..2 {
            assert_eq!(leads(&running, cx)[side].1, [(Deed::Follow, true)]);
            assert_eq!(leads(&finished, cx)[side].1, [(Deed::Result, true)]);
        }
        assert_eq!(leads(&finished, cx)[0].0, "한국어 44%, 방금 번역했어요");
    }
}
