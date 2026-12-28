//! Small copies of large pictures, on the disk.
//!
//! A screenshot has a hundred times as many pixels as the card it stands on, and unpacking it takes long and a lot of memory.
//! So that is done once: what is read from then on, the next time the program is started too, is a copy with as many pixels as
//! are needed. Each says what it was made of; when that is gone or another by now, so is the copy.

use std::{
    fs::{self, File},
    hash::{DefaultHasher, Hasher as _},
    io::{self, Read as _},
    path::{Path, PathBuf},
    process,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::UNIX_EPOCH,
};

use image::{
    DynamicImage, ImageEncoder as _, ImageResult,
    codecs::{
        jpeg::JpegEncoder,
        png::{CompressionType, FilterType, PngEncoder},
    },
};

/// The one thing all of them begin with. It changes when they are made or written in another way.
const MARK: &[u8] = b"moru-c1\0";
/// How many pixels the longer side of a copy has: the next of these above what is needed, so that a window that grows a little
/// needs no other one.
const SIDES: [u32; 7] = [256, 384, 512, 768, 1024, 1536, 2048];
/// So many times as large as what is drawn. Of fewer pixels it would be less sharp than one made of the picture itself.
const SPARE: f32 = 2.;
/// With fewer pixels a picture is quick to unpack as it is.
const LARGE: u32 = 500_000;
/// How little of a copy has to be read to know what it was made of.
const HEAD: u64 = 16 << 10;

/// What tells one state of a file from another.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stamp {
    bytes: u64,
    /// In nanoseconds since 1970.
    changed: u64,
}

impl Stamp {
    /// None for what is no file on this computer.
    pub fn of(path: &str) -> Option<Self> {
        let path = Path::new(path);
        let file = path.is_absolute().then(|| fs::metadata(path).ok())??;
        let changed = file.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
        Some(Self {
            bytes: file.len(),
            changed: changed.as_nanos() as u64,
        })
    }
}

/// How large a copy is of which something `scale` times as large as the picture is to be made. None if it wouldn't be worth it.
pub fn size((width, height): (u32, u32), scale: f32) -> Option<(u32, u32)> {
    let longer = width.max(height) as f32;
    let needed = longer * scale * SPARE;
    let by = *SIDES.iter().find(|side| **side as f32 >= needed)? as f32 / longer;
    let side = |side: u32| ((side as f32 * by).round() as u32).max(1);
    let (across, down) = (side(width), side(height));
    let is_worth_it = width * height >= LARGE && across * down * 2 <= width * height;
    is_worth_it.then_some((across, down))
}

/// Whether something `scale` times as large as a copy can be made of it.
pub fn is_enough(scale: f32) -> bool {
    // Its sides are whole numbers.
    scale * SPARE <= 1.01
}

/// One as it lies on the disk: the mark, a sum of all that comes after it, what it was made of, how large it is, and itself.
struct Copy<'f> {
    sum: u64,
    /// All that the sum is of.
    summed: &'f [u8],
    stamp: Stamp,
    size: (u32, u32),
    path: &'f str,
    picture: &'f [u8],
}

fn sum(of: &[u8]) -> u64 {
    let mut sum = DefaultHasher::new();
    sum.write(of);
    sum.finish()
}

impl<'f> Copy<'f> {
    /// `file` may be only the beginning of one.
    fn read(file: &'f [u8]) -> Option<Self> {
        let mut rest = file.strip_prefix(MARK)?;
        let sum = number(&mut rest)?;
        let summed = rest;
        let stamp = Stamp {
            bytes: number(&mut rest)?,
            changed: number(&mut rest)?,
        };
        let size = (number(&mut rest)? as u32, number(&mut rest)? as u32);
        let length = number(&mut rest)? as usize;
        let path = str::from_utf8(rest.split_off(..length)?).ok()?;
        Some(Self {
            sum,
            summed,
            stamp,
            size,
            path,
            picture: rest,
        })
    }

    fn write(path: &str, stamp: Stamp, copy: &DynamicImage) -> ImageResult<Vec<u8>> {
        let mut file = Vec::with_capacity(HEAD as usize);
        file.extend(MARK);
        file.extend([0; 8]);
        let from = file.len();
        let (width, height) = (copy.width().into(), copy.height().into());
        let length = path.len() as u64;
        for number in [stamp.bytes, stamp.changed, width, height, length] {
            file.extend(u64::to_le_bytes(number));
        }
        file.extend(path.as_bytes());
        pack(copy, &mut file)?;
        let sum = sum(&file[from..]).to_le_bytes();
        file[from - sum.len()..from].copy_from_slice(&sum);
        Ok(file)
    }
}

fn number(from: &mut &[u8]) -> Option<u64> {
    from.split_off(..8)?.try_into().ok().map(u64::from_le_bytes)
}

/// Smaller than the eye can tell from the picture, and quick to unpack. What can be seen through stays like that.
fn pack(copy: &DynamicImage, into: &mut Vec<u8>) -> ImageResult<()> {
    let clear = copy.color().has_alpha().then(|| copy.to_rgba8());
    if let Some(clear) = clear.filter(|copy| copy.pixels().any(|pixel| pixel[3] < u8::MAX)) {
        let (width, height) = clear.dimensions();
        return PngEncoder::new_with_quality(into, CompressionType::Fast, FilterType::Adaptive)
            .write_image(&clear, width, height, image::ExtendedColorType::Rgba8);
    }
    let mut jpeg = JpegEncoder::new_with_quality(into, 93);
    match copy.as_rgb8() {
        Some(copy) => jpeg.encode_image(copy),
        None => jpeg.encode_image(&copy.to_rgb8()),
    }
}

/// The folder they are in.
#[derive(Clone)]
pub struct Copies(Arc<Path>);

impl Copies {
    pub fn within(folder: PathBuf) -> Self {
        Self(folder.into())
    }

    /// There is one of each picture, whatever becomes of that.
    fn file(&self, path: &str) -> PathBuf {
        self.0.join(format!("{:016x}", sum(path.as_bytes())))
    }

    /// The one of the picture at `path` as that is now, if it is large enough. None as well if something has happened to it.
    pub fn find(
        &self,
        path: &str,
        stamp: Stamp,
        is_enough: impl FnOnce((u32, u32)) -> bool,
    ) -> Option<DynamicImage> {
        let file = fs::read(self.file(path)).ok()?;
        let copy = Copy::read(&file)?;
        let is_of_it = copy.path == path && copy.stamp == stamp;
        if !is_of_it || !is_enough(copy.size) || sum(copy.summed) != copy.sum {
            return None;
        }
        image::load_from_memory(copy.picture).ok()
    }

    /// Keeps it instead of the one there was. Nobody ever sees half of one.
    pub fn keep(&self, path: &str, stamp: Stamp, copy: &DynamicImage) -> io::Result<()> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let file = Copy::write(path, stamp, copy).map_err(io::Error::other)?;
        fs::create_dir_all(&self.0)?;
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let part = self.0.join(format!("{}{number}", part_of_ours()));
        let kept = fs::write(&part, file).and_then(|()| fs::rename(&part, self.file(path)));
        if kept.is_err() {
            fs::remove_file(&part).ok();
        }
        kept
    }

    /// Takes away those whose picture is gone or another by now, and what was never written to its end.
    pub fn tidy(&self) {
        let ours = part_of_ours();
        for file in fs::read_dir(&self.0).into_iter().flatten().flatten() {
            let is_being_written = file.file_name().to_string_lossy().starts_with(&ours);
            if !is_being_written && !is_current(&file.path()).unwrap_or(false) {
                fs::remove_file(file.path()).ok();
            }
        }
    }
}

/// What the name of a file begins with that this program is still writing.
fn part_of_ours() -> String {
    format!("part-{}-", process::id())
}

fn is_current(copy: &Path) -> io::Result<bool> {
    let mut head = Vec::new();
    File::open(copy)?.take(HEAD).read_to_end(&mut head)?;
    Ok(Copy::read(&head).is_some_and(|copy| Stamp::of(copy.path) == Some(copy.stamp)))
}

#[cfg(test)]
mod tests {
    use std::{
        borrow::Cow,
        sync::atomic::AtomicUsize,
        time::{Duration, SystemTime},
    };

    use gpui::{DevicePixels, ImageFrame};
    use image::{Rgba, RgbaImage};

    use super::*;
    use crate::{
        Assets, Files,
        picture::{Fill, Key, Shrink, make},
    };

    const RED: [u8; 4] = [200, 30, 40, 255];
    const BLUE: [u8; 4] = [20, 60, 210, 255];

    /// Counts how often the picture itself was read.
    #[derive(Default)]
    struct Counted(Arc<AtomicUsize>);

    impl Files for Counted {
        fn read(&self, path: &str) -> gpui::Result<Option<Cow<'static, [u8]>>> {
            self.0.fetch_add(1, Ordering::Relaxed);
            Ok(Some(Cow::Owned(fs::read(path)?)))
        }
    }

    struct Shelf {
        folder: tempfile::TempDir,
        read: Arc<AtomicUsize>,
    }

    impl Shelf {
        fn new() -> Self {
            Self {
                folder: tempfile::tempdir().unwrap(),
                read: Arc::default(),
            }
        }

        /// A picture as large as a screenshot, changed so many seconds after the first one there was.
        fn lay(&self, name: &str, color: [u8; 4], later: u64) -> String {
            let path = self.folder.path().join(name);
            RgbaImage::from_pixel(1600, 900, Rgba(color))
                .save(&path)
                .unwrap();
            let at = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000 + later);
            let file = File::options().write(true).open(&path).unwrap();
            file.set_modified(at).unwrap();
            path.to_str().unwrap().to_owned()
        }

        /// As after a start: only what is on the disk is known.
        fn copies(&self) -> Copies {
            Copies::within(self.folder.path().join("look"))
        }

        /// What is drawn in a box of this size, and how often the picture had to be read for that by now.
        fn draw(&self, path: &str, (width, height): (i32, i32)) -> (ImageFrame, usize) {
            let key = Key {
                path: path.to_owned().into(),
                size: gpui::size(DevicePixels(width), DevicePixels(height)),
                focus: (500, 500),
                fill: Fill::Cut,
                shrink: Shrink::Smooth,
                finish: None,
            };
            let files = Assets(Counted(self.read.clone()));
            let made = make(&files, Some(&self.copies()), &key).unwrap();
            (made.image, self.read.load(Ordering::Relaxed))
        }

        fn files(&self) -> Vec<PathBuf> {
            let all = fs::read_dir(self.folder.path().join("look")).unwrap();
            all.map(|file| file.unwrap().path()).collect()
        }
    }

    const CARD: (i32, i32) = (190, 118);

    fn is(made: &ImageFrame, [red, green, blue, alpha]: [u8; 4]) -> bool {
        let wanted = [blue, green, red, alpha];
        let near = |(is, wanted): (&u8, u8)| is.abs_diff(wanted) <= 3;
        let (pixels, _) = made.as_bytes().as_chunks::<4>();
        pixels
            .iter()
            .all(|pixel| pixel.iter().zip(wanted).all(near))
    }

    #[test]
    fn a_large_picture_is_unpacked_once() {
        let shelf = Shelf::new();
        let path = shelf.lay("shot.png", RED, 0);
        let (first, read) = shelf.draw(&path, CARD);
        assert!(is(&first, RED));
        assert_eq!((read, shelf.files().len()), (1, 1));
        let (second, read) = shelf.draw(&path, CARD);
        assert!(is(&second, RED));
        assert_eq!((second.size(), read), (first.size(), 1));
        // A card that is a little larger makes do with the same one, and a large picture needs the whole of it.
        assert_eq!(shelf.draw(&path, (220, 137)).1, 1);
        assert_eq!(shelf.draw(&path, (1280, 108)).1, 2);
        // On a finer screen the same card needs a larger one, and there is still only one.
        assert_eq!(shelf.draw(&path, (380, 236)).1, 3);
        assert_eq!(shelf.draw(&path, (380, 236)).1, 3);
        assert_eq!(shelf.draw(&path, CARD).1, 3);
        assert_eq!(shelf.files().len(), 1);
    }

    #[test]
    fn a_picture_that_has_changed_gets_another_copy() {
        let shelf = Shelf::new();
        let path = shelf.lay("shot.png", RED, 0);
        shelf.draw(&path, CARD);
        shelf.lay("shot.png", BLUE, 60);
        let (made, read) = shelf.draw(&path, CARD);
        assert!(is(&made, BLUE));
        assert_eq!((read, shelf.files().len()), (2, 1));
        assert_eq!(shelf.draw(&path, CARD).1, 2);
    }

    #[test]
    fn a_copy_that_is_broken_is_made_again() {
        let shelf = Shelf::new();
        let path = shelf.lay("shot.png", RED, 0);
        shelf.draw(&path, CARD);
        let [copy] = shelf.files().try_into().unwrap();
        let whole = fs::read(&copy).unwrap();
        let half = whole[..whole.len() / 2].to_vec();
        // What a file is after the power was gone: as long as it should be, and nothing in it.
        let mut hollow = whole.clone();
        hollow[whole.len() / 2..].fill(0);
        for (ix, broken) in [half, hollow, Vec::new(), b"moru".to_vec()]
            .into_iter()
            .enumerate()
        {
            fs::write(&copy, broken).unwrap();
            let (made, read) = shelf.draw(&path, CARD);
            assert!(is(&made, RED));
            assert_eq!(read, ix + 2);
            assert_eq!(fs::read(&copy).unwrap(), whole);
        }
    }

    #[test]
    fn a_copy_goes_with_its_picture() {
        let shelf = Shelf::new();
        let paths = ["gone.png", "changed.png", "stays.png"].map(|name| shelf.lay(name, RED, 0));
        for path in &paths {
            shelf.draw(path, CARD);
        }
        fs::remove_file(&paths[0]).unwrap();
        shelf.lay("changed.png", BLUE, 60);
        let look = shelf.folder.path().join("look");
        let ours = look.join(format!("{}7", part_of_ours()));
        fs::write(look.join("part-0-1"), b"half of").unwrap();
        fs::write(&ours, b"half of").unwrap();
        shelf.copies().tidy();
        let (mut left, stays) = (shelf.files(), shelf.copies().file(&paths[2]));
        left.sort();
        let mut wanted = [stays, ours];
        wanted.sort();
        assert_eq!(left, wanted);
    }

    #[test]
    fn what_can_be_seen_through_stays_like_that() {
        let shelf = Shelf::new();
        let glass = [200, 30, 40, 100];
        let path = shelf.lay("logo.png", glass, 0);
        shelf.draw(&path, CARD);
        let (made, read) = shelf.draw(&path, CARD);
        assert!(is(&made, glass));
        assert_eq!(read, 1);
    }

    #[test]
    fn a_copy_has_twice_as_many_pixels_as_are_seen() {
        let card = |width: f32| move |of: (u32, u32)| size(of, width / 1.6 / of.1 as f32);
        // The usual card in a window of 1280, on a whole screen of 2560, and there on one that is twice as fine.
        let cards = [card(191.), card(343.), card(686.)].map(|card| card((2560, 1440)));
        assert_eq!(
            cards,
            [Some((512, 288)), Some((768, 432)), Some((1536, 864))]
        );
        // As much would have to be read of it.
        assert_eq!(card(343.)((1000, 562)), None);
        assert_eq!(card(28.)((512, 512)), None);
    }
}
