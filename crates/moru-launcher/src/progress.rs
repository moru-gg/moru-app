//! What an installation or a start says about itself. Its parts run side by
//! side, and the person sees one bar.

use std::cmp::Reverse;
use std::ops::{Add, Index, IndexMut};
use std::sync::{Arc, Mutex, PoisonError};

use serde::{Deserialize, Serialize};

use crate::blocked::ByHand;
use crate::download::{Again, Arrived, Arriving, LAST, Progress, Why, worker};
use crate::loader::LoaderKind;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stage {
    /// Another launcher's game runs in the pack's folder; nothing is changed
    /// before it is closed.
    Waiting,
    /// All files that are on their way, whatever they are for.
    Getting(Box<Getting>),
    /// The pack's own file is here, and is read through.
    Opening,
    /// It is being asked for what the game and this loader take. Some loaders
    /// have to come themselves before they say that.
    Listing(LoaderKind),
    /// Files that nobody gives us, so that the person gets them. All else goes
    /// on meanwhile.
    ByHand(Arc<[ByHand]>),
    /// The loader is put together out of the game, in so many steps.
    Building { done: u32, of: u32 },
    /// Files go into the pack's folder.
    Placing { done: u32, of: u32 },
    /// Worlds are copied before anything can happen to them.
    BackingUp { bytes: u64, of: u64 },
    /// A pack goes into a file.
    Packing { bytes: u64, of: u64 },
    /// All packs go to another disk.
    Moving { bytes: u64, of: u64 },
}

pub type Tell<'t> = &'t (dyn Fn(Stage) + Send + Sync);

/// What files are for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Lot {
    /// The pack's own file: the list, and what it brings along.
    Pack,
    /// What that list has only the addresses of, or what somebody adds.
    Mods,
    /// The game's program, its libraries, sounds and languages.
    Game,
    Java,
    Loader,
}

impl Lot {
    pub const ALL: [Self; 5] = [Self::Pack, Self::Mods, Self::Game, Self::Java, Self::Loader];
}

/// How many files, and how many bytes come for them. Of a pack only the mods
/// are counted, as people do, and those it brings along are among them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct Amount {
    pub count: u32,
    pub bytes: u64,
}

impl Add for Amount {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self {
            count: self.count + other.count,
            bytes: self.bytes + other.bytes,
        }
    }
}

impl Amount {
    /// What is left of it after so much.
    pub fn less(self, other: Self) -> Self {
        Self {
            count: self.count.saturating_sub(other.count),
            bytes: self.bytes.saturating_sub(other.bytes),
        }
    }

    fn or_more(self, other: Self) -> Self {
        Self {
            count: self.count.max(other.count),
            bytes: self.bytes.max(other.bytes),
        }
    }
}

/// What comes over the network, by what it is for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default)]
pub struct Lots {
    pub pack: Amount,
    pub mods: Amount,
    pub game: Amount,
    pub java: Amount,
    pub loader: Amount,
}

impl Index<Lot> for Lots {
    type Output = Amount;

    fn index(&self, lot: Lot) -> &Amount {
        match lot {
            Lot::Pack => &self.pack,
            Lot::Mods => &self.mods,
            Lot::Game => &self.game,
            Lot::Java => &self.java,
            Lot::Loader => &self.loader,
        }
    }
}

impl IndexMut<Lot> for Lots {
    fn index_mut(&mut self, lot: Lot) -> &mut Amount {
        match lot {
            Lot::Pack => &mut self.pack,
            Lot::Mods => &mut self.mods,
            Lot::Game => &mut self.game,
            Lot::Java => &mut self.java,
            Lot::Loader => &mut self.loader,
        }
    }
}

impl Add for Lots {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        let mut sum = self;
        for lot in Lot::ALL {
            sum[lot] = self[lot] + other[lot];
        }
        sum
    }
}

impl Lots {
    /// All of it together. This is the size to tell a person.
    pub fn bytes(&self) -> u64 {
        Lot::ALL.iter().map(|lot| self[*lot].bytes).sum()
    }
}

/// How far that is what comes over the network.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Getting {
    /// All there is to get, and what of it is here. Neither ever gets less,
    /// and both go on from where they were when it goes on another day.
    pub of: Lots,
    pub have: Lots,
    /// Nobody knows yet how much comes after the pack's own file.
    pub is_open: bool,
    /// What comes now only comes to say what else has to: [`Stage::Listing`].
    pub is_listing: bool,
    /// What came since it was begun or gone on with, in vain or not.
    pub wire: u64,
    /// What of it has to come a second time.
    pub twice: u64,
    /// How many files came since then.
    pub through: u32,
    /// Files under way, the largest first.
    pub now: Vec<Arriving>,
    /// Those that had to be asked for once more.
    pub again: Vec<Again>,
    /// The last few that are through, the very last one first.
    pub arrived: Vec<Arrived>,
    /// Nothing comes at the moment. It goes on by itself.
    pub waits: Option<Why>,
    /// Then, whom it waits for, when that site has only not said anything yet.
    pub silent: Option<Arc<str>>,
    /// How many files were here before, from another pack.
    pub reused: u32,
}

impl Getting {
    /// In bytes, how much there is still to wait for.
    pub fn left(&self) -> u64 {
        self.of.bytes().saturating_sub(self.have.bytes()) + self.twice
    }
}

/// Work on a thread of its own that says how far it is. Whoever hears it does
/// so where he waits for it.
pub(crate) async fn aloud<T: Send + 'static>(
    tell: Tell<'_>,
    work: impl FnOnce(&(dyn Fn(Stage) + Sync)) -> T + Send + 'static,
) -> T {
    let (told, mut heard) = tokio::sync::mpsc::unbounded_channel();
    let work = worker(move || {
        work(&|stage| {
            let _ = told.send(stage);
        })
    });
    tokio::pin!(work);
    let done = loop {
        tokio::select! {
            biased;
            Some(stage) = heard.recv() => tell(stage),
            done = &mut work => break done,
        }
    };
    // What it said last may have come together with its end.
    while let Ok(stage) = heard.try_recv() {
        tell(stage);
    }
    done
}

/// Adds up batches of downloads.
pub(crate) struct Together<'t> {
    tell: Tell<'t>,
    sum: Mutex<Sum>,
}

#[derive(Default)]
struct Sum {
    of: Lots,
    have: Lots,
    is_open: bool,
    is_listing: bool,
    /// What is still to come and no batch has begun with. None for what is
    /// only known from its batches.
    ahead: [Option<Amount>; Lot::ALL.len()],
    batches: Vec<(Lot, Progress)>,
}

impl Sum {
    fn getting(&mut self) -> Getting {
        for lot in Lot::ALL {
            let batches = self.batches.iter().filter(|(of, _)| *of == lot);
            let (mut of, mut have) = (Amount::default(), Amount::default());
            for (_, batch) in batches {
                of = of + batch.of();
                have = have + batch.have();
            }
            match self.ahead[lot as usize] {
                Some(ahead) => {
                    let left = ahead + of.less(have);
                    // More may turn up than was thought. What is here stays.
                    self.of[lot] = self.of[lot].or_more(self.have[lot] + left);
                    self.have[lot] = self.of[lot].less(left);
                }
                None => {
                    self.of[lot] = self.of[lot].or_more(of);
                    self.have[lot] = self.have[lot].or_more(have);
                }
            }
        }
        let all = || self.batches.iter().map(|(_, batch)| batch);
        let mut now: Vec<Arriving> = all().flat_map(|batch| batch.now.iter().cloned()).collect();
        now.sort_by_key(|one| Reverse(one.of_bytes));
        let arrived = all().flat_map(|batch| batch.arrived.iter().cloned());
        let mut arrived: Vec<Arrived> = arrived.collect();
        arrived.sort_by_key(|one| Reverse(one.at));
        arrived.truncate(LAST);
        let is_coming = all().any(|batch| batch.waits.is_none() && !batch.is_through());
        Getting {
            of: self.of,
            have: self.have,
            is_open: self.is_open,
            is_listing: self.is_listing,
            wire: all().map(|batch| batch.wire).sum(),
            twice: all().map(|batch| batch.twice).sum(),
            through: all().map(|batch| batch.through).sum(),
            now,
            again: all()
                .flat_map(|batch| batch.again.iter().cloned())
                .collect(),
            arrived,
            waits: all().find_map(|batch| batch.waits).filter(|_| !is_coming),
            silent: all().find_map(|batch| batch.silent.clone().filter(|_| !is_coming)),
            reused: all().map(|batch| batch.reused).sum(),
        }
    }
}

impl Progress {
    fn of(&self) -> Amount {
        Amount {
            count: self.of_files,
            bytes: self.of_bytes,
        }
    }

    fn have(&self) -> Amount {
        Amount {
            count: self.files,
            bytes: self.bytes,
        }
    }

    fn is_through(&self) -> bool {
        self.of() == self.have()
    }
}

impl<'t> Together<'t> {
    pub(crate) fn new(tell: Tell<'t>) -> Self {
        Self {
            tell,
            sum: Mutex::default(),
        }
    }

    fn change(&self, change: impl FnOnce(&mut Sum)) {
        let getting = {
            let mut sum = self.sum.lock().unwrap_or_else(PoisonError::into_inner);
            change(&mut sum);
            sum.getting()
        };
        (self.tell)(Stage::Getting(Box::new(getting)));
    }

    /// Says that nobody knows yet how much comes in all.
    pub(crate) fn expect_anything(&self) {
        self.change(|sum| sum.is_open = true);
    }

    /// Says that it is being asked for what has to come, until somebody says
    /// how much that is.
    pub(crate) fn lists(&self, loader: LoaderKind) {
        let mut sum = self.sum.lock().unwrap_or_else(PoisonError::into_inner);
        sum.is_listing = true;
        drop(sum);
        self.tell(Stage::Listing(loader));
    }

    /// Says how much comes in all, and how much of that is still to come,
    /// before there are batches for it.
    pub(crate) fn expect(&self, of: Lots, left: Lots) {
        self.change(|sum| {
            (sum.is_open, sum.is_listing) = (false, false);
            for lot in Lot::ALL {
                sum.of[lot] = sum.of[lot].or_more(of[lot]);
                // What is under way knows best how far it is. The pack's own
                // file may have come while somebody asked how large it is.
                let is_begun = sum.batches.iter().any(|(begun, batch)| {
                    *begun == lot && (lot == Lot::Pack || !batch.is_through())
                });
                let left = if is_begun {
                    Amount::default()
                } else {
                    left[lot]
                };
                sum.ahead[lot as usize] = Some(left);
            }
        });
    }

    /// How much there is of one of them, as far as it has been told.
    pub(crate) fn of(&self, lot: Lot) -> Amount {
        self.sum.lock().unwrap_or_else(PoisonError::into_inner).of[lot]
    }

    /// Hears one batch of them, of which so much is still to come as far as
    /// is known.
    pub(crate) fn batch(&self, lot: Lot, left: Amount) -> impl Fn(Progress) + Send + Sync {
        let place = self.begin(lot, left);
        move |progress| self.change(|sum| sum.batches[place].1 = progress)
    }

    /// The same for one that was expected with others, where nobody has said
    /// how large it is before it comes.
    pub(crate) fn batch_of_unknown(&self, lot: Lot) -> impl Fn(Progress) + Send + Sync {
        let place = self.begin(lot, Amount::default());
        move |progress| {
            self.change(|sum| {
                let batch = &mut sum.batches[place].1;
                let more = progress.of().less(batch.of());
                *batch = progress;
                let ahead = &mut sum.ahead[lot as usize];
                *ahead = ahead.map(|ahead| ahead.less(more));
            });
        }
    }

    fn begin(&self, lot: Lot, left: Amount) -> usize {
        let mut sum = self.sum.lock().unwrap_or_else(PoisonError::into_inner);
        let ahead = &mut sum.ahead[lot as usize];
        *ahead = ahead.map(|ahead| ahead.less(left));
        let begun = Progress {
            of_files: left.count,
            of_bytes: left.bytes,
            ..Progress::default()
        };
        sum.batches.push((lot, begun));
        sum.batches.len() - 1
    }

    /// So much of a batch that is over hasn't come with it, and is still to
    /// come.
    pub(crate) fn lacks(&self, lot: Lot, amount: Amount) {
        self.change(|sum| {
            let mut batches = sum.batches.iter_mut().rev();
            let its = |(of, batch): &&mut (Lot, Progress)| {
                let left = batch.of().less(batch.have());
                *of == lot && left.bytes >= amount.bytes && left.count >= amount.count
            };
            if let Some((_, batch)) = batches.find(its) {
                batch.of_files -= amount.count;
                batch.of_bytes -= amount.bytes;
            }
            let ahead = &mut sum.ahead[lot as usize];
            *ahead = ahead.map(|ahead| ahead + amount);
        });
    }

    /// So much is here of what was expected and comes with no batch.
    pub(crate) fn turned_up(&self, lot: Lot, amount: Amount) {
        self.change(|sum| {
            let ahead = &mut sum.ahead[lot as usize];
            *ahead = ahead.map(|ahead| ahead.less(amount));
        });
    }

    pub(crate) fn tell(&self, stage: Stage) {
        (self.tell)(stage);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn amount(count: u32, bytes: u64) -> Amount {
        Amount { count, bytes }
    }

    fn batch(files: (u32, u32), bytes: (u64, u64)) -> Progress {
        Progress {
            files: files.0,
            of_files: files.1,
            bytes: bytes.0,
            of_bytes: bytes.1,
            ..Progress::default()
        }
    }

    /// What was told last, and that neither number ever got less.
    struct Heard(Mutex<Vec<Getting>>);

    impl Heard {
        fn hear(&self, stage: Stage) {
            if let Stage::Getting(getting) = stage {
                self.0.lock().unwrap().push(*getting);
            }
        }

        fn last(&self) -> (u64, u64) {
            let all = self.0.lock().unwrap();
            assert!(all.is_sorted_by_key(|told| told.of.bytes()));
            assert!(all.is_sorted_by_key(|told| told.have.bytes()));
            let last = all.last().unwrap();
            (last.have.bytes(), last.of.bytes())
        }
    }

    #[test]
    fn what_was_expected_is_the_whole_until_more_turns_up() {
        let heard = Heard(Mutex::default());
        let tell = |stage| heard.hear(stage);
        let together = Together::new(&tell);
        let mut of = Lots {
            pack: amount(1, 100),
            mods: amount(5, 1000),
            game: amount(2, 50),
            ..Lots::default()
        };
        let mut left = of;
        // Half of the pack's file is here from yesterday.
        left.pack.bytes = 50;
        together.expect(of, left);
        assert_eq!(heard.last(), (50, 1150));

        let pack = together.batch(Lot::Pack, left.pack);
        // It is the same file however it is counted.
        pack(batch((0, 1), (50, 100)));
        assert_eq!(heard.last(), (50, 1150));
        pack(batch((1, 1), (100, 100)));
        assert_eq!(heard.last(), (100, 1150));

        // Two of the mods came with it, and another one is here by now.
        (left.pack, left.mods.count) = (Amount::default(), 3);
        together.expect(of, left);
        let mods = together.batch(Lot::Mods, left.mods);
        mods(batch((0, 2), (0, 900)));
        let last = heard.0.lock().unwrap().last().unwrap().clone();
        assert_eq!((last.have.mods, last.of.mods), (amount(3, 100), of.mods));
        let game = together.batch(Lot::Game, left.game);
        // Nobody had said how long one of them is.
        game(batch((0, 2), (0, 70)));
        assert_eq!(heard.last(), (200, 1170));
        mods(batch((2, 2), (900, 900)));
        game(batch((2, 2), (70, 70)));
        assert_eq!(heard.last(), (1170, 1170));
        of.game.bytes = 70;
        assert_eq!(heard.0.lock().unwrap().last().unwrap().have, of);
    }

    #[test]
    fn what_nobody_expected_is_what_its_batches_say() {
        let heard = Heard(Mutex::default());
        let tell = |stage| heard.hear(stage);
        let together = Together::new(&tell);
        let one = together.batch(Lot::Mods, Amount::default());
        one(batch((0, 2), (30, 100)));
        assert_eq!(heard.last(), (30, 100));
        let other = together.batch(Lot::Mods, Amount::default());
        one(batch((2, 2), (100, 100)));
        other(batch((0, 1), (0, 10)));
        assert_eq!(heard.last(), (100, 110));
    }

    #[test]
    fn half_a_file_counts_before_anybody_knows_how_much_comes_in_all() {
        let heard = Heard(Mutex::default());
        let tell = |stage| heard.hear(stage);
        let together = Together::new(&tell);
        together.expect_anything();
        let pack = together.batch(Lot::Pack, amount(1, 70));
        pack(batch((0, 1), (30, 100)));
        assert_eq!(heard.last(), (30, 100));
        // Somebody finds it out while the file comes.
        let of = Lots {
            pack: amount(1, 100),
            mods: amount(2, 50),
            ..Lots::default()
        };
        let mut left = of;
        left.pack.bytes = 70;
        together.expect(of, left);
        assert_eq!(heard.last(), (30, 150));
        pack(batch((1, 1), (100, 100)));
        assert_eq!(heard.last(), (100, 150));
    }

    #[test]
    fn a_loader_that_has_to_come_to_say_what_it_takes_is_part_of_the_whole() {
        let heard = Heard(Mutex::default());
        let tell = |stage| heard.hear(stage);
        let together = Together::new(&tell);
        let mut of = Lots {
            pack: amount(1, 100),
            mods: amount(2, 500),
            loader: amount(0, 45),
            ..Lots::default()
        };
        together.expect(of, of);
        let pack = together.batch(Lot::Pack, of.pack);
        pack(batch((1, 1), (100, 100)));
        together.lists(LoaderKind::Forge);
        let installer = together.batch_of_unknown(Lot::Loader);
        installer(batch((0, 1), (0, 0)));
        assert_eq!(heard.last(), (100, 645));
        installer(batch((0, 1), (4, 9)));
        assert_eq!(heard.last(), (104, 645));
        assert!(heard.0.lock().unwrap().last().unwrap().is_listing);
        installer(batch((1, 1), (9, 9)));

        // It takes a little more than most do.
        of.loader = amount(3, 40);
        let left = Lots {
            pack: Amount::default(),
            ..of
        };
        together.expect(of, left);
        assert_eq!(heard.last(), (109, 649));
        assert!(!heard.0.lock().unwrap().last().unwrap().is_listing);
        let rest = together.batch(Lot::Loader, left.loader);
        rest(batch((3, 3), (40, 40)));
        assert_eq!(heard.last(), (149, 649));
    }
}
