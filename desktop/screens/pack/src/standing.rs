//! How things are with a pack's translation, and what comes next. The page shows one of these and has one green button.

use moru_frame::{Far, Going, Need, Side, Tab, Translating};

use crate::data::{Counted, Game, Gift, Given, Kind, Pack, State};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Standing<'a> {
    /// There is nothing to translate until it is here.
    Coming(&'a Far),
    /// A shared translation is on its way in, or out again.
    GoesIn(Option<&'a Given>),
    ComesOut(Option<&'a Given>),
    /// By the person's own AI.
    Translating(&'a Translating),
    NotPut(&'a Given),
    /// Just now. What it brought is known once somebody has counted again.
    IsIn {
        lines: Option<u32>,
        change: Option<(u8, u8)>,
    },
    Offered(&'a Given),
    /// Nobody has looked into it yet, not even at how many mods it has.
    Reading,
    Counting,
    /// Something in it may be different by now. These are the lines from before.
    CountingAgain(Counted),
    /// Nobody could count it.
    Unknown,
    Whole(Counted),
    /// Nothing of it, and nobody has shared one.
    Nothing(Counted),
    /// Nobody could say whether there is one.
    Alone(Counted),
    Partly(Counted),
}

impl<'a> Standing<'a> {
    pub fn of(pack: &'a Pack) -> Self {
        if let Some(far) = &pack.coming {
            return Self::Coming(far);
        }
        if let Some(Gift::Working { goes_in, given }) = &pack.gift {
            let given = given.as_ref();
            return if *goes_in {
                Self::GoesIn(given)
            } else {
                Self::ComesOut(given)
            };
        }
        if let Some(under_way) = &pack.translating {
            return Self::Translating(under_way);
        }
        if let (true, Some(lines)) = (pack.counts_again, pack.lines) {
            return Self::CountingAgain(lines);
        }
        match &pack.gift {
            Some(Gift::Failed { given, .. }) => return Self::NotPut(given),
            Some(Gift::In {
                is_new: true,
                lines,
                before,
                after,
                ..
            }) => {
                return Self::IsIn {
                    lines: *lines,
                    change: before.zip(*after),
                };
            }
            Some(Gift::Offered(given)) => return Self::Offered(given),
            Some(Gift::In { .. } | Gift::Working { .. }) | None => {}
        }
        let Some(lines) = pack.lines else {
            return match pack.state(Kind::Mods) {
                _ if pack.is_uncounted => Self::Unknown,
                State::Looking if pack.mods.is_empty() => Self::Reading,
                _ => Self::Counting,
            };
        };
        match pack.reading.translations {
            _ if lines.left() == 0 => Self::Whole(lines),
            // Whether there is one is said below it, once somebody has asked.
            _ if pack.by_name.is_some() => Self::Partly(lines),
            State::Failed if pack.gift.is_none() => Self::Alone(lines),
            State::Here if lines.done == 0 => Self::Nothing(lines),
            State::Looking | State::Failed | State::Here => Self::Partly(lines),
        }
    }

    /// The pack's own files are being written, so that no game can start with half of them.
    pub fn writes_files(self, pack: &Pack) -> bool {
        let by_mod = |given: Option<&Given>| given.is_some_and(|given| given.by_mod);
        match self {
            Self::GoesIn(given) | Self::ComesOut(given) => !by_mod(given),
            Self::Translating(under_way) => under_way.now == Going::Placing && !pack.by_mod,
            _ => false,
        }
    }

    /// Whether the lines below it are of now. While something else comes in their place they would only mislead.
    pub fn has_lines(self) -> bool {
        !matches!(
            self,
            Self::Coming(_) | Self::ComesOut(_) | Self::Reading | Self::Counting | Self::Unknown
        )
    }
}

/// What the page is for as things stand. That alone is filled green on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum First {
    Play,
    /// To put in the translation there is for it.
    PutIn,
    Translate,
    SignIn,
    /// There is nothing to press before something is through.
    Nothing,
}

impl First {
    pub fn of(pack: &Pack, tab: Tab, side: Side) -> Self {
        let standing = Standing::of(pack);
        // The settings have nothing to do with what is offered, and who comes to play finds it beside the button for that.
        // Everywhere else it is in sight, or a tab away.
        let offers = tab != Tab::Settings && (tab, side) != (Tab::Worlds, Side::Play);
        match standing {
            Standing::Coming(_) => Self::Nothing,
            _ if standing.writes_files(pack) => Self::Nothing,
            // As long as nobody knows what is in it, nothing stands out.
            Standing::Reading => Self::Nothing,
            // The first mod comes from there.
            _ if tab == Tab::Mods && pack.has_nothing() => Self::Nothing,
            Standing::Translating(under_way) => match under_way.now {
                Going::Needs(Need::SignIn) => Self::SignIn,
                Going::Placing => Self::Nothing,
                _ => Self::Translate,
            },
            Standing::IsIn { .. } if pack.has_new_worlds => Self::PutIn,
            Standing::GoesIn(_)
            | Standing::ComesOut(_)
            | Standing::IsIn { .. }
            | Standing::Counting
            | Standing::CountingAgain(_)
            | Standing::Whole(_) => Self::Play,
            Standing::Offered(_) | Standing::NotPut(_) if offers => Self::PutIn,
            // Whoever is on that side has come for that.
            _ if side == Side::Play => Self::Play,
            Standing::Offered(_)
            | Standing::NotPut(_)
            | Standing::Unknown
            | Standing::Nothing(_)
            | Standing::Alone(_)
            | Standing::Partly(_) => Self::Translate,
        }
    }
}

/// Nothing that is still open keeps the files of a pack.
pub fn is_closed(pack: &Pack) -> bool {
    matches!(
        pack.game,
        Game::Off | Game::NoLauncher | Game::Nobody { .. } | Game::Crashed { .. }
    )
}

/// Something goes on with the pack that has to end before the pack itself can go.
pub fn is_busy(pack: &Pack) -> bool {
    let changes = pack.coming.is_some() || pack.translating.is_some();
    !is_closed(pack) || changes || Standing::of(pack).writes_files(pack)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        data::{ByName, Source as _},
        sample::{PROMINENCE, Sample},
    };

    fn given(fits: bool) -> Given {
        Given {
            by: None,
            version: "v4.3.0".into(),
            fits,
            lines: None,
            works: None,
            by_mod: false,
        }
    }

    fn pack(change: impl FnOnce(&mut Pack)) -> std::sync::Arc<Pack> {
        let mut sample = Sample::default();
        let pack = sample.pack_mut(PROMINENCE);
        pack.gift = None;
        pack.lines = Some(Counted { done: 60, all: 100 });
        change(pack);
        sample.pack(PROMINENCE)
    }

    fn job(now: Going) -> Option<Translating> {
        Some(Translating {
            percent: Some(20),
            now,
            ..Translating::default()
        })
    }

    #[test]
    fn one_thing_comes_first() {
        let on = |tab, side, change: fn(&mut Pack)| First::of(&pack(change), tab, side);
        let first = |change| on(Tab::Translation, Side::Translate, change);
        assert_eq!(first(|_| {}), First::Translate);
        assert_eq!(
            first(|pack| pack.gift = Some(Gift::Offered(given(true)))),
            First::PutIn
        );
        // One for another version changes at least the lines that are the same.
        assert_eq!(
            first(|pack| pack.gift = Some(Gift::Offered(given(false)))),
            First::PutIn
        );
        assert_eq!(
            first(|pack| pack.lines = Some(Counted { done: 9, all: 9 })),
            First::Play
        );
        assert_eq!(
            first(|pack| pack.translating = job(Going::Needs(Need::SignIn))),
            First::SignIn
        );
        // Whoever comes to play finds that first, whatever there is to be had besides.
        assert_eq!(on(Tab::Worlds, Side::Play, |_| {}), First::Play);
        let offered = |pack: &mut Pack| pack.gift = Some(Gift::Offered(given(true)));
        assert_eq!(on(Tab::Worlds, Side::Play, offered), First::Play);
        assert_eq!(on(Tab::Worlds, Side::Translate, offered), First::PutIn);
        assert_eq!(on(Tab::Translation, Side::Play, offered), First::PutIn);
        assert_eq!(
            on(Tab::Settings, Side::Translate, offered),
            First::Translate
        );
    }

    #[test]
    fn no_game_starts_with_half_of_the_files() {
        let writes = |change: fn(&mut Pack)| {
            let pack = pack(change);
            let first = First::of(&pack, Tab::Translation, Side::Translate);
            (Standing::of(&pack).writes_files(&pack), first)
        };
        let goes_in = |by_mod| {
            let given = Some(Given {
                by_mod,
                ..given(true)
            });
            Some(Gift::Working {
                goes_in: true,
                given,
            })
        };
        assert_eq!(
            writes(|pack| pack.translating = job(Going::Placing)),
            (true, First::Nothing)
        );
        // The mod shows it while the game runs.
        assert_eq!(
            writes(|pack| {
                pack.translating = job(Going::Placing);
                pack.by_mod = true;
            }),
            (false, First::Nothing)
        );
        let by = |by_mod| {
            let pack = pack(|pack| pack.gift = goes_in(by_mod));
            Standing::of(&pack).writes_files(&pack)
        };
        assert!(by(false) && !by(true));
    }

    #[test]
    fn what_is_being_done_comes_before_what_could_be_done() {
        let running = job(Going::Running);
        let pack = pack(|pack| {
            pack.gift = Some(Gift::Offered(given(true)));
            pack.translating = running.clone();
        });
        assert_eq!(
            Standing::of(&pack),
            Standing::Translating(running.as_ref().unwrap())
        );
    }

    #[test]
    fn nobody_says_that_there_is_none_before_somebody_has_asked() {
        let standing = |by_name| {
            let pack = pack(|pack| {
                pack.lines = Some(Counted { done: 0, all: 9 });
                pack.reading.translations = State::Here;
            });
            let pack = Pack {
                by_name,
                ..(*pack).clone()
            };
            matches!(Standing::of(&pack), Standing::Nothing(_))
        };
        assert!(standing(None));
        assert!(!standing(Some(ByName::Unasked)));
    }

    #[test]
    fn a_percent_is_whole_only_when_nothing_is_left() {
        let percent = |done, all| Counted { done, all }.percent();
        assert_eq!(percent(999, 1000), 99);
        assert_eq!(percent(1000, 1000), 100);
        assert_eq!(percent(1, 1000), 1);
        assert_eq!(percent(0, 1000), 0);
        assert_eq!(percent(0, 0), 100);
    }
}
