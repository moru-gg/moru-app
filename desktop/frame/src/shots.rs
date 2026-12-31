//! Pictures of every state of a screen, without a display.
//!
//! A screen lists its states and hands them to [`main`] in `examples/shots.rs`. A state is the sample data changed in some
//! way, then the screen taken to where the picture is wanted:
//!
//! ```text
//! cargo run -p moru-pack --example shots -- --only mods-add --size 1280x800 --tone dark
//! ```

use std::{cell::RefCell, collections::HashSet, path::PathBuf, rc::Rc, sync::Arc, time::Duration};

use anyhow::{Context as _, bail};
use gpui::{
    AnyView, App, AppContext as _, BgraImage, Context, IntoElement, Pixels, Render, Size,
    TestAppContext, WeakEntity, Window, WindowHandle, div, px, size,
};
use image::{ExtendedColorType, ImageEncoder as _, codecs::png};
use moru_ui::{Assets, Bars, Tone};

use crate::{Art, Bar, Language, Place, Router, Shell, Side};

/// Longer than a page waits for what is read right away.
const MOMENT: Duration = Duration::from_millis(150);

pub type Open<Sample> = fn(Sample, &Place, WeakEntity<Shell>, &mut Window, &mut App) -> AnyView;
/// Makes the drawer with the downloads.
pub type OpenDownloads = fn(WeakEntity<Shell>, &mut Window, &mut App) -> AnyView;
type Change<Sample> = Box<dyn Fn(&mut Sample)>;
type Act = Box<dyn Fn(&mut Shell, &mut Window, &mut Context<Shell>)>;

pub struct Shot<Sample> {
    name: &'static str,
    place: Place,
    side: Side,
    data: Vec<Change<Sample>>,
    bar: Vec<fn(&mut Bar)>,
    downloads: Option<OpenDownloads>,
    acts: Vec<Act>,
    /// How long after the last act, for one in the middle of a movement. Everything has come to rest otherwise.
    after: Option<Duration>,
}

pub fn shot<Sample>(name: &'static str, place: Place) -> Shot<Sample> {
    Shot {
        name,
        place,
        side: Side::default(),
        data: Vec::new(),
        bar: Vec::new(),
        downloads: None,
        acts: Vec::new(),
        after: None,
    }
}

impl<Sample> Shot<Sample> {
    pub fn name(&self) -> &'static str {
        self.name
    }

    /// Takes it on this side of the program.
    pub fn side(mut self, side: Side) -> Self {
        self.side = side;
        self
    }

    /// Changes the data the screen will find.
    pub fn data(mut self, change: impl Fn(&mut Sample) + 'static) -> Self {
        self.data.push(Box::new(change));
        self
    }

    /// Changes what the bar at the top says.
    pub fn bar(mut self, change: fn(&mut Bar)) -> Self {
        self.bar.push(change);
        self
    }

    /// With the downloads beside it, or over it.
    pub fn downloads(mut self, open: OpenDownloads) -> Self {
        self.downloads = Some(open);
        self.act(|shell, window, cx| shell.show_downloads(true, window, cx))
    }

    /// Does something on the screen, which has been drawn by then.
    pub fn then<Screen: Render + 'static>(
        self,
        act: impl Fn(&mut Screen, &mut Window, &mut Context<Screen>) + 'static,
    ) -> Self {
        self.act(move |shell, window, cx| {
            let screen = shell
                .screen()
                .downcast::<Screen>()
                .unwrap_or_else(|_| panic!("the picture is of another screen"));
            screen.update(cx, |screen, cx| act(screen, window, cx));
        })
    }

    /// Does something with the window around the screen.
    pub fn act(
        mut self,
        act: impl Fn(&mut Shell, &mut Window, &mut Context<Shell>) + 'static,
    ) -> Self {
        self.acts.push(Box::new(act));
        self
    }

    pub fn after(mut self, milliseconds: u64) -> Self {
        self.after = Some(Duration::from_millis(milliseconds));
        self
    }
}

#[derive(Clone, Copy, Debug)]
struct Setting {
    size: Size<Pixels>,
    scale: f32,
    tone: Tone,
    language: Language,
}

/// Knows one screen, and gives it the sample the first time it is asked for it.
struct Only<Sample> {
    sample: RefCell<Option<Sample>>,
    open: Open<Sample>,
    downloads: Option<OpenDownloads>,
}

impl<Sample: Default + 'static> Router for Only<Sample> {
    fn has(&self, _: &Place) -> bool {
        true
    }

    fn open(
        &self,
        place: &Place,
        shell: WeakEntity<Shell>,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyView {
        (self.open)(
            self.sample.take().unwrap_or_default(),
            place,
            shell,
            window,
            cx,
        )
    }

    fn downloads(&self, shell: WeakEntity<Shell>, window: &mut Window, cx: &mut App) -> AnyView {
        match self.downloads {
            Some(open) => open(shell, window, cx),
            // The pictures of the drawer itself.
            None => self.open(&Place::Home, shell, window, cx),
        }
    }
}

/// Stands where a screen is not the one a picture is of.
pub struct Nothing;

impl Render for Nothing {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

/// A screen in a window that nobody sees.
pub(crate) struct Stage {
    pub(crate) cx: TestAppContext,
    pub(crate) window: WindowHandle<Shell>,
}

impl Stage {
    fn set<Sample: Default + 'static>(
        shot: &Shot<Sample>,
        open: Open<Sample>,
        setting: Setting,
    ) -> gpui::Result<Self> {
        let cx = TestAppContext::builder()
            .with_text_system(gpui_platform::current_text_system())
            .with_renderer_factory(gpui_platform::current_headless_renderer)
            .with_assets(Arc::new(Assets(Art::new())))
            .build();
        cx.update(|cx| {
            crate::init(setting.tone, setting.language, cx)?;
            cx.set_reduce_motion(true);
            cx.set_global(Bars(false));
            anyhow::Ok(())
        })?;
        let mut sample = Sample::default();
        shot.data.iter().for_each(|change| change(&mut sample));
        let mut bar = Bar::sample();
        shot.bar.iter().for_each(|change| change(&mut bar));
        let router = Rc::new(Only {
            sample: RefCell::new(Some(sample)),
            open,
            downloads: shot.downloads,
        });
        let window = cx.open_headless_window(setting.size, |window, cx| {
            Shell::new(router, bar, shot.side, shot.place.clone(), window, cx)
        })?;
        cx.platform()
            .window(window.into())
            .context("the window has closed")?
            .simulate_scale_factor_change(setting.scale);
        let mut stage = Self { cx, window };
        stage.settle()?;
        Ok(stage)
    }

    /// As it is at first in a usual setting.
    pub(crate) fn usual<Sample: Default + 'static>(
        shot: &Shot<Sample>,
        open: Open<Sample>,
        (width, height): (u16, u16),
    ) -> gpui::Result<Self> {
        let setting = Setting {
            size: size(px(width.into()), px(height.into())),
            scale: 1.,
            tone: Tone::Dark,
            language: Language::Korean,
        };
        Self::set(shot, open, setting)
    }

    fn picture(&mut self) -> gpui::Result<BgraImage> {
        moru_ui::begin_frame();
        self.cx.capture_screenshot(self.window.into())
    }

    /// A picture is asked for when it is first drawn, a long list measures its rows then, and a page waits a moment for what
    /// comes right away: a few frames settle it.
    fn settle(&mut self) -> gpui::Result<()> {
        for _ in 0..3 {
            self.cx.run_until_parked();
            self.picture()?;
            self.cx.advance_clock(MOMENT);
        }
        Ok(())
    }

    pub(crate) fn close(mut self) -> gpui::Result<()> {
        self.cx
            .update_window(self.window.into(), |_, window, _| window.remove_window())?;
        self.cx.run_until_parked();
        self.cx.quit();
        self.cx.run_until_parked();
        Ok(())
    }
}

fn take<Sample: Default + 'static>(
    shot: &Shot<Sample>,
    open: Open<Sample>,
    setting: Setting,
) -> gpui::Result<BgraImage> {
    let mut stage = Stage::set(shot, open, setting)?;
    for (ix, act) in shot.acts.iter().enumerate() {
        let moves = shot.after.filter(|_| ix + 1 == shot.acts.len());
        stage.cx.update(|cx| cx.set_reduce_motion(moves.is_none()));
        let window = stage.window;
        window.update(&mut stage.cx, |shell, window, cx| act(shell, window, cx))?;
        match moves {
            Some(after) => {
                stage.picture()?;
                stage.cx.advance_clock(after);
                stage.picture()?;
            }
            None => stage.settle()?,
        }
    }
    let image = stage.picture()?;
    for wrong in moru_ui::mistakes() {
        println!("{}: {wrong}", shot.name);
    }
    stage.close()?;
    Ok(image)
}

/// `[--out folder] [--only part-of-a-name]… [--state name]… [--size 900x600]… [--tone dark|light]… [--english] [--scale 2]`
pub fn main<Sample: Default + 'static>(
    shots: Vec<Shot<Sample>>,
    open: Open<Sample>,
) -> anyhow::Result<()> {
    let mut names = HashSet::new();
    if let Some(shot) = shots.iter().find(|shot| !names.insert(shot.name)) {
        bail!("two pictures are named {}", shot.name);
    }
    let mut out = PathBuf::from(std::env::var_os("MORU_SHOTS").unwrap_or_else(|| "shots".into()));
    let (mut only, mut states) = (Vec::new(), Vec::new());
    let (mut sizes, mut tones) = (Vec::new(), Vec::new());
    let (mut language, mut scale) = (Language::Korean, 1.);
    let mut words = std::env::args().skip(1);
    while let Some(word) = words.next() {
        let mut value = || {
            words
                .next()
                .with_context(|| format!("{word} wants a value"))
        };
        match word.as_str() {
            "--out" => out = value()?.into(),
            "--only" => only.push(value()?),
            "--state" => states.push(value()?),
            "--size" => {
                let value = value()?;
                let (width, height) = value.split_once('x').context("a size is written 900x600")?;
                sizes.push((width.parse::<u16>()?, height.parse::<u16>()?));
            }
            "--tone" => tones.push(match value()?.as_str() {
                "dark" => Tone::Dark,
                "light" => Tone::Light,
                other => bail!("there is no tone {other}"),
            }),
            "--english" => language = Language::English,
            "--scale" => scale = value()?.parse()?,
            other => bail!("{other} is unknown"),
        }
    }
    if sizes.is_empty() {
        sizes = vec![(1280, 800), (900, 600)];
    }
    if tones.is_empty() {
        tones = vec![Tone::Dark, Tone::Light];
    }
    std::fs::create_dir_all(&out)?;
    let wanted = |shot: &&Shot<Sample>| {
        let is_all = only.is_empty() && states.is_empty();
        is_all
            || only.iter().any(|only| shot.name.contains(only.as_str()))
            || states.iter().any(|state| shot.name == state)
    };
    for shot in shots.iter().filter(wanted) {
        for &(width, height) in &sizes {
            for &tone in &tones {
                let mut name = format!("{}-{width}x{height}", shot.name);
                if tone == Tone::Light {
                    name += "-light";
                }
                if language == Language::English {
                    name += "-en";
                }
                let setting = Setting {
                    size: size(px(width.into()), px(height.into())),
                    scale,
                    tone,
                    language,
                };
                save(
                    take(shot, open, setting).with_context(|| name.clone())?,
                    &out.join(format!("{name}.png")),
                )?;
                println!("{name}");
            }
        }
    }
    Ok(())
}

fn save(image: BgraImage, path: &std::path::Path) -> anyhow::Result<()> {
    let (width, height) = (image.size().width.0 as u32, image.size().height.0 as u32);
    let mut pixels = image.into_bytes();
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    let file = std::fs::File::create(path)?;
    png::PngEncoder::new_with_quality(file, png::CompressionType::Fast, png::FilterType::Sub)
        .write_image(&pixels, width, height, ExtendedColorType::Rgba8)?;
    Ok(())
}
