//! What a pack is shown with. The launcher needs none of it, so it has a folder of its own beside the pack's record.

use std::{
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    io::{self, Cursor},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use gpui::{Context, SharedString};
use image::{ImageFormat, RgbaImage, imageops::FilterType};
use moru_launcher::{CancellationToken, Launcher};
use serde::{Deserialize, Serialize};

use crate::Engine;

const FOLDER: &str = "look";
const RECORD: &str = "look.json";

#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct Look {
    /// What Koreans call it.
    pub korean: Option<SharedString>,
    pub icon: Option<SharedString>,
    /// One can see through parts of the icon.
    pub is_clear: bool,
    /// The picture of the page it was published on.
    pub cover: Option<SharedString>,
    /// Who made it, as that page says. Empty where it says nothing.
    pub maker: Option<SharedString>,
    pub behind: Behind,
    /// When its pictures were looked for elsewhere, in milliseconds since 1970.
    pub looked: Option<u64>,
}

/// Which picture stands behind it.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Behind {
    /// The best there is.
    #[default]
    Auto,
    Menu,
    Screenshot,
    /// One of the person's own.
    Own(SharedString),
}

/// A picture as it goes into the folder.
pub(crate) enum Picture {
    Icon,
    Cover,
    Own,
}

impl Picture {
    fn name(&self) -> &'static str {
        match self {
            Self::Icon => "icon",
            Self::Cover => "cover",
            Self::Own => "own",
        }
    }
}

fn folder(launcher: &Launcher, id: &str) -> PathBuf {
    let home = launcher.home(id).expect("the launcher gave it this name");
    home.join(FOLDER)
}

impl Look {
    pub(crate) fn read(launcher: &Launcher, id: &str) -> Self {
        Self::kept(&folder(launcher, id))
    }

    fn kept(folder: &Path) -> Self {
        let text = fs::read(folder.join(RECORD)).ok();
        let kept: Option<Self> = text.and_then(|text| serde_json::from_slice(&text).ok());
        let name = |picture: &Path| picture.file_name().unwrap_or_default().to_owned();
        kept.unwrap_or_default()
            .with_pictures(|picture| folder.join(name(picture)))
    }

    /// The record knows the pictures beside it by their names: the folder may be somewhere else tomorrow.
    fn write(&self, folder: &Path) -> io::Result<()> {
        fs::create_dir_all(folder)?;
        let name = |picture: &Path| picture.file_name().unwrap_or_default().into();
        let kept = self.clone().with_pictures(name);
        fs::write(folder.join(RECORD), serde_json::to_vec_pretty(&kept)?)
    }

    fn with_pictures(mut self, path: impl Fn(&Path) -> PathBuf) -> Self {
        let own = match &mut self.behind {
            Behind::Own(picture) => Some(picture),
            _ => None,
        };
        let all = [self.icon.as_mut(), self.cover.as_mut(), own];
        for picture in all.into_iter().flatten() {
            let path = path(Path::new(picture.as_ref()));
            *picture = path.to_string_lossy().into_owned().into();
        }
        self
    }
}

/// Keeps a picture in the folder. It gets a name nothing had before: what has been drawn once is known by its path.
fn keep(folder: &Path, picture: &Picture, bytes: &[u8]) -> io::Result<SharedString> {
    fs::create_dir_all(folder)?;
    let start = format!("{}-", picture.name());
    let earlier = fs::read_dir(folder)?.flatten();
    let earlier = earlier.filter(|file| file.file_name().to_string_lossy().starts_with(&start));
    let earlier: Vec<_> = earlier.map(|file| file.path()).collect();
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    let path = folder.join(format!("{start}{}", now.unwrap_or_default().as_millis()));
    fs::write(&path, bytes)?;
    for file in earlier {
        fs::remove_file(file).ok();
    }
    Ok(path.to_string_lossy().into_owned().into())
}

/// Keeps what a pack shows behind its own menu. It is found out each time, and written only when it is another.
pub(crate) fn lay_menu(launcher: &Launcher, id: &str, bytes: &[u8]) -> Option<SharedString> {
    let folder = folder(launcher, id);
    let mut content = DefaultHasher::new();
    // Counts up whenever the same picture is to be laid down in another way.
    const WAY: u8 = 1;
    (WAY, bytes).hash(&mut content);
    let name = format!("menu-{:016x}", content.finish());
    let path = folder.join(&name);
    let lay = || {
        fs::create_dir_all(&folder)?;
        for file in fs::read_dir(&folder)?.flatten() {
            if file.file_name().to_string_lossy().starts_with("menu-") {
                fs::remove_file(file.path())?;
            }
        }
        fs::write(&path, without_sides(bytes).as_deref().unwrap_or(bytes))
    };
    if !path.is_file()
        && let Err(error) = lay()
    {
        log::warn!("{}: {error}", path.display());
        return None;
    }
    Some(path.to_string_lossy().into_owned().into())
}

/// Some packs put black at both sides of their picture, for screens much wider than it. Where there is any, the picture
/// without it.
fn without_sides(bytes: &[u8]) -> Option<Vec<u8>> {
    /// As good as black.
    const DARK: u8 = 6;
    let picture = image::load_from_memory(bytes).ok()?;
    let seen = picture.to_rgb8();
    let (width, height) = seen.dimensions();
    let is_black = |x: &u32| {
        let mut column = (0..height).map(|y| seen.get_pixel(*x, y));
        column.all(|pixel| pixel.0.iter().all(|part| *part <= DARK))
    };
    let left = (0..width).take_while(is_black).count() as u32;
    let right = (left..width).rev().take_while(is_black).count() as u32;
    let inside = width - left - right;
    if inside == 0 || inside == width {
        return None;
    }
    let mut png = Vec::new();
    let to = &mut Cursor::new(&mut png);
    let picture = picture.crop_imm(left, 0, inside, height);
    picture.write_to(to, ImageFormat::Png).ok()?;
    Some(png)
}

/// Whether one can see through a part of a picture.
fn is_clear(bytes: &[u8]) -> bool {
    image::load_from_memory(bytes).is_ok_and(|picture| {
        picture.color().has_alpha() && picture.into_rgba8().pixels().any(|pixel| pixel[3] < 250)
    })
}

/// Gives a pack a picture from a file. It reads and writes, so it isn't for the window's thread.
pub(crate) fn give(launcher: &Launcher, id: &str, picture: &Picture, file: &Path) {
    let folder = folder(launcher, id);
    let given = fs::read(file).and_then(|bytes| {
        let mut look = Look::kept(&folder);
        let path = keep(&folder, picture, &bytes)?;
        look.take(
            picture,
            path,
            matches!(picture, Picture::Icon) && is_clear(&bytes),
        );
        look.write(&folder)
    });
    if let Err(error) = given {
        log::warn!("{} can't be kept: {error}", file.display());
    }
}

/// Keeps what was found for a pack, and when it was looked for if that is said. Not for the window's thread either.
pub(crate) fn keep_found(
    launcher: &Launcher,
    id: &str,
    found: impl IntoIterator<Item = (Picture, PathBuf)>,
    looked: Option<u64>,
) -> Look {
    for (picture, file) in found {
        give(launcher, id, &picture, &file);
    }
    let folder = folder(launcher, id);
    let mut look = Look::kept(&folder);
    if looked.is_some() {
        look.looked = looked;
        if let Err(error) = look.write(&folder) {
            log::warn!("how {id} looks can't be kept: {error}");
        }
    }
    look
}

/// A picture as a desktop wants it: a PNG of 256 by 256, with nothing where it isn't as wide or as high.
pub(crate) fn square(file: &Path) -> Option<Vec<u8>> {
    const SIDE: u32 = 256;
    let picture = image::load_from_memory(&fs::read(file).ok()?).ok()?;
    let picture = picture.resize(SIDE, SIDE, FilterType::CatmullRom);
    let mut square = RgbaImage::new(SIDE, SIDE);
    let middle = |side: u32| i64::from((SIDE - side) / 2);
    let (x, y) = (middle(picture.width()), middle(picture.height()));
    image::imageops::overlay(&mut square, &picture, x, y);
    let mut png = Vec::new();
    let to = &mut Cursor::new(&mut png);
    square.write_to(to, ImageFormat::Png).ok()?;
    Some(png)
}

impl Engine {
    /// Changes what a pack is shown with, and keeps that.
    pub(crate) fn change_look(
        &mut self,
        id: &str,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut Look) + Send + 'static,
    ) {
        let (folder, id) = (folder(&self.launcher, id), id.to_owned());
        let work = async move || {
            let mut look = Look::kept(&folder);
            change(&mut look);
            if let Err(error) = look.write(&folder) {
                log::warn!("how {id} looks can't be kept: {error}");
            }
            id
        };
        self.work(work, cx, |engine, id, cx| engine.look_at(&id, cx));
    }

    /// Gives it a picture from a file.
    pub(crate) fn give_picture(
        &mut self,
        id: &str,
        picture: Picture,
        file: PathBuf,
        cx: &mut Context<Self>,
    ) {
        let (launcher, id) = (self.launcher.clone(), id.to_owned());
        let work = async move || {
            give(&launcher, &id, &picture, &file);
            id
        };
        self.work(work, cx, |engine, id, cx| engine.look_at(&id, cx));
    }

    /// Gives a pack the pictures of the page it is from.
    pub(crate) fn dress(
        &mut self,
        id: &str,
        icon: Option<String>,
        cover: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let pictures = [(Picture::Icon, icon), (Picture::Cover, cover)];
        let mut coming = Vec::new();
        for (picture, url) in pictures {
            coming.extend(url.map(|url| (picture, self.pictures.get(url))));
        }
        let (launcher, id) = (self.launcher.clone(), id.to_owned());
        let work = async move || {
            for (picture, file) in coming {
                match file.await {
                    Ok(file) => give(&launcher, &id, &picture, &file),
                    Err(error) => log::info!("a picture of {id} doesn't come: {error}"),
                }
            }
            id
        };
        self.work(work, cx, |engine, id, cx| engine.look_at(&id, cx));
    }

    /// Finds out from its page who made a pack, once.
    pub(crate) fn learn_maker(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(pack) = self.pack(id).filter(|pack| pack.look.maker.is_none()) else {
            return;
        };
        let source = pack.record.source.as_ref();
        let Some((site, project)) =
            source.and_then(|source| Some((source.site, source.project.clone()?)))
        else {
            return;
        };
        if !self.launcher.is_open(site) {
            return;
        }
        let (launcher, id) = (self.launcher.clone(), id.to_owned());
        let look = async move || {
            let cancel = CancellationToken::new();
            (id, launcher.project(site, &project, &cancel).await)
        };
        self.work(look, cx, |engine, (id, project), cx| match project {
            Ok(project) => {
                let maker = SharedString::from(project.author);
                engine.change_look(&id, cx, move |look| look.maker = Some(maker));
            }
            Err(error) => log::info!("who made {id}: {error}"),
        });
    }
}

impl Look {
    fn take(&mut self, picture: &Picture, path: SharedString, is_clear: bool) {
        match picture {
            Picture::Icon => {
                self.icon = Some(path);
                self.is_clear = is_clear;
            }
            Picture::Cover => self.cover = Some(path),
            Picture::Own => self.behind = Behind::Own(path),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_are_found_wherever_the_folder_is() {
        let root = tempfile::tempdir().unwrap();
        let (before, after) = (root.path().join("before"), root.path().join("after"));
        let look = Look {
            icon: Some(keep(&before, &Picture::Icon, b"icon").unwrap()),
            behind: Behind::Own(keep(&before, &Picture::Own, b"own").unwrap()),
            ..Look::default()
        };
        look.write(&before).unwrap();
        fs::rename(&before, &after).unwrap();
        let look = Look::kept(&after);
        assert_eq!(fs::read(look.icon.unwrap().as_ref()).unwrap(), b"icon");
        let Behind::Own(own) = look.behind else {
            panic!("it was one of the person's own");
        };
        assert_eq!(fs::read(own.as_ref()).unwrap(), b"own");
    }

    #[test]
    fn black_at_the_sides_is_no_part_of_a_picture() {
        let png = |picture: &RgbaImage| {
            let mut png = Vec::new();
            let to = &mut Cursor::new(&mut png);
            picture.write_to(to, ImageFormat::Png).unwrap();
            png
        };
        let (red, black) = ([200, 40, 30, 255], [0, 0, 0, 255]);
        let mut picture = RgbaImage::from_pixel(40, 10, image::Rgba(red));
        assert!(without_sides(&png(&picture)).is_none());
        // What is black in the middle belongs to it.
        for x in (0..8).chain(18..22).chain(35..40) {
            (0..10).for_each(|y| picture.put_pixel(x, y, image::Rgba(black)));
        }
        let cut = without_sides(&png(&picture)).unwrap();
        let cut = image::load_from_memory(&cut).unwrap();
        assert_eq!((cut.width(), cut.height()), (27, 10));
        let night = RgbaImage::from_pixel(40, 10, image::Rgba(black));
        assert!(without_sides(&png(&night)).is_none());
    }
}
