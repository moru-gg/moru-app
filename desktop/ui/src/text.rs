//! Text, set as a browser sets it.
//!
//! GPUI's own text knows neither letter spacing nor lines of a fractional height, and breaks Korean between any two
//! syllables. The design needs all three, so this element shapes with GPUI and places the glyphs itself: lines stand
//! where Chromium puts them, words stay whole (`word-break: keep-all`), a line that doesn't fit ends in `…`.

use std::{ops::Range, sync::Arc};

use gpui::{
    App, AvailableSpace, Bounds, Element, ElementId, Font, FontFallbacks, FontFeatureTag,
    FontFeatures, FontWeight, GlobalElementId, Hsla, InspectorElementId, LayoutId, LineLayout,
    Pixels, SharedString, Style, TextRun, Window, fill, point, px, size,
};
use icu_segmenter::{
    LineSegmenter, LineSegmenterBorrowed,
    options::{LineBreakOptions, LineBreakWordOption},
};
use smallvec::{SmallVec, smallvec};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Family {
    /// Pretendard: everything a person reads.
    #[default]
    Sans,
    /// JetBrains Mono: paths, keys, logs.
    Mono,
    /// Galmuri9: what stands in the game.
    Game,
}

impl Family {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Sans => "Pretendard",
            Self::Mono => "JetBrains Mono",
            Self::Game => "Galmuri9",
        }
    }
}

/// How text is set. The design's roles are the constants; what is only a little different starts from one of them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Type {
    pub family: Family,
    pub size: f32,
    pub weight: u16,
    /// Line height as a multiple of the size.
    pub leading: f32,
    /// Letter spacing in ems.
    pub tracking: f32,
    /// Figures all of one width, for numbers that change or stand under each other.
    pub tabular: bool,
}

/// The weight of the file that is nearest: there are four of them, and of a weight between two every system would take
/// another.
const fn face(weight: u16) -> u16 {
    match (weight + 50) / 100 * 100 {
        ..=400 => 400,
        nearest @ ..700 => nearest,
        _ => 700,
    }
}

impl Type {
    /// As the design says it: how large the letters are, how heavy, and how high a line of them is.
    pub const fn of(size: f32, weight: u16, line: f32) -> Self {
        Self {
            family: Family::Sans,
            size,
            weight,
            leading: line / size,
            tracking: 0.,
            tabular: false,
        }
    }

    /// The question a page asks, and what it says once something is done.
    pub const DISPLAY: Self = Self {
        tracking: -0.035,
        ..Self::of(32., 720, 42.)
    };
    /// A pack's own name on its cover.
    pub const COVER: Self = Self {
        tracking: -0.02,
        ..Self::of(26., 700, 31.)
    };
    /// A pack's name at the top of its page.
    pub const PACK: Self = Self {
        tracking: -0.02,
        ..Self::of(22., 700, 26.)
    };
    pub const TITLE: Self = Self {
        tracking: -0.015,
        ..Self::of(20., 700, 26.)
    };
    pub const SECTION: Self = Self {
        tracking: -0.015,
        ..Self::of(16., 700, 21.)
    };
    pub const FIGURE: Self = Self {
        tracking: -0.02,
        tabular: true,
        ..Self::of(19., 700, 28.)
    };
    pub const BODY: Self = Self::of(15., 400, 22.);
    pub const ROW: Self = Self::of(15., 620, 22.);
    pub const SMALL: Self = Self::of(13., 400, 18.);
    pub const NOTE: Self = Self::SMALL;
    pub const TINY: Self = Self::SMALL;
    pub const KEY: Self = Self {
        family: Family::Mono,
        tabular: true,
        ..Self::SMALL
    };
    pub const GAME: Self = Self {
        family: Family::Game,
        ..Self::of(13., 400, 19.)
    };

    fn font(&self) -> Font {
        Font {
            family: SharedString::new_static(self.family.name()),
            features: if self.tabular {
                TABULAR.clone()
            } else {
                FontFeatures::default()
            },
            weight: FontWeight(f32::from(face(self.weight))),
            // A path has Korean folders in it. Left to itself Windows writes those in a font of its own.
            fallbacks: (self.family != Family::Sans).then(|| SANS.clone()),
            ..Font::default()
        }
    }
}

static SANS: std::sync::LazyLock<FontFallbacks> =
    std::sync::LazyLock::new(|| FontFallbacks::from_fonts(vec![Family::Sans.name().into()]));

static TABULAR: std::sync::LazyLock<FontFeatures> =
    std::sync::LazyLock::new(|| FontFeatures::new([(FontFeatureTag::expect_valid(*b"tnum"), 1)]));

static BREAKS: std::sync::LazyLock<LineSegmenterBorrowed<'static>> =
    std::sync::LazyLock::new(|| {
        let mut options = LineBreakOptions::default();
        options.word_option = Some(LineBreakWordOption::KeepAll);
        LineSegmenter::new_for_non_complex_scripts(options)
    });

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Fit {
    /// One line, as wide as it is.
    #[default]
    Line,
    /// One line that ends in `…` where the room does.
    Ellipsis,
    /// As many lines as it takes.
    Wrap,
    /// The same, but no more than these, the last of which ends in `…` where there is more.
    Lines(usize),
    /// The same, with lines about as long as each other.
    Balance,
    /// As many lines as it takes, which end after a folder.
    Path,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Align {
    #[default]
    Start,
    Center,
    End,
}

/// A stretch of the text that differs from the rest.
struct Span {
    range: Range<usize>,
    weight: Option<u16>,
    color: Option<Hsla>,
}

pub struct Text {
    content: SharedString,
    style: Type,
    color: Option<Hsla>,
    spans: SmallVec<[Span; 2]>,
    fit: Fit,
    align: Align,
    struck: bool,
    underlined: bool,
}

/// Text on one line, in the size a screen's body has.
pub fn text(content: impl Into<SharedString>) -> Text {
    Text {
        content: content.into(),
        style: Type::BODY,
        color: None,
        spans: SmallVec::new(),
        fit: Fit::default(),
        align: Align::default(),
        struck: false,
        underlined: false,
    }
}

impl Text {
    pub fn style(mut self, style: Type) -> Self {
        self.style = style;
        self.size(style.size)
    }
    /// Nothing is set smaller than [`Type::SMALL`], whatever asks for it. What stands in the game is as large as it is there.
    pub fn size(mut self, size: f32) -> Self {
        self.style.size = match self.style.family {
            Family::Game => size,
            Family::Sans | Family::Mono => size.max(Type::SMALL.size),
        };
        self
    }
    pub fn weight(mut self, weight: u16) -> Self {
        self.style.weight = weight;
        self
    }
    pub fn medium(self) -> Self {
        self.weight(500)
    }
    pub fn semibold(self) -> Self {
        self.weight(600)
    }
    pub fn bold(self) -> Self {
        self.weight(700)
    }
    pub fn leading(mut self, leading: f32) -> Self {
        self.style.leading = leading;
        self
    }
    pub fn tracking(mut self, ems: f32) -> Self {
        self.style.tracking = ems;
        self
    }
    pub fn tabular(mut self) -> Self {
        self.style.tabular = true;
        self
    }
    pub fn mono(mut self) -> Self {
        self.style.family = Family::Mono;
        self.style.tabular = true;
        self
    }
    pub fn game(mut self) -> Self {
        self.style.family = Family::Game;
        self
    }
    /// Without one, the text has the colour of what it stands in.
    pub fn color(mut self, color: Hsla) -> Self {
        self.color = Some(color);
        self
    }
    pub fn ellipsis(mut self) -> Self {
        self.fit = Fit::Ellipsis;
        self
    }
    pub fn wrap(mut self) -> Self {
        self.fit = Fit::Wrap;
        self
    }
    /// At most so many lines. The last one ends in `…` where there is more.
    pub fn lines(mut self, most: usize) -> Self {
        self.fit = Fit::Lines(most);
        self
    }
    /// For where a file is: as many lines as it takes, each ending after a folder if it can.
    pub fn path(mut self) -> Self {
        self.fit = Fit::Path;
        self
    }
    /// For a title: as many lines as it takes, none of them with a single word left over, as `text-wrap: balance`.
    pub fn balanced(mut self) -> Self {
        self.fit = Fit::Balance;
        self
    }
    pub fn centered(mut self) -> Self {
        self.align = Align::Center;
        self
    }
    pub fn end(mut self) -> Self {
        self.align = Align::End;
        self
    }
    /// With a line through it: what something else took the place of.
    pub fn struck(mut self) -> Self {
        self.struck = true;
        self
    }
    /// For a word that can be pressed and has neither ground nor edge.
    pub fn underlined(mut self) -> Self {
        self.underlined = true;
        self
    }
    /// Adds a stretch of its own weight and colour.
    pub fn span(
        mut self,
        content: impl AsRef<str>,
        weight: Option<u16>,
        color: Option<Hsla>,
    ) -> Self {
        let start = self.content.len();
        self.content = format!("{}{}", self.content, content.as_ref()).into();
        self.spans.push(Span {
            range: start..self.content.len(),
            weight,
            color,
        });
        self
    }

    /// How wide the text is on one line.
    pub fn width(&self, window: &Window) -> Pixels {
        self.shape(self.style.size, window).width
    }

    /// The same text set `factor` as large, for what is drawn smaller or larger without being laid out anew.
    pub fn scaled(mut self, factor: f32) -> Self {
        self.style.size *= factor;
        self
    }

    fn runs(&self) -> SmallVec<[TextRun; 4]> {
        let run = |len: usize, weight: Option<u16>| TextRun {
            len,
            font: Type {
                weight: weight.unwrap_or(self.style.weight),
                ..self.style
            }
            .font(),
            color: Hsla::default(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let mut runs = SmallVec::new();
        let mut at = 0;
        for span in &self.spans {
            if span.range.start > at {
                runs.push(run(span.range.start - at, None));
            }
            runs.push(run(span.range.len(), span.weight));
            at = span.range.end;
        }
        if at < self.content.len() {
            runs.push(run(self.content.len() - at, None));
        }
        runs
    }

    fn shape(&self, font_size: f32, window: &Window) -> Shaped {
        let tracking = px(self.style.tracking * self.style.size);
        let system = window.text_system();
        let runs = self.runs();
        let lines: SmallVec<[HardLine; 1]> = if self.content.contains('\n') {
            // Each line is shaped alone, with what of the runs is in it.
            let mut start = 0;
            self.content
                .split('\n')
                .map(|line| {
                    let runs = within(&runs, start..start + line.len());
                    let layout =
                        system.layout_line(SharedString::new(line), px(font_size), &runs, None);
                    let begin = start;
                    start += line.len() + 1;
                    HardLine {
                        layout,
                        start: begin,
                    }
                })
                .collect()
        } else {
            smallvec![HardLine {
                layout: system.layout_line(self.content.clone(), px(font_size), &runs, None),
                start: 0
            }]
        };
        let width = lines
            .iter()
            .map(|line| line.width(tracking))
            .fold(Pixels::ZERO, Pixels::max);
        Shaped {
            lines,
            tracking,
            width,
        }
    }

    fn break_lines(
        &self,
        shaped: &Shaped,
        room: Option<Pixels>,
        slack: Pixels,
        window: &Window,
    ) -> Rows {
        match self.fit {
            Fit::Line => Rows::whole(shaped),
            Fit::Ellipsis => match room {
                Some(room) if shaped.width > room + slack => Rows::cut(self, shaped, room, window),
                _ => Rows::whole(shaped),
            },
            Fit::Lines(most) => match room {
                Some(room) if shaped.width > room + slack => {
                    let all = Rows::wrapped(&self.content, words, shaped, room, slack);
                    all.at_most(most, self, shaped, room, window)
                }
                _ => Rows::whole(shaped),
            },
            Fit::Wrap | Fit::Balance | Fit::Path => match room {
                Some(room) if shaped.width > room + slack => {
                    let stops = match self.fit {
                        Fit::Path => folders,
                        _ => words,
                    };
                    let rows = |room| Rows::wrapped(&self.content, stops, shaped, room, slack);
                    match self.fit {
                        Fit::Balance => Rows::balanced(rows, shaped.width, room),
                        _ => rows(room),
                    }
                }
                _ => Rows::whole(shaped),
            },
        }
    }

    fn color_at(&self, index: usize, base: Hsla) -> Hsla {
        self.spans
            .iter()
            .find(|span| span.range.contains(&index))
            .and_then(|span| span.color)
            .unwrap_or(base)
    }
}

/// The part of `runs` that is in `range`.
fn within(runs: &[TextRun], range: Range<usize>) -> SmallVec<[TextRun; 4]> {
    let mut at = 0;
    let mut inside = SmallVec::new();
    for run in runs {
        let (from, to) = (at.max(range.start), (at + run.len).min(range.end));
        at += run.len;
        if from < to || range.is_empty() && inside.is_empty() {
            inside.push(TextRun {
                len: to.saturating_sub(from),
                ..run.clone()
            });
        }
    }
    inside
}

/// What layout may take from a line without it breaking. GPUI lays out in whole device pixels and rounds up what a leaf
/// measures, which in a row of many words adds up; so a text says the nearest whole size, up to half a pixel too little.
fn slack(window: &Window) -> Pixels {
    px(0.55 / window.scale_factor())
}

fn nearest(length: Pixels, window: &Window) -> Pixels {
    px((f32::from(length) * window.scale_factor()).round() / window.scale_factor())
}

struct HardLine {
    layout: Arc<LineLayout>,
    start: usize,
}

impl HardLine {
    fn width(&self, tracking: Pixels) -> Pixels {
        self.layout.width + tracking * self.glyphs().count() as f32
    }

    fn glyphs(&self) -> impl Iterator<Item = (gpui::FontId, &gpui::ShapedGlyph)> {
        self.layout
            .runs
            .iter()
            .flat_map(|run| run.glyphs.iter().map(|glyph| (run.font_id, glyph)))
    }
}

struct Shaped {
    lines: SmallVec<[HardLine; 1]>,
    tracking: Pixels,
    width: Pixels,
}

/// One line as it is drawn: glyphs of a shaped line, from where they start.
struct Row {
    line: usize,
    glyphs: Range<usize>,
    left: Pixels,
    width: Pixels,
}

struct Rows {
    rows: SmallVec<[Row; 1]>,
    ellipsis: Option<Arc<LineLayout>>,
    width: Pixels,
}

impl Rows {
    fn whole(shaped: &Shaped) -> Self {
        let rows = shaped
            .lines
            .iter()
            .enumerate()
            .map(|(line, hard)| Row {
                line,
                glyphs: 0..hard.glyphs().count(),
                left: Pixels::ZERO,
                width: hard.width(shaped.tracking),
            })
            .collect();
        Self {
            rows,
            ellipsis: None,
            width: shaped.width,
        }
    }

    fn cut(text: &Text, shaped: &Shaped, room: Pixels, window: &Window) -> Self {
        let dots = dots(text, window);
        let limit = room - dots.width;
        let hard = &shaped.lines[0];
        let mut kept = 0;
        let mut width = Pixels::ZERO;
        for (ix, (_, glyph)) in hard.glyphs().enumerate().skip(1) {
            let end = glyph.position.x + shaped.tracking * ix as f32;
            if end > limit {
                break;
            }
            (kept, width) = (ix, end);
        }
        let row = Row {
            line: 0,
            glyphs: 0..kept,
            left: Pixels::ZERO,
            width: width + dots.width,
        };
        Self {
            width: row.width,
            rows: smallvec![row],
            ellipsis: Some(dots),
        }
    }

    /// The first of these lines. What the last of them says goes on behind it, so it gives way to the dots that say so.
    fn at_most(
        mut self,
        most: usize,
        text: &Text,
        shaped: &Shaped,
        room: Pixels,
        window: &Window,
    ) -> Self {
        if self.rows.len() <= most {
            return self;
        }
        self.rows.truncate(most);
        let dots = dots(text, window);
        if let Some(last) = self.rows.last_mut() {
            let hard = &shaped.lines[last.line];
            let limit = room - dots.width;
            if last.width > limit {
                let glyphs = hard.glyphs().enumerate();
                let inside = glyphs.take(last.glyphs.end).skip(last.glyphs.start + 1);
                let ends = inside.map(|(ix, (_, glyph))| {
                    let end = glyph.position.x + shaped.tracking * ix as f32;
                    (ix, end - last.left)
                });
                let fits = ends.take_while(|(_, end)| *end <= limit).last();
                (last.glyphs.end, last.width) = fits.unwrap_or((last.glyphs.start, Pixels::ZERO));
            }
            last.width += dots.width;
        }
        let widths = self.rows.iter().map(|row| row.width);
        self.width = widths.fold(Pixels::ZERO, Pixels::max);
        self.ellipsis = Some(dots);
        self
    }

    /// The narrowest lines that are still no more of them. Chromium lets longer texts be.
    fn balanced(rows: impl Fn(Pixels) -> Self, whole: Pixels, room: Pixels) -> Self {
        let first = rows(room);
        let count = first.rows.len();
        if !(2..=6).contains(&count) {
            return first;
        }
        let (mut low, mut high) = (whole / count as f32, room);
        while high - low > px(0.5) {
            let middle = (low + high) / 2.;
            match rows(middle).rows.len() > count {
                true => low = middle,
                false => high = middle,
            }
        }
        rows(high)
    }

    fn wrapped(
        content: &str,
        stops: fn(&str) -> Stops,
        shaped: &Shaped,
        room: Pixels,
        slack: Pixels,
    ) -> Self {
        let mut rows = SmallVec::new();
        let mut widest = Pixels::ZERO;
        for (line, hard) in shaped.lines.iter().enumerate() {
            let text = &content[hard.start..hard.start + hard.layout.len];
            let glyphs: Vec<_> = hard
                .glyphs()
                .map(|(_, glyph)| (glyph.index, glyph.position.x))
                .collect();
            let x = |ix: usize| match glyphs.get(ix) {
                Some((_, x)) => *x + shaped.tracking * ix as f32,
                None => hard.width(shaped.tracking),
            };
            let glyph_at = |byte: usize| glyphs.partition_point(|(index, _)| *index < byte);
            let mut from = 0;
            let mut last_fit = 0;
            // Where a line may end: the break itself, and the end of what is seen before it, as a space at the end hangs.
            let mut push = |glyphs: Range<usize>, until: usize| {
                let width = x(until) - x(glyphs.start);
                widest = widest.max(width);
                rows.push(Row {
                    line,
                    left: x(glyphs.start),
                    glyphs,
                    width,
                });
            };
            let seen = |byte: usize| glyph_at(text[..byte].trim_end_matches(' ').len());
            for stop in stops(text) {
                if x(seen(stop)) - x(from) <= room + slack {
                    last_fit = stop;
                    continue;
                }
                if last_fit > 0 && glyph_at(last_fit) > from {
                    push(from..glyph_at(last_fit), seen(last_fit));
                    from = glyph_at(last_fit);
                }
                // A word longer than the line breaks where the line ends.
                while x(seen(stop)) - x(from) > room + slack {
                    let fits = (from + 1..seen(stop))
                        .take_while(|ix| x(*ix) - x(from) <= room)
                        .last()
                        .unwrap_or(from + 1);
                    push(from..fits, fits);
                    from = fits;
                }
                last_fit = stop;
            }
            if from < glyphs.len() || glyphs.is_empty() {
                push(from..glyphs.len(), glyphs.len());
            }
        }
        Self {
            rows,
            ellipsis: None,
            width: widest,
        }
    }
}

/// `…` as the end of a text is set.
fn dots(text: &Text, window: &Window) -> Arc<LineLayout> {
    let run = TextRun {
        len: "…".len(),
        ..text.runs().last().cloned().unwrap_or_default()
    };
    let (dots, size) = (SharedString::new_static("…"), px(text.style.size));
    window.text_system().layout_line(dots, size, &[run], None)
}

/// Where a line may end.
type Stops = SmallVec<[usize; 32]>;

fn words(text: &str) -> Stops {
    BREAKS.segment_str(text).skip(1).collect()
}

fn folders(path: &str) -> Stops {
    let after = path.match_indices(['/', '\\']).map(|(at, _)| at + 1);
    let inside = after.filter(|at| *at < path.len());
    inside.chain([path.len()]).collect()
}

/// What the measured size of a text depends on.
#[derive(PartialEq)]
struct Key {
    content: SharedString,
    style: Type,
    weights: SmallVec<[(Range<usize>, Option<u16>); 2]>,
    fit: Fit,
}

impl Element for Text {
    type RequestLayoutState = ();
    type PrepaintState = ();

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
        _: &mut App,
    ) -> (LayoutId, ()) {
        let key = Key {
            content: self.content.clone(),
            style: self.style,
            weights: self
                .spans
                .iter()
                .map(|span| (span.range.clone(), span.weight))
                .collect(),
            fit: self.fit,
        };
        let mut style = Style::default();
        if self.fit == Fit::Ellipsis {
            style.min_size.width = px(0.).into();
        }
        let probe = Text {
            content: self.content.clone(),
            style: self.style,
            color: None,
            spans: self
                .spans
                .iter()
                .map(|span| Span {
                    range: span.range.clone(),
                    weight: span.weight,
                    color: None,
                })
                .collect(),
            fit: self.fit,
            align: self.align,
            struck: false,
            underlined: false,
        };
        let layout =
            window.request_keyed_measured_layout(style, key, move |known, available, window, _| {
                let shaped = probe.shape(probe.style.size, window);
                let room = known.width.or(match available.width {
                    AvailableSpace::Definite(room) => Some(room),
                    AvailableSpace::MinContent
                        if !matches!(probe.fit, Fit::Line | Fit::Ellipsis) =>
                    {
                        Some(Pixels::ZERO)
                    }
                    AvailableSpace::MinContent | AvailableSpace::MaxContent => None,
                });
                let rows = probe.break_lines(&shaped, room, slack(window), window);
                let line = px(probe.style.size * probe.style.leading);
                size(
                    known.width.unwrap_or_else(|| nearest(rows.width, window)),
                    known
                        .height
                        .unwrap_or_else(|| nearest(line * rows.rows.len() as f32, window)),
                )
            });
        (layout, ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut Window,
        _: &mut App,
    ) {
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        _: &mut App,
    ) {
        if self.content.is_empty() {
            return;
        }
        let shaped = self.shape(self.style.size, window);
        let (room, slack) = (Some(bounds.size.width), slack(window));
        let mut rows = self.break_lines(&shaped, room, slack, window);
        let line = px(self.style.size * self.style.leading);
        if line * (rows.rows.len() as f32 - 0.5) > bounds.size.height {
            // The room has lost another half a pixel since it was measured, and a line more would lie on what comes next.
            rows = self.break_lines(&shaped, room, slack * 2., window);
        }
        let base = self.color.unwrap_or_else(|| window.text_style().color);
        let baseline = Baseline::of(&self.style, window);
        let font_size = px(self.style.size);
        window.paint_layer(|window| {
            for (ix, row) in rows.rows.iter().enumerate() {
                let is_last = ix + 1 == rows.rows.len();
                let y = baseline.at(bounds.top(), ix, window);
                let left = bounds.left()
                    + match self.align {
                        Align::Start => Pixels::ZERO,
                        Align::Center => (bounds.size.width - row.width) / 2.,
                        Align::End => bounds.size.width - row.width,
                    };
                let hard = &shaped.lines[row.line];
                for (ix, (font, glyph)) in hard
                    .glyphs()
                    .enumerate()
                    .take(row.glyphs.end)
                    .skip(row.glyphs.start)
                {
                    let x = left + glyph.position.x + shaped.tracking * ix as f32 - row.left;
                    let origin = point(x, y + glyph.position.y);
                    let painted = if glyph.is_emoji {
                        window.paint_emoji(origin, font, glyph.id, font_size)
                    } else {
                        let color = self.color_at(hard.start + glyph.index, base);
                        window.paint_glyph(origin, font, glyph.id, font_size, color)
                    };
                    if let Err(error) = painted {
                        log::error!("a glyph of {:?} can't be drawn: {error:#}", self.content);
                    }
                }
                let through = self.struck.then(|| y - baseline.strike(window));
                let under = self.underlined.then(|| y + px(2.));
                for top in [through, under].into_iter().flatten() {
                    let line = Bounds {
                        origin: point(left, top),
                        size: size(row.width, px((self.style.size / 10.).round().max(1.))),
                    };
                    window.paint_quad(fill(line, base));
                }
                #[cfg(feature = "shots")]
                {
                    let high = px(self.style.size * 0.72);
                    let letters = Bounds {
                        origin: point(left, y - high),
                        size: size(row.width, high),
                    };
                    crate::mistakes::line(&self.content, letters, bounds.size.width, window);
                    crate::standing::drawn(&self.content, letters, window);
                }
                if let Some(dots) = rows.ellipsis.as_ref().filter(|_| is_last) {
                    let color = self.color_at(hard.start + hard.layout.len.saturating_sub(1), base);
                    for run in &dots.runs {
                        for glyph in run.glyphs.iter() {
                            let origin = point(left + row.width - dots.width + glyph.position.x, y);
                            window
                                .paint_glyph(origin, run.font_id, glyph.id, font_size, color)
                                .ok();
                        }
                    }
                }
            }
        });
    }
}

/// Where Chromium puts the baseline of a line: ascent and descent rounded to whole device pixels, half of what the line
/// has left over above it, rounded down.
pub(crate) struct Baseline {
    line: f32,
    drop: f32,
    ascent: f32,
}

impl Baseline {
    pub(crate) fn of(style: &Type, window: &Window) -> Self {
        let scale = window.scale_factor();
        let font = window.text_system().resolve_font(&style.font());
        let ascent = (f32::from(window.text_system().ascent(font, px(style.size))) * scale).round();
        let descent =
            (f32::from(window.text_system().descent(font, px(style.size))).abs() * scale).round();
        let line = style.size * style.leading * scale;
        Self {
            line,
            drop: ((line - ascent - descent) / 2.).floor() + ascent,
            ascent,
        }
    }

    /// How far above it a line through the text runs: Chromium has it at two thirds of the ascent from the top.
    fn strike(&self, window: &Window) -> Pixels {
        px((self.ascent / 3.).round() / window.scale_factor())
    }

    /// How far below the top of its line it is.
    pub(crate) fn above(&self, window: &Window) -> Pixels {
        px(self.drop / window.scale_factor())
    }

    pub(crate) fn at(&self, top: Pixels, row: usize, window: &Window) -> Pixels {
        let scale = window.scale_factor();
        px(((f32::from(top) * scale + self.line * row as f32).round() + self.drop) / scale)
    }
}

pub(crate) fn font_of(style: &Type) -> Font {
    style.font()
}

/// Where a line may break: at the start, between words, and at the end.
pub(crate) fn breaks(line: &str) -> impl Iterator<Item = usize> {
    BREAKS.segment_str(line)
}

/// The size of a line of text set in `style`.
pub fn line_height(style: &Type) -> Pixels {
    px(style.size * style.leading)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_is_broken_after_a_folder() {
        let parts = |path: &'static str| {
            let mut from = 0;
            let parts = folders(path).into_iter().map(|to| {
                let part = &path[from..to];
                from = to;
                part
            });
            parts.collect::<Vec<_>>()
        };
        assert_eq!(parts("C:\\Games\\My Pack"), ["C:\\", "Games\\", "My Pack"]);
        assert_eq!(parts("/home/me/"), ["/", "home/", "me/"]);
        assert_eq!(parts("moru.lock"), ["moru.lock"]);
    }
}
