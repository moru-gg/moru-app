//! In which order the packs stand. It is decided when somebody comes and when an order is pressed; until then nothing moves,
//! whatever happens to the packs in the meantime.

use std::{cmp::Reverse, collections::HashMap};

use gpui::SharedString;
use moru_frame::{Now, Side};

use crate::data::{By, Library, Pack, State};

/// A place in the order, which stays where it is when its pack is gone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Slot {
    pub key: SharedString,
    /// Where in the library the pack is. None when it isn't there any more.
    pub pack: Option<usize>,
}

/// Things that keep their places: what is new comes at the end.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Order {
    slots: Vec<Slot>,
    places: HashMap<SharedString, usize>,
}

impl Order {
    pub fn slots(&self) -> &[Slot] {
        &self.slots
    }

    pub fn at(&self, key: &str) -> Option<&Slot> {
        self.places.get(key).map(|place| &self.slots[*place])
    }

    /// Takes over which packs there are now, by their places in the library.
    pub fn follow<'p>(&mut self, packs: impl Iterator<Item = (usize, &'p Pack)>) {
        self.slots.iter_mut().for_each(|slot| slot.pack = None);
        for (ix, pack) in packs {
            let key = pack.key();
            let place = match self.places.get(key) {
                Some(place) => *place,
                None => {
                    self.places.insert(key.clone(), self.slots.len());
                    self.slots.push(Slot {
                        key: key.clone(),
                        pack: None,
                    });
                    self.slots.len() - 1
                }
            };
            self.slots[place].pack = Some(ix);
        }
    }
}

/// All packs in this order.
pub fn sorted(library: &Library, by: By) -> Order {
    let packs = &library.packs;
    let mut all: Vec<usize> = (0..packs.len()).collect();
    let name = |ix: &usize| packs[*ix].name.to_lowercase();
    // What none is known of comes last.
    let last = |minutes: Option<u32>| minutes.unwrap_or(u32::MAX);
    match by {
        By::Name => {}
        By::Work => all.sort_by_key(|ix| (rank(&packs[*ix]), last(packs[*ix].worked))),
        By::Played => all.sort_by_key(|ix| last(packs[*ix].played)),
        By::Added => all.sort_by_key(|ix| Reverse(packs[*ix].added)),
        By::Left => {
            all.sort_by_key(|ix| Reverse(packs[*ix].spoken.map(|spoken| spoken.left)));
        }
    }
    if by == By::Name {
        all.sort_by_cached_key(name);
    }
    let mut order = Order::default();
    order.follow(all.into_iter().map(|ix| (ix, &packs[ix])));
    order
}

/// What goes on right now comes before everything that was: a translation first, then a game and what is on its way.
fn rank(pack: &Pack) -> u8 {
    match (&pack.translating, &pack.state) {
        (Some(_), _) => 0,
        (None, State::Ready) => 2,
        _ => 1,
    }
}

/// Whether something of it is on its way, and moves if that is asked for as well.
fn comes(pack: &Pack, moves: bool) -> bool {
    let State::Updating { far, .. } = &pack.state else {
        return false;
    };
    !moves || !matches!(far.now, Some(Now::Queued | Now::Paused))
}

/// The pack that somebody most likely comes for, which stands above all others.
pub fn lead(library: &Library, order: &Order, side: Side) -> Option<SharedString> {
    let packs = || {
        let slots = order.slots().iter();
        slots.filter_map(|slot| library.packs.get(slot.pack?))
    };
    let plays = |pack: &&Pack| {
        matches!(
            pack.state,
            State::Starting(_) | State::Running(_) | State::Trouble
        )
    };
    let playing = || packs().find(plays);
    let first = match side {
        Side::Play => playing(),
        Side::Translate => None,
    };
    let first = first
        .or_else(|| packs().find(|pack| pack.translating.is_some()))
        .or_else(playing)
        .or_else(|| packs().find(|pack| comes(pack, true)))
        .or_else(|| packs().find(|pack| comes(pack, false)))
        .or_else(|| packs().find(|pack| pack.result.is_some()))
        .or_else(|| packs().find(|pack| pack.puts.is_some()));
    let has_lines = |pack: &&Pack| {
        let left = pack.spoken.is_some_and(|spoken| spoken.left > 0);
        left && pack.offer.is_none()
    };
    let usual = || match side {
        Side::Translate => packs().find(has_lines),
        Side::Play => None,
    };
    let pack = first.or_else(usual).or_else(|| packs().next())?;
    Some(pack.key().clone())
}

#[cfg(test)]
mod tests {
    use moru_frame::{Far, Translating};

    use super::*;
    use crate::data::{Offer, Spoken};

    fn pack(id: &'static str, worked: u32) -> Pack {
        Pack {
            id: id.into(),
            name: id.into(),
            worked: Some(worked),
            played: Some(worked),
            ..Pack::default()
        }
    }

    fn library(packs: Vec<Pack>) -> Library {
        Library {
            packs,
            ..Library::default()
        }
    }

    fn names(library: &Library, order: &Order) -> Vec<String> {
        let name = |slot: &Slot| match slot.pack {
            Some(ix) => library.packs[ix].name.to_string(),
            None => "-".to_owned(),
        };
        order.slots().iter().map(name).collect()
    }

    #[test]
    fn nothing_moves_while_somebody_looks() {
        let mut library = library(vec![pack("b", 20), pack("a", 10), pack("c", 30)]);
        let mut order = sorted(&library, By::Work);
        assert_eq!(names(&library, &order), ["a", "b", "c"]);
        // The last one is played, the first one is gone, and there is a new one.
        library.packs[2].worked = Some(0);
        library.packs.remove(1);
        library.packs.push(pack("d", 0));
        order.follow(library.packs.iter().enumerate());
        assert_eq!(names(&library, &order), ["-", "b", "c", "d"]);
        assert_eq!(order.at("c").unwrap().pack, Some(1));
        let order = sorted(&library, By::Work);
        assert_eq!(names(&library, &order), ["c", "d", "b"]);
    }

    #[test]
    fn a_pack_keeps_its_place_when_it_gets_an_id() {
        let theirs = |id: &'static str, is_here| Pack {
            id: id.into(),
            theirs: Some(crate::data::Theirs {
                launcher: "CurseForge".into(),
                place: "/packs/a".into(),
                is_here,
            }),
            ..pack("a", 5)
        };
        let mut library = library(vec![pack("b", 1), theirs("/packs/a", false), pack("c", 9)]);
        let mut order = sorted(&library, By::Work);
        library.packs[1] = theirs("a-1", true);
        library.packs.swap(1, 2);
        order.follow(library.packs.iter().enumerate());
        assert_eq!(names(&library, &order), ["b", "a", "c"]);
    }

    #[test]
    fn what_goes_on_comes_before_what_was() {
        let mut library = library(vec![pack("a", 1), pack("b", 2), pack("c", 3)]);
        library.packs[1].state = State::Running("00:01".into());
        library.packs[2].translating = Some(Translating::default());
        let order = sorted(&library, By::Work);
        assert_eq!(names(&library, &order), ["c", "b", "a"]);
        assert_eq!(lead(&library, &order, Side::Translate), Some("c".into()));
        assert_eq!(lead(&library, &order, Side::Play), Some("b".into()));
    }

    #[test]
    fn what_can_be_translated_leads_and_what_was_played_last() {
        let mut library = library(vec![pack("a", 1), pack("b", 2), pack("c", 3)]);
        let spoken = |left| Some(Spoken { percent: 40, left });
        library.packs[0].spoken = spoken(900);
        library.packs[0].offer = Some(Offer { percent: Some(98) });
        library.packs[1].spoken = spoken(0);
        library.packs[2].spoken = spoken(50);
        let order = sorted(&library, By::Work);
        assert_eq!(lead(&library, &order, Side::Translate), Some("c".into()));
        assert_eq!(lead(&library, &order, Side::Play), Some("a".into()));
        let order = sorted(&library, By::Left);
        assert_eq!(names(&library, &order), ["a", "c", "b"]);
    }

    #[test]
    fn what_is_coming_leads_before_what_waits_for_it() {
        let coming = |now| State::Updating {
            far: Far {
                now: Some(now),
                ..Far::default()
            },
            is_first: false,
        };
        let mut library = library(vec![pack("a", 1), pack("b", 2), pack("c", 3)]);
        library.packs[1].state = coming(Now::Queued);
        let leads = |library: &Library| {
            let order = sorted(library, By::Work);
            lead(library, &order, Side::Translate)
        };
        assert_eq!(leads(&library), Some("b".into()));
        library.packs[2].state = coming(Now::Mods(1, 9));
        assert_eq!(leads(&library), Some("c".into()));
    }
}
