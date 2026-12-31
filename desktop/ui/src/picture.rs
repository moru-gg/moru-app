//! Pictures, made to the size they are shown in before the graphics card sees them.
//!
//! A pack's cover is 1920 px wide and a mod's icon 512; drawn as they are they would flicker when small and take
//! hundreds of megabytes. So each is read, cut and shrunk off the main thread, once for every size it appears in. Of a
//! large one that is shown small there is a copy on the disk, so that it needn't be unpacked the next time.
//!
//! A long list scrolled fast passes hundreds of them. Only a few are made at a time, what is in sight before what is
//! about to be, and what has gone by before its turn came isn't made at all. Those that are more than a screen away, or on
//! a page that nobody is at any more, are let go: by the program, and by the graphics card. A trace of each stays, so that
//! nothing flickers where it comes back.

mod copies;

use std::{
    collections::HashMap,
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

use gpui::{
    App, AssetSource, Bounds, Corners, DevicePixels, Element, ElementId, Global, GlobalElementId,
    ImageFrame, InspectorElementId, IntoElement, LayoutId, Pixels, Priority, Refineable as _,
    RenderImage, SharedString, Size, Style, StyleRefinement, Styled, Task, Window, canvas, point,
    px, size,
};
use image::{DynamicImage, RgbaImage, imageops};

use copies::{Copies, Stamp};

/// How long one stays that is out of sight: whoever goes to and fro between pages finds each as it was.
const LINGER: Duration = Duration::from_secs(10 * 60);
/// How long nobody has looked at moru for them to go at once: a game has more use for the memory.
const AWAY: Duration = Duration::from_secs(60);
/// How often it is looked whether some may go, as long as there are any.
const LOOKS: Duration = Duration::from_secs(20);
/// How much all may take at least before those out of sight go at once, in bytes, and how many times what a window can show
/// at once that may be. What it does show is never let go.
const ROOM: usize = 32 << 20;
const WINDOWS: f32 = 3.;
/// How many pixels a trace has, and how many a picture has at most to leave one: a larger one would be too coarse.
const TRACE: f32 = 400.;
const TRACED: u32 = 512 * 512;
/// How many traces there are at most. All of them are less than a megabyte.
const TRACES: usize = 512;
/// Those that are ready within so long are shown together, as the whole window is drawn for them.
const TOGETHER: Duration = Duration::from_millis(50);
/// How long after the start it is looked which copies are of no use any more: nothing else should have to wait for it.
const TIDY: Duration = Duration::from_secs(30);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Shrink {
    Smooth,
    /// Eight pixels of a skin stay eight squares.
    Pixels,
}

/// What is done to a picture once it has its size: a blur, a shade that has more to it than two colours.
///
/// The name tells one finish from another, so it says everything the outcome depends on.
#[derive(Clone, Debug)]
pub struct Finish {
    name: SharedString,
    apply: fn(&mut RgbaImage, &str),
    /// What is left of the picture, where that is all that becomes of it.
    leaves: Option<Bounds<f32>>,
}

impl Finish {
    /// `apply` is given the picture and the name.
    pub fn new(name: impl Into<SharedString>, apply: fn(&mut RgbaImage, &str)) -> Self {
        Self {
            name: name.into(),
            apply,
            leaves: None,
        }
    }

    /// It only comes closer, to this part of the picture: 0 is the left and the upper edge, 1 the other one.
    pub fn leaving(mut self, part: Bounds<f32>) -> Self {
        self.leaves = Some(part);
        self
    }
}

impl PartialEq for Finish {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name
    }
}

impl Eq for Finish {}

impl std::hash::Hash for Finish {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.name.hash(state);
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Key {
    path: SharedString,
    size: Size<DevicePixels>,
    /// Which part stays when the shape differs, in tenths of a percent.
    focus: (u16, u16),
    fill: Fill,
    shrink: Shrink,
    finish: Option<Finish>,
}

/// What becomes of a picture that hasn't the shape of its box.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
enum Fill {
    /// It is cut, as `object-fit: cover` does.
    #[default]
    Cut,
    /// All of it is there and the box isn't full, as `contain` does.
    Whole,
    /// It is cut, but for one so wide that its title would be: that is there as a whole, on a soft ground of its own colours.
    Filling,
    /// All of it is there on such a ground, a small one no larger than this.
    Grounded(u32),
}

/// What is in sight, and a screen more above it and below.
fn with_what_is_near(sight: Bounds<Pixels>) -> Bounds<Pixels> {
    let screen = sight.size.height;
    Bounds {
        origin: point(sight.left(), sight.top() - screen),
        size: size(sight.size.width, screen * 3.),
    }
}

/// What stays the same while a picture is asked for in one size after another.
type Same = (SharedString, Option<Finish>);

#[derive(Default)]
enum Slot {
    /// Its turn hasn't come.
    #[default]
    Waiting,
    Loading(#[allow(dead_code)] Task<()>),
    Ready(Arc<RenderImage>),
    /// Not there, or not a picture.
    Missing,
}

/// Why somebody asks for one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Asked {
    InSight,
    /// It is no more than a screen away, or may be chosen next.
    Near,
    /// The same, and it is made even if nobody asks again.
    Ahead,
}

/// What was made of a picture, and what will stand in its place for the moment it takes to make it again.
struct Made {
    image: ImageFrame,
    trace: Option<ImageFrame>,
    /// How large the picture is itself.
    of: (u32, u32),
}

#[derive(Default)]
struct Kept {
    slot: Slot,
    trace: Option<Arc<RenderImage>>,
    of: (u32, u32),
    bytes: usize,
    /// The frame it was last asked for in, and which one of all that were.
    frame: u64,
    turn: u64,
    in_sight: bool,
    ahead: bool,
    /// Since when no frame has asked for it.
    left: Option<Instant>,
}

#[derive(Default)]
struct Gallery {
    kept: HashMap<Key, Kept>,
    /// The size a picture was last ready in, shown until the size now asked for is.
    latest: HashMap<Same, Key>,
    /// Of those that were let go, with the turn it was then.
    traces: HashMap<Key, (u64, Arc<RenderImage>)>,
    /// Those whose turn hasn't come.
    waiting: Vec<Key>,
    loading: usize,
    bytes: usize,
    /// How much they may take in the window there is.
    room: usize,
    /// Since when nobody looks at moru.
    away: Option<Instant>,
    /// The number of the frame that is being drawn.
    frame: u64,
    turn: u64,
    /// Somebody looks when those that nobody asks for any more may go.
    is_clearing: bool,
    /// Some are ready that are shown in a moment.
    are_ready: bool,
    /// What a row of a list asks for while it is being built.
    of_row: Option<Vec<Key>>,
    copies: Option<Copies>,
}

impl Global for Gallery {}

/// Whether some that are in sight aren't there yet, or aren't drawn.
pub fn are_pictures_coming(cx: &App) -> bool {
    let gallery = cx.global::<Gallery>();
    gallery.are_ready || gallery.kept.values().any(Kept::is_awaited)
}

/// Whether moru is what somebody looks at just now. While it isn't, what is out of sight goes sooner.
pub fn moru_is_in_front(is_in_front: bool, cx: &mut App) {
    let now = cx.background_executor().now();
    let away = &mut cx.global_mut::<Gallery>().away;
    *away = match is_in_front {
        true => None,
        false => away.or(Some(now)),
    };
}

pub(crate) fn init(cx: &mut App) {
    cx.set_global(Gallery::default());
    let closed = cx.on_window_closed(|cx, _| {
        if cx.windows().is_empty() {
            Gallery::let_all_go(cx);
        }
    });
    closed.detach();
}

/// Has small copies of large pictures kept in this folder, so that no large one has to be unpacked twice.
pub fn keep_copies(folder: PathBuf, cx: &mut App) {
    let copies = Copies::within(folder);
    cx.global_mut::<Gallery>().copies = Some(copies.clone());
    let wait = cx.background_executor().timer(TIDY);
    let tidy = async move {
        wait.await;
        copies.tidy();
    };
    cx.background_executor()
        .spawn_with_priority(Priority::Low, tidy)
        .detach();
}

/// Belongs into every window, once: when a frame is drawn, the pictures that aren't in it are on their way out.
pub fn letting_pictures_go() -> impl IntoElement {
    let end = |_, (), window: &mut Window, cx: &mut App| {
        let all = device(window.viewport_size(), window).map(|side| side.0 as f32);
        let bytes = all.width * all.height * 4.;
        cx.global_mut::<Gallery>().room = ROOM.max((bytes * WINDOWS) as usize);
        Gallery::end_frame(cx);
    };
    canvas(|_, _, _| {}, end).absolute()
}

/// The pictures of a row, so that they can stay while it is close by.
pub(crate) struct OfRow(Vec<Key>);

impl OfRow {
    /// None if there are none in what is drawn here.
    pub fn of<Drawn>(cx: &mut App, draw: impl FnOnce(&mut App) -> Drawn) -> (Drawn, Option<Self>) {
        let around = cx.global_mut::<Gallery>().of_row.replace(Vec::new());
        let drawn = draw(cx);
        let gallery = cx.global_mut::<Gallery>();
        let own = std::mem::replace(&mut gallery.of_row, around).unwrap_or_default();
        if let Some(around) = &mut gallery.of_row {
            around.extend(own.iter().cloned());
        }
        (drawn, (!own.is_empty()).then_some(Self(own)))
    }

    /// The row isn't built any more, but may be scrolled back in at any moment.
    pub fn stay(&self, cx: &mut App) {
        for key in &self.0 {
            Gallery::get(key.clone(), Asked::Near, cx);
        }
    }
}

fn device(size: Size<Pixels>, window: &Window) -> Size<DevicePixels> {
    size.map(|side| DevicePixels((f32::from(side) * window.scale_factor()).round() as i32))
}

impl Key {
    fn same(&self) -> Same {
        (self.path.clone(), self.finish.clone())
    }

    /// Whether what is seen in both is the same, if not in the same size.
    fn is_alike(&self, other: &Self) -> bool {
        (self.fill, self.focus) == (other.fill, other.focus)
    }

    /// How much larger or smaller a picture is in it than it is itself.
    fn scale(&self, (width, height): (u32, u32)) -> f32 {
        let across = self.size.width.0 as f32 / width as f32;
        let down = self.size.height.0 as f32 / height as f32;
        match self.fill {
            Fill::Whole | Fill::Grounded(_) => across.min(down),
            Fill::Filling if is_banner(width, height) => across.min(down),
            Fill::Cut | Fill::Filling => across.max(down),
        }
    }

    fn focus(&self) -> (f32, f32) {
        let share = |tenths: u16| f32::from(tenths) / 1000.;
        (share(self.focus.0), share(self.focus.1))
    }

    /// The part of a picture of this size that is seen in it: 0 is the left and the upper edge, 1 the other one. None where
    /// something else becomes of it than being cut.
    fn part(&self, of: (u32, u32)) -> Option<Bounds<f32>> {
        let is_cut = match self.fill {
            Fill::Cut => true,
            Fill::Filling => !is_banner(of.0, of.1),
            Fill::Whole | Fill::Grounded(_) => false,
        };
        let leaves = match &self.finish {
            Some(finish) => finish.leaves?,
            None => Bounds::new(point(0., 0.), size(1., 1.)),
        };
        is_cut.then(|| {
            let to = (self.size.width.0 as u32, self.size.height.0 as u32);
            let (at, part) = cut(of, to, self.focus());
            let (across, down) = (of.0 as f32, of.1 as f32);
            let part = size(part.0 as f32 / across, part.1 as f32 / down);
            Bounds {
                origin: point(
                    at.0 as f32 / across + part.width * leaves.origin.x,
                    at.1 as f32 / down + part.height * leaves.origin.y,
                ),
                size: size(
                    part.width * leaves.size.width,
                    part.height * leaves.size.height,
                ),
            }
        })
    }

    /// Where what is seen in this one lies in the box of the other: 0 is the left and the upper edge of that, 1 the other one.
    fn lies_in(&self, other: &Self, of: (u32, u32)) -> Option<Bounds<f32>> {
        let (own, all) = (self.part(of)?, other.part(of)?);
        Some(Bounds {
            origin: point(
                (own.origin.x - all.origin.x) / all.size.width,
                (own.origin.y - all.origin.y) / all.size.height,
            ),
            size: size(
                own.size.width / all.size.width,
                own.size.height / all.size.height,
            ),
        })
    }
}

impl Gallery {
    fn get(key: Key, asked: Asked, cx: &mut App) -> Option<Arc<RenderImage>> {
        if key.size.width.0 <= 0 || key.size.height.0 <= 0 {
            return None;
        }
        let gallery = cx.global_mut::<Self>();
        if let Some(of_row) = &mut gallery.of_row
            && !of_row.contains(&key)
        {
            of_row.push(key.clone());
        }
        gallery.turn += 1;
        if let Some(kept) = gallery.kept.get_mut(&key) {
            kept.is_asked_for(asked, gallery.frame, gallery.turn);
            match &kept.slot {
                Slot::Ready(image) => return Some(image.clone()),
                Slot::Missing => return None,
                Slot::Waiting | Slot::Loading(_) => {}
            }
        } else if !(gallery.latest.contains_key(&key.same()) && gallery.is_coming(&key)) {
            // While a window is being resized every frame asks for another size: one at a time is made.
            let mut kept = Kept::default();
            kept.is_asked_for(asked, gallery.frame, gallery.turn);
            gallery.kept.insert(key.clone(), kept);
            gallery.waiting.push(key.clone());
            Self::go_on(cx);
        }
        let gallery = cx.global_mut::<Self>();
        let before = gallery.latest.get(&key.same());
        // The same in another size is sharper, but one that is cut in another way is something else.
        if !before.is_some_and(|before| before.is_alike(&key))
            && let Some((_, trace)) = gallery.traces.get(&key)
        {
            return Some(trace.clone());
        }
        let before = gallery.kept.get_mut(before?)?;
        before.is_asked_for(asked, gallery.frame, gallery.turn);
        match &before.slot {
            Slot::Ready(image) => Some(image.clone()),
            _ => None,
        }
    }

    /// The same for one that begins with what a card has of the same file, and where that lies in its box. None for the place
    /// where the picture is its own.
    fn get_or_its_card(key: Key, asked: Asked, cx: &mut App) -> Option<Drawn> {
        let image = Self::get(key.clone(), asked, cx).map(|image| (image, None));
        let gallery = cx.global_mut::<Self>();
        let kept = gallery.kept.get(&key).map(|kept| &kept.slot);
        let before = gallery.latest.get(&key.same());
        let is_own = matches!(kept, Some(Slot::Ready(_) | Slot::Missing))
            || before.is_some_and(|before| before.is_alike(&key))
            || gallery.traces.contains_key(&key);
        if is_own {
            return image;
        }
        let cards = gallery.latest.values().filter_map(|card| {
            let kept = gallery.kept.get(card).filter(|_| card.path == key.path)?;
            Some((card.lies_in(&key, kept.of)?, card.clone()))
        });
        let box_of_it = Bounds::new(point(0., 0.), size(1., 1.));
        let covered = |there: &Bounds<f32>| {
            let seen = there.intersect(&box_of_it).size;
            seen.width * seen.height
        };
        let most = cards.max_by(|(one, _), (other, _)| covered(one).total_cmp(&covered(other)));
        let Some((there, card)) = most else {
            return image;
        };
        let card = gallery.kept.get_mut(&card)?;
        card.is_asked_for(asked, gallery.frame, gallery.turn);
        match &card.slot {
            Slot::Ready(card) => Some((card.clone(), Some(there))),
            _ => image,
        }
    }

    fn is_coming(&self, wanted: &Key) -> bool {
        self.kept.iter().any(|(key, kept)| {
            key.path == wanted.path
                && key.finish == wanted.finish
                && matches!(kept.slot, Slot::Waiting | Slot::Loading(_))
        })
    }

    /// The one whose turn it is: what is in sight, from the top on, and then what is near. Forgets those that have gone by.
    fn next(&mut self) -> Option<Key> {
        let Self {
            kept,
            waiting,
            frame,
            ..
        } = self;
        waiting.retain(|key| {
            let wanted = kept
                .get(key)
                .is_some_and(|kept| kept.ahead || kept.frame + 1 >= *frame);
            if !wanted {
                kept.remove(key);
            }
            wanted
        });
        let rank = |ix: &usize| {
            let kept = &kept[&waiting[*ix]];
            (!kept.in_sight, u64::MAX - kept.frame, kept.turn)
        };
        let next = (0..waiting.len()).min_by_key(rank)?;
        Some(waiting.swap_remove(next))
    }

    /// Begins as many as there is room for.
    fn go_on(cx: &mut App) {
        // The rest of the computer has something to do as well, a game that is starting for one.
        let most = (cx.background_executor().num_cpus() / 2).clamp(2, 6);
        while cx.global::<Self>().loading < most {
            let Some(key) = cx.global_mut::<Self>().next() else {
                break;
            };
            let load = Self::load(key.clone(), cx);
            let gallery = cx.global_mut::<Self>();
            if let Some(kept) = gallery.kept.get_mut(&key) {
                kept.slot = Slot::Loading(load);
                gallery.loading += 1;
            }
        }
    }

    fn load(key: Key, cx: &mut App) -> Task<()> {
        let files = cx.asset_source().clone();
        let copies = cx.global::<Self>().copies.clone();
        let work = cx
            .background_executor()
            .spawn_with_priority(Priority::Low, {
                let key = key.clone();
                async move { make(&*files, copies.as_ref(), &key) }
            });
        cx.spawn(async move |cx| {
            let made = work.await;
            cx.update(|cx| {
                let gallery = cx.global_mut::<Self>();
                gallery.loading -= 1;
                let Some(kept) = gallery.kept.get_mut(&key) else {
                    return;
                };
                let in_sight = kept.in_sight;
                match made {
                    Ok(Made { image, trace, of }) => {
                        let drawn = |image| Arc::new(RenderImage::from_frames([image]));
                        (kept.bytes, kept.of) = (image.as_bytes().len(), of);
                        (kept.slot, kept.trace) = (Slot::Ready(drawn(image)), trace.map(drawn));
                        gallery.bytes += kept.bytes;
                        gallery.latest.insert(key.same(), key);
                        Self::make_room(cx);
                    }
                    Err(error) => {
                        log::warn!("the picture {} can't be shown: {error:#}", key.path);
                        kept.slot = Slot::Missing;
                    }
                }
                Self::go_on(cx);
                if in_sight {
                    Self::show(cx);
                }
            });
        })
    }

    /// Has those that are ready drawn: at once if no other is awaited, and else with all that are ready in a moment.
    fn show(cx: &mut App) {
        let gallery = cx.global_mut::<Self>();
        if !gallery.kept.values().any(Kept::is_awaited) {
            gallery.are_ready = false;
            return cx.refresh_windows();
        }
        if std::mem::replace(&mut gallery.are_ready, true) {
            return;
        }
        cx.spawn(async move |cx| {
            cx.background_executor().timer(TOGETHER).await;
            cx.update(|cx| {
                if std::mem::take(&mut cx.global_mut::<Self>().are_ready) {
                    cx.refresh_windows();
                }
            });
        })
        .detach();
    }

    /// What wasn't asked for in the frame that has just been drawn is out of sight.
    fn end_frame(cx: &mut App) {
        let now = cx.background_executor().now();
        let gallery = cx.global_mut::<Self>();
        let mut leave = false;
        for kept in gallery.kept.values_mut() {
            // That one isn't there is good to know for the next time.
            if kept.frame < gallery.frame && !matches!(kept.slot, Slot::Missing) {
                kept.left.get_or_insert(now);
                (kept.in_sight, leave) = (false, true);
            }
        }
        gallery.frame += 1;
        if leave {
            Self::clear(cx);
        }
    }

    /// The last window is closed, for a game maybe: that has more use for the memory.
    fn let_all_go(cx: &mut App) {
        let now = cx.background_executor().now();
        for kept in cx.global_mut::<Self>().kept.values_mut() {
            kept.left.get_or_insert(now);
        }
        if Self::let_go(Duration::ZERO, cx).is_some() {
            Self::clear(cx);
        }
    }

    /// Lets those that leave go when it is time for each.
    fn clear(cx: &mut App) {
        if std::mem::replace(&mut cx.global_mut::<Self>().is_clearing, true) {
            return;
        }
        cx.spawn(async move |cx| {
            let mut wait = Some(LOOKS);
            while let Some(next) = wait {
                cx.background_executor().timer(next).await;
                wait = cx.update(|cx| {
                    let next = Self::let_go(Self::linger(cx), cx);
                    cx.global_mut::<Self>().is_clearing = next.is_some();
                    // Somebody may have turned to something else by then.
                    next.map(|next| next.min(LOOKS))
                });
            }
        })
        .detach();
    }

    /// How long one may stay out of sight as things are.
    fn linger(cx: &App) -> Duration {
        let now = cx.background_executor().now();
        let away = cx.global::<Self>().away;
        match away.is_some_and(|since| now.saturating_duration_since(since) >= AWAY) {
            true => Duration::ZERO,
            false => LINGER,
        }
    }

    /// Lets go of all that have been out of sight for so long. Gives when the next one will have been.
    fn let_go(after: Duration, cx: &mut App) -> Option<Duration> {
        let now = cx.background_executor().now();
        let (mut gone, mut next) = (Vec::new(), None::<Duration>);
        for (key, kept) in &cx.global::<Self>().kept {
            let Some(left) = kept.left else { continue };
            let mut rest = (left + after).saturating_duration_since(now);
            if matches!(kept.slot, Slot::Loading(_)) {
                // It can't be let go before it is there.
                rest = rest.max(Duration::from_secs(1));
            }
            match rest.is_zero() {
                true => gone.push(key.clone()),
                false => next = Some(next.map_or(rest, |next| next.min(rest))),
            }
        }
        Self::drop_all(gone, cx);
        next
    }

    /// When all together are too much, those that left first don't linger.
    fn make_room(cx: &mut App) {
        let gallery = cx.global::<Self>();
        let room = gallery.room.max(ROOM);
        if gallery.bytes <= room {
            return;
        }
        let ready = gallery.kept.iter();
        let ready = ready.filter(|(_, kept)| matches!(kept.slot, Slot::Ready(_)));
        let mut leave: Vec<_> = ready
            .filter_map(|(key, kept)| Some((kept.left?, kept.bytes, key.clone())))
            .collect();
        leave.sort_unstable_by_key(|(left, ..)| *left);
        let mut bytes = gallery.bytes;
        let gone = leave.into_iter().map_while(|(_, of_it, key)| {
            let is_too_much = bytes > room;
            bytes -= of_it;
            is_too_much.then_some(key)
        });
        Self::drop_all(gone.collect(), cx);
    }

    fn drop_all(gone: Vec<Key>, cx: &mut App) {
        if gone.is_empty() {
            return;
        }
        let gallery = cx.global_mut::<Self>();
        let mut images = Vec::new();
        for key in gone {
            let Some(kept) = gallery.kept.remove(&key) else {
                continue;
            };
            gallery.bytes -= kept.bytes;
            if let Slot::Ready(image) = kept.slot {
                images.push(image);
            }
            if let Some(trace) = kept.trace {
                gallery.traces.insert(key, (gallery.turn, trace));
            }
        }
        while gallery.traces.len() > TRACES {
            let oldest = gallery.traces.iter().min_by_key(|(_, (turn, _))| *turn);
            let Some(oldest) = oldest.map(|(key, _)| key.clone()) else {
                break;
            };
            gallery.traces.remove(&oldest);
        }
        let kept = &gallery.kept;
        gallery.latest.retain(|_, key| kept.contains_key(key));
        gallery.waiting.retain(|key| kept.contains_key(key));
        for image in images {
            cx.drop_image(image, None);
        }
    }
}

impl Kept {
    /// Whether somebody looks at the place where it will be.
    fn is_awaited(&self) -> bool {
        self.in_sight && matches!(self.slot, Slot::Waiting | Slot::Loading(_))
    }

    fn is_asked_for(&mut self, asked: Asked, frame: u64, turn: u64) {
        (self.frame, self.turn, self.left) = (frame, turn, None);
        self.in_sight = asked == Asked::InSight;
        self.ahead |= asked == Asked::Ahead;
    }
}

/// Unpacks a picture, or its copy if there is one, and makes of it what is asked for.
fn make(files: &dyn AssetSource, copies: Option<&Copies>, key: &Key) -> anyhow::Result<Made> {
    let copies = copies.filter(|_| key.shrink == Shrink::Smooth);
    let copies = copies.and_then(|copies| Some((copies, Stamp::of(&key.path)?)));
    let is_enough = |size| copies::is_enough(key.scale(size));
    if let Some((copies, stamp)) = copies
        && let Some(copy) = copies.find(&key.path, stamp, is_enough)
    {
        return shape(copy, key);
    }
    let bytes = files
        .load(&key.path)?
        .ok_or_else(|| anyhow::anyhow!("there is no such file"))?;
    let source = image::load_from_memory(&bytes)?;
    // It is as large as a picture for a card, and there may be several at a time.
    drop(bytes);
    let of = (source.width(), source.height());
    if let Some((copies, stamp)) = copies
        && let Some((width, height)) = copies::size(of, key.scale(of))
    {
        let copy = source.resize_exact(width, height, imageops::FilterType::CatmullRom);
        drop(source);
        if let Err(error) = copies.keep(&key.path, stamp, &copy) {
            log::info!("no copy of {} can be kept: {error}", key.path);
        }
        return shape(copy, key);
    }
    shape(source, key)
}

/// Cuts the part that is seen, as `object-fit: cover` does, and shrinks it; or leaves it whole, as `contain` does.
fn shape(source: DynamicImage, key: &Key) -> anyhow::Result<Made> {
    let source = source.into_rgba8();
    let (width, height) = (key.size.width.0 as u32, key.size.height.0 as u32);
    let focus = key.focus();
    let (width, height) = match key.fill {
        Fill::Whole => inside(source.dimensions(), (width, height)),
        Fill::Cut | Fill::Filling | Fill::Grounded(_) => (width, height),
    };
    let mut made = match key.fill {
        Fill::Grounded(most) => grounded(&source, width, height, most),
        Fill::Filling if is_banner(source.width(), source.height()) => {
            grounded(&source, width, height, height)
        }
        Fill::Cut | Fill::Filling | Fill::Whole => cover(&source, width, height, focus, key.shrink),
    };
    if let Some(finish) = &key.finish {
        (finish.apply)(&mut made, &finish.name);
    }
    for pixel in made.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    let frame = |made: RgbaImage| {
        let (width, height) = made.dimensions();
        ImageFrame::from_bgra(width, height, made.into_raw(), Duration::ZERO)
    };
    let trace = (width * height <= TRACED).then(|| trace(&made));
    Ok(Made {
        image: frame(made)?,
        trace: trace.map(frame).transpose()?,
        of: source.dimensions(),
    })
}

fn trace(made: &RgbaImage) -> RgbaImage {
    let (width, height) = made.dimensions();
    let scale = (TRACE / (width * height) as f32).sqrt().min(1.);
    let side = |side: u32| ((side as f32 * scale).round() as u32).max(1);
    imageops::resize(
        made,
        side(width),
        side(height),
        imageops::FilterType::Triangle,
    )
}

/// The largest size of the same shape that has room.
fn inside((width, height): (u32, u32), room: (u32, u32)) -> (u32, u32) {
    let scale = (room.0 as f32 / width as f32).min(room.1 as f32 / height as f32);
    let side = |side: u32| ((side as f32 * scale).round() as u32).max(1);
    (side(width), side(height))
}

/// What is left of a picture that is cut to the shape of a box: where that begins and how large it is, in its own pixels.
fn cut(of: (u32, u32), to: (u32, u32), focus: (f32, f32)) -> ((u32, u32), (u32, u32)) {
    let (from_width, from_height) = (of.0 as f32, of.1 as f32);
    let scale = (to.0 as f32 / from_width).max(to.1 as f32 / from_height);
    let part = (
        (to.0 as f32 / scale).round().clamp(1., from_width),
        (to.1 as f32 / scale).round().clamp(1., from_height),
    );
    let at = (
        ((from_width - part.0) * focus.0).round() as u32,
        ((from_height - part.1) * focus.1).round() as u32,
    );
    (at, (part.0 as u32, part.1 as u32))
}

fn cover(
    source: &RgbaImage,
    width: u32,
    height: u32,
    focus: (f32, f32),
    shrink: Shrink,
) -> RgbaImage {
    let (at, part) = cut(source.dimensions(), (width, height), focus);
    let part = imageops::crop_imm(source, at.0, at.1, part.0, part.1);
    let filter = match shrink {
        Shrink::Smooth => imageops::FilterType::CatmullRom,
        Shrink::Pixels => imageops::FilterType::Nearest,
    };
    imageops::resize(&*part, width, height, filter)
}

/// Whether it is so much wider than high that little of it would be left in any box of moru.
fn is_banner(width: u32, height: u32) -> bool {
    width * 10 > height * 22
}

/// One whose longer side has fewer pixels is small: as high as its box it would only be coarse.
const SMALL: u32 = 128;

/// All of a picture in the middle of a box, and its own colours around it. A small one isn't made higher than `most`.
fn grounded(source: &RgbaImage, width: u32, height: u32, most: u32) -> RgbaImage {
    let is_small = source.width().max(source.height()) < SMALL;
    let room = match is_small {
        true => (width, (height * 62 / 100).min(most).max(1)),
        false => (width, height),
    };
    let (across, down) = inside(source.dimensions(), room);
    let mut whole = imageops::resize(source, across, down, imageops::FilterType::CatmullRom);
    if is_small {
        round(&mut whole, most as f32 / 16.);
    }
    let mut made = ground(source, width, height);
    let middle = |side: u32, of: u32| i64::from(side.saturating_sub(of) / 2);
    let (x, y) = (middle(width, across), middle(height, down));
    imageops::overlay(&mut made, &whole, x, y);
    made
}

/// The colours of a picture all over a box, so soft that nothing can be made out in them, and fainter than it.
fn ground(source: &RgbaImage, width: u32, height: u32) -> RgbaImage {
    // Of so few pixels that a blur takes next to no time. What is lost with the others wouldn't be seen in it.
    let small = cover(source, 64, 40, (0.5, 0.5), Shrink::Smooth);
    let small = imageops::blur(&small, 6.);
    let mut ground = imageops::resize(&small, width, height, imageops::FilterType::CatmullRom);
    for pixel in ground.pixels_mut() {
        pixel[3] = (u32::from(pixel[3]) * 72 / 100) as u8;
    }
    ground
}

/// Takes away what is outside of round corners.
fn round(picture: &mut RgbaImage, radius: f32) {
    let (width, height) = picture.dimensions();
    let beyond = |at: u32, side: u32| {
        let (at, side) = (at as f32 + 0.5, side as f32);
        (radius - at).max(at - (side - radius)).max(0.)
    };
    for (x, y, pixel) in picture.enumerate_pixels_mut() {
        let far = beyond(x, width).hypot(beyond(y, height));
        let seen = (radius - far + 0.5).clamp(0., 1.);
        pixel[3] = (f32::from(pixel[3]) * seen) as u8;
    }
}

/// How it stands with a picture that is wanted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ready {
    /// There is something to draw, if only in another size.
    Now,
    Soon,
    /// There is no such file, or it isn't a picture.
    Never,
}

pub struct Picture {
    path: SharedString,
    focus: (f32, f32),
    fill: Fill,
    radii: Corners<Pixels>,
    shrink: Shrink,
    /// The size it is made in, if that isn't the one it is drawn in.
    made: Option<Size<Pixels>>,
    finish: Option<Finish>,
    begins_with_its_card: bool,
    style: StyleRefinement,
}

/// What is drawn, and where it lies in the box if it was cut for another one.
type Drawn = (Arc<RenderImage>, Option<Bounds<f32>>);

/// A picture that fills the box it is given, cut where the shapes differ.
pub fn picture(path: impl Into<SharedString>) -> Picture {
    Picture {
        path: path.into(),
        focus: (50., 50.),
        fill: Fill::default(),
        radii: Corners::default(),
        shrink: Shrink::Smooth,
        made: None,
        finish: None,
        begins_with_its_card: false,
        style: StyleRefinement::default(),
    }
}

impl Picture {
    /// Which part stays, as `object-position` in percent.
    pub fn focus(mut self, x: f32, y: f32) -> Self {
        self.focus = (x, y);
        self
    }
    /// All of it in the middle of its box, which it doesn't fill where the shapes differ.
    pub fn whole(mut self) -> Self {
        self.fill = Fill::Whole;
        self
    }
    /// Cut like any other, but all of it on its own colours if it is so wide that what is written on it would be cut.
    pub fn filling(mut self) -> Self {
        self.fill = Fill::Filling;
        self
    }
    /// All of it in the middle of its box, as high as that, and around it its own colours, large and soft. One of few pixels
    /// is no higher than `most`.
    pub fn grounded(mut self, most: u32) -> Self {
        self.fill = Fill::Grounded(most);
        self
    }
    pub fn round(mut self, radius: f32) -> Self {
        self.radii = Corners::all(px(radius));
        self
    }
    /// Only the upper corners, for a picture at the head of a card.
    pub fn round_top(mut self, radius: f32) -> Self {
        self.radii = Corners {
            top_left: px(radius),
            top_right: px(radius),
            ..Corners::default()
        };
        self
    }
    pub fn pixelated(mut self) -> Self {
        self.shrink = Shrink::Pixels;
        self
    }
    /// For one that is growing or shrinking: made once, in the size it will come to.
    pub fn made_for(mut self, size: Size<Pixels>) -> Self {
        self.made = Some(size);
        self
    }
    pub fn finished(mut self, finish: Finish) -> Self {
        self.finish = Some(finish);
        self
    }
    /// Until it is cut, what a card has of the same file is drawn where that lies in it. A card may have less of it: at the edges
    /// it is only much like it then, so something should lie over these.
    pub fn begins_with_its_card(mut self) -> Self {
        self.begins_with_its_card = true;
        self
    }

    /// Makes it ready in a size before it is shown.
    pub fn prepare(&self, size: Size<Pixels>, window: &Window, cx: &mut App) {
        Gallery::get(self.key(size, window), Asked::Ahead, cx);
    }

    /// How it stands with it, in the size it is made for or else in this one. It is on its way from then on, as if it
    /// were drawn.
    pub fn ready(&self, size: Size<Pixels>, window: &Window, cx: &mut App) -> Ready {
        let key = self.key(self.made.unwrap_or(size), window);
        if Gallery::get(key.clone(), Asked::InSight, cx).is_some() {
            return Ready::Now;
        }
        match cx.global::<Gallery>().kept.get(&key) {
            Some(kept) if matches!(kept.slot, Slot::Missing) => Ready::Never,
            _ => Ready::Soon,
        }
    }

    fn key(&self, size: Size<Pixels>, window: &Window) -> Key {
        Key {
            path: self.path.clone(),
            size: device(size, window),
            focus: ((self.focus.0 * 10.) as u16, (self.focus.1 * 10.) as u16),
            fill: match self.fill {
                Fill::Grounded(most) => {
                    Fill::Grounded((most as f32 * window.scale_factor()).round() as u32)
                }
                fill => fill,
            },
            shrink: self.shrink,
            finish: self.finish.clone(),
        }
    }
}

impl Styled for Picture {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl Element for Picture {
    type RequestLayoutState = ();
    type PrepaintState = Option<Drawn>;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let mut style = Style::default();
        style.refine(&self.style);
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Drawn> {
        let sight = window.content_mask().bounds;
        let asked = match bounds.intersects(&sight) {
            true => Asked::InSight,
            false if bounds.intersects(&with_what_is_near(sight)) => Asked::Near,
            // What is scrolled further away is neither read nor kept.
            false => return None,
        };
        let wanted = self
            .made
            .unwrap_or_else(|| window.pixel_snap_bounds(bounds).size);
        let key = self.key(wanted, window);
        let image = match self.begins_with_its_card {
            true => Gallery::get_or_its_card(key, asked, cx),
            false => Gallery::get(key, asked, cx).map(|image| (image, None)),
        };
        image.filter(|_| asked == Asked::InSight)
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        image: &mut Option<Drawn>,
        window: &mut Window,
        _: &mut App,
    ) {
        let Some((image, lies)) = image.take() else {
            return;
        };
        #[cfg(feature = "shots")]
        crate::standing::drawn(&self.path, bounds, window);
        // One made for another size covers the box until the right one is there.
        let made = image.size(0).map(|side| side.0 as f32);
        let across = f32::from(bounds.size.width) / made.width;
        let down = f32::from(bounds.size.height) / made.height;
        let scale = match self.fill {
            Fill::Whole => across.min(down),
            Fill::Cut | Fill::Filling | Fill::Grounded(_) => across.max(down),
        };
        let shown = size(px(made.width * scale), px(made.height * scale));
        let origin = bounds.origin
            + point(
                (bounds.size.width - shown.width) * (self.focus.0 / 100.),
                (bounds.size.height - shown.height) * (self.focus.1 / 100.),
            );
        let covers = Bounds {
            origin,
            size: shown,
        };
        let lies = lies.map(|part| {
            let Size { width, height } = bounds.size;
            Bounds {
                origin: bounds.origin + point(width * part.origin.x, height * part.origin.y),
                size: size(width * part.size.width, height * part.size.height),
            }
        });
        let is_all = lies.is_some_and(|lies| bounds.is_contained_within(&lies));
        // What it lacks at the edges is there as well, if not quite in its place.
        let below = (!is_all).then_some(covers);
        for place in below.into_iter().chain(lies) {
            let drawn = window.paint_image(bounds, place, self.radii, image.clone(), 0, false);
            if let Err(error) = drawn {
                log::error!("the picture {} can't be drawn: {error:#}", self.path);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{borrow::Cow, collections::BTreeMap, fs, path::Path};

    use gpui::{
        AtlasKey, Context, Entity, InteractiveElement, ParentElement, PlatformWindow as _, Render,
        RenderImageParams, ScrollHandle, StatefulInteractiveElement, TestAppContext,
        VisualTestContext, div,
    };
    use image::Rgba;

    use super::*;
    use crate::{Assets, Files, Tone, rows};

    /// A 4:1 strip whose columns tell where they were.
    fn strip() -> RgbaImage {
        RgbaImage::from_fn(400, 100, |x, _| Rgba([(x / 100 * 80) as u8, 0, 0, 255]))
    }

    fn asked_for(gallery: &mut Gallery, name: usize, asked: Asked) -> Key {
        let key = Key {
            path: format!("{name}.png").into(),
            size: size(DevicePixels(16), DevicePixels(16)),
            focus: (500, 500),
            fill: Fill::Cut,
            shrink: Shrink::Smooth,
            finish: None,
        };
        gallery.turn += 1;
        let mut kept = Kept::default();
        kept.is_asked_for(asked, gallery.frame, gallery.turn);
        if gallery.kept.insert(key.clone(), kept).is_none() {
            gallery.waiting.push(key.clone());
        }
        key
    }

    #[test]
    fn what_is_in_sight_comes_before_what_has_gone_by() {
        let mut gallery = Gallery::default();
        let early = asked_for(&mut gallery, 0, Asked::Ahead);
        for name in 1..1_000 {
            gallery.frame += 1;
            asked_for(&mut gallery, name, Asked::InSight);
        }
        // The list stands still now: three are in sight, and one is a little above them.
        let (mut near, mut sight) = (None, Vec::new());
        for _ in 0..4 {
            gallery.frame += 1;
            near = Some(asked_for(&mut gallery, 1_000, Asked::Near));
            sight = (1_001..1_004)
                .map(|name| asked_for(&mut gallery, name, Asked::InSight))
                .collect();
        }
        let next: Vec<_> = std::iter::from_fn(|| gallery.next()).collect();
        // What was asked for ahead of time is made in the end.
        let wanted: Vec<_> = sight.into_iter().chain(near).chain([early]).collect();
        assert_eq!(next, wanted);
        // What was forgotten can be asked for anew.
        assert_eq!(gallery.kept.len(), wanted.len());
    }

    struct Disk;

    impl Files for Disk {
        fn read(&self, path: &str) -> gpui::Result<Option<Cow<'static, [u8]>>> {
            Ok(Some(Cow::Owned(fs::read(path)?)))
        }
    }

    /// Pictures below one another, each half as high as the window. In a list only those in sight are built.
    struct Wall {
        pictures: Vec<SharedString>,
        is_list: bool,
        scroll: ScrollHandle,
    }

    impl Render for Wall {
        fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let half = window.viewport_size().height / 2.;
            let one = move |path: &SharedString| {
                let picture = picture(path.clone()).flex_none().w(px(90.)).h(half);
                picture.into_any_element()
            };
            let all = self.pictures.clone();
            let inside = match self.is_list {
                true => rows(
                    "list",
                    all.len(),
                    1,
                    move |_| half,
                    move |ix, _, _| one(&all[ix]),
                )
                .into_any_element(),
                false => div()
                    .flex()
                    .flex_col()
                    .children(all.iter().map(one))
                    .into_any_element(),
            };
            let scrolls = div().id("wall").size_full().overflow_y_scroll();
            div()
                .size_full()
                .child(scrolls.track_scroll(&self.scroll).child(inside))
                .child(letting_pictures_go())
        }
    }

    struct Seat {
        wall: Entity<Wall>,
        _files: tempfile::TempDir,
        cx: VisualTestContext,
    }

    fn sit(is_list: bool) -> Seat {
        let files = tempfile::tempdir().unwrap();
        let file = |ix: u32| {
            let path = files.path().join(format!("{ix}.png"));
            RgbaImage::new(32, 32).save(&path).unwrap();
            path.to_string_lossy().into_owned().into()
        };
        let pictures = (0..20).map(file).collect();
        let mut cx = TestAppContext::builder()
            .with_assets(Arc::new(Assets(Disk)))
            .build();
        cx.update(|cx| crate::init(Tone::Dark, cx).unwrap());
        let (wall, cx) = cx.add_window_view(|_, _| Wall {
            pictures,
            is_list,
            scroll: ScrollHandle::new(),
        });
        let mut seat = Seat {
            wall,
            _files: files,
            cx,
        };
        seat.settle();
        seat
    }

    impl Seat {
        fn settle(&mut self) {
            self.cx.run_until_parked_with_frame();
            // What is ready is drawn after a moment.
            self.cx.advance_clock(TOGETHER);
            for _ in 0..4 {
                self.cx.run_until_parked_with_frame();
            }
        }

        fn wait(&mut self, time: Duration) {
            self.cx.advance_clock(time);
            self.settle();
        }

        fn change(&mut self, change: impl FnOnce(&mut Wall)) {
            self.wall.update(&mut self.cx, |wall, cx| {
                change(wall);
                cx.notify();
            });
            self.settle();
        }

        /// Scrolls so many times the height of the window down from the top.
        fn scroll_to(&mut self, screens: f32) {
            let high = self.cx.update(|window, _| window.viewport_size().height);
            self.change(|wall| wall.scroll.set_offset(point(px(0.), -high * screens)));
        }

        /// The numbers of those the program has, and what each is to the graphics card.
        fn held(&mut self) -> BTreeMap<usize, AtlasKey> {
            let kept = |cx: &App| {
                let kept = cx.global::<Gallery>().kept.iter();
                let held = kept.filter_map(|(key, kept)| {
                    let Slot::Ready(image) = &kept.slot else {
                        return None;
                    };
                    let name = Path::new(key.path.as_ref()).file_stem()?.to_str()?;
                    let of_it = RenderImageParams {
                        image_id: image.id,
                        frame_index: 0,
                    };
                    Some((name.parse().ok()?, of_it.into()))
                });
                held.collect()
            };
            self.cx.cx.read(kept)
        }

        fn numbers(&mut self) -> Vec<usize> {
            self.held().into_keys().collect()
        }

        fn is_on_the_card(&self, picture: &AtlasKey) -> bool {
            let window = self.cx.platform_window();
            window.sprite_atlas().contains(picture)
        }
    }

    #[test]
    fn only_what_is_a_screen_away_or_less_is_held() {
        let mut seat = sit(false);
        let first = seat.held();
        assert_eq!(seat.numbers(), [0, 1, 2, 3]);
        assert!(seat.is_on_the_card(&first[&0]));
        // What isn't in sight yet is made, and drawn later.
        assert!(!seat.is_on_the_card(&first[&3]));
        seat.scroll_to(4.);
        assert_eq!(seat.numbers(), [0, 1, 2, 3, 6, 7, 8, 9, 10, 11]);
        // Whoever comes back at once finds the same ones.
        seat.scroll_to(0.);
        assert!(seat.held()[&0] == first[&0]);
        seat.scroll_to(4.);
        seat.wait(LINGER);
        assert_eq!(seat.numbers(), [6, 7, 8, 9, 10, 11]);
        assert!(!first.values().any(|picture| seat.is_on_the_card(picture)));
        let now = seat.held();
        assert!(seat.is_on_the_card(&now[&8]));
        // While nothing moves nothing goes, however long that is.
        seat.wait(LINGER * 10);
        assert!(seat.held() == now);
    }

    #[test]
    fn a_row_keeps_its_pictures_while_it_is_close_by() {
        let mut seat = sit(true);
        assert_eq!(seat.numbers(), [0, 1, 2]);
        seat.scroll_to(1.);
        seat.wait(LINGER * 2);
        assert_eq!(seat.numbers(), [0, 1, 2, 3, 4]);
        seat.scroll_to(4.);
        seat.wait(LINGER);
        assert_eq!(seat.numbers(), [7, 8, 9, 10]);
        // Those it has had before are there again before they are seen.
        seat.scroll_to(3.);
        seat.wait(LINGER);
        assert_eq!(seat.numbers(), [4, 5, 6, 7, 8, 9]);
    }

    #[test]
    fn a_page_that_is_left_takes_its_pictures_along() {
        let mut seat = sit(false);
        let first = seat.held();
        seat.change(|wall| wall.pictures.clear());
        assert_eq!(seat.numbers().len(), first.len());
        seat.wait(LINGER);
        assert!(seat.held().is_empty());
        assert!(!first.values().any(|picture| seat.is_on_the_card(picture)));
        let gallery = seat.cx.cx.read(|cx| {
            let gallery = cx.global::<Gallery>();
            (gallery.bytes, gallery.latest.len(), gallery.is_clearing)
        });
        assert_eq!(gallery, (0, 0, false));
    }

    #[test]
    fn while_nobody_looks_only_what_is_in_sight_stays() {
        let mut seat = sit(false);
        seat.scroll_to(4.);
        let near = [6, 7, 8, 9, 10, 11];
        seat.wait(AWAY * 2);
        assert_ne!(seat.numbers(), near);
        // Somebody who is back soon finds them all.
        seat.cx.update(|_, cx| moru_is_in_front(false, cx));
        seat.wait(AWAY / 2);
        seat.cx.update(|_, cx| moru_is_in_front(true, cx));
        seat.wait(AWAY);
        assert_ne!(seat.numbers(), near);
        seat.cx.update(|_, cx| moru_is_in_front(false, cx));
        seat.wait(AWAY + LOOKS);
        assert_eq!(seat.numbers(), near);
    }

    #[test]
    fn nothing_flickers_where_pictures_come_back() {
        let mut seat = sit(false);
        let key = |cx: &App| {
            let mut kept = cx.global::<Gallery>().kept.keys();
            let name = |key: &Key| Path::new(key.path.as_ref()).file_stem().unwrap().to_owned();
            kept.find(|key| name(key) == "0").cloned()
        };
        let key = seat.cx.cx.read(key).unwrap();
        let seen = |seat: &mut Seat| {
            let image = seat
                .cx
                .update(|_, cx| Gallery::get(key.clone(), Asked::InSight, cx));
            let size = image.expect("there is something to draw").size(0);
            size.width.0 * size.height.0
        };
        let whole = seen(&mut seat);
        seat.change(|wall| wall.pictures.clear());
        // What is asked for between two frames counts for the next one, so it takes another to be missed.
        seat.change(|_| {});
        seat.wait(LINGER);
        assert!(seat.held().is_empty());
        let trace = seen(&mut seat);
        assert!((300..=TRACE as i32 + 40).contains(&trace), "{trace}");
        seat.cx.run_until_parked();
        assert_eq!(seen(&mut seat), whole);
    }

    #[test]
    fn nothing_is_held_without_a_window() {
        let mut seat = sit(false);
        assert!(!seat.numbers().is_empty());
        seat.cx.update(|window, _| window.remove_window());
        seat.cx.run_until_parked();
        assert!(seat.held().is_empty());
    }

    #[test]
    fn covers_with_the_part_in_focus() {
        let left = cover(&strip(), 50, 50, (0., 0.5), Shrink::Pixels);
        let right = cover(&strip(), 50, 50, (1., 0.5), Shrink::Pixels);
        assert!(left.pixels().all(|pixel| pixel.0[0] == 0));
        assert!(right.pixels().all(|pixel| pixel.0[0] == 240));
    }

    /// One whose colours tell the place, as wide as a screen.
    fn map() -> RgbaImage {
        RgbaImage::from_fn(640, 360, |x, y| {
            Rgba([(x * 255 / 639) as u8, (y * 255 / 359) as u8, 0, 255])
        })
    }

    /// From closer by, a little left of the middle and above it.
    fn closer() -> Finish {
        let part = Bounds::new(point(0.05, 0.1), size(0.8, 0.8));
        let cut = |image: &mut RgbaImage, _: &str| {
            let (width, height) = image.dimensions();
            let (x, y) = (width / 20, height / 10);
            let part = imageops::crop_imm(image, x, y, width * 4 / 5, height * 4 / 5).to_image();
            *image = imageops::resize(&part, width, height, imageops::FilterType::CatmullRom);
        };
        Finish::new("closer", cut).leaving(part)
    }

    fn key(path: &str, (width, height): (i32, i32), focus: u16, finish: Option<Finish>) -> Key {
        Key {
            path: path.to_owned().into(),
            size: size(DevicePixels(width), DevicePixels(height)),
            focus: (500, focus),
            fill: Fill::Cut,
            shrink: Shrink::Smooth,
            finish,
        }
    }

    #[test]
    fn what_a_card_shows_lies_where_it_is_in_the_band() {
        let band = key("map", (640, 54), 530, None);
        let own = shape(map().into(), &band).unwrap().image;
        for (finish, most) in [(None, 1.), (Some(closer()), 0.8)] {
            let card = key("map", (300, 150), 500, finish);
            let made = shape(map().into(), &card).unwrap();
            let lies = card.lies_in(&band, made.of).unwrap();
            assert!((lies.size.width - most).abs() < 0.01, "{lies:?}");
            let colour = |image: &ImageFrame, (width, height): (u32, u32), x: f32, y: f32| {
                let at = |share: f32, side: u32| ((share * side as f32) as u32).min(side - 1);
                let at = (at(y, height) * width + at(x, width)) as usize * 4;
                [image.as_bytes()[at + 1], image.as_bytes()[at + 2]]
            };
            for (x, y) in [(0.1, 0.1), (0.3, 0.5), (0.5, 0.9), (0.8, 0.5)] {
                let on_card = (
                    (x - lies.origin.x) / lies.size.width,
                    (y - lies.origin.y) / lies.size.height,
                );
                let there = colour(&made.image, (300, 150), on_card.0, on_card.1);
                let here = colour(&own, (640, 54), x, y);
                let far = [0, 1].map(|ix| there[ix].abs_diff(here[ix]));
                assert!(far.iter().all(|far| *far < 4), "{here:?} {there:?}");
            }
        }
    }

    #[test]
    fn a_band_begins_with_what_its_card_has() {
        let mut seat = sit(false);
        // Nothing else has this one.
        let path = seat
            .wall
            .read_with(&seat.cx, |wall, _| wall.pictures[19].clone());
        let card = key(&path, (30, 15), 500, Some(closer()));
        let band = key(&path, (64, 6), 530, None);
        let drawn = |seat: &mut Seat, key: &Key| {
            let ask = |cx: &mut App| Gallery::get_or_its_card(key.clone(), Asked::InSight, cx);
            let drawn = seat.cx.update(|_, cx| ask(cx));
            drawn.map(|(image, lies)| (image.size(0).width.0, lies.is_some()))
        };
        assert_eq!(drawn(&mut seat, &card), None);
        seat.settle();
        assert_eq!(drawn(&mut seat, &card), Some((30, false)));
        assert_eq!(drawn(&mut seat, &band), Some((30, true)));
        seat.settle();
        assert_eq!(drawn(&mut seat, &band), Some((64, false)));
    }

    #[test]
    fn a_square_picture_is_whole_on_its_own_colours() {
        let square = |side| RgbaImage::from_pixel(side, side, Rgba([200, 40, 40, 255]));
        let seen = |made: &RgbaImage| {
            let line = made.height() / 2;
            let row = (0..made.width()).map(|x| made.get_pixel(x, line).0[3]);
            row.filter(|seen| *seen == 255).count()
        };
        let large = grounded(&square(400), 160, 100, 96);
        assert_eq!((large.dimensions(), seen(&large)), ((160, 100), 100));
        // What is beside it has the same colour, and is fainter.
        let beside = large.get_pixel(10, 50).0;
        assert!(beside[0] > 180, "{beside:?}");
        assert!((150..220).contains(&beside[3]), "{beside:?}");
        // One of few pixels isn't made as high as the box.
        assert_eq!(seen(&grounded(&square(64), 160, 100, 96)), 62);
        assert_eq!(seen(&grounded(&square(64), 480, 300, 96)), 96);
    }

    #[test]
    fn a_very_wide_picture_keeps_what_is_written_on_it() {
        let banner = |width| RgbaImage::from_pixel(width, 100, Rgba([0, 0, 0, 255]));
        assert!(is_banner(250, 100));
        assert!(!is_banner(201, 100));
        let made = grounded(&banner(250), 160, 100, 100);
        // As wide as the box, and with its own colours above it and below.
        assert_eq!(made.get_pixel(0, 50).0[3], 255);
        assert!(made.get_pixel(80, 5).0[3] < 220);
    }

    #[test]
    fn a_picture_smaller_than_its_box_is_enlarged() {
        let made = cover(&strip(), 800, 300, (0.5, 0.5), Shrink::Smooth);
        assert_eq!(made.dimensions(), (800, 300));
    }
}
