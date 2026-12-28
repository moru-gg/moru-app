//! A table whose columns are as wide as a browser makes them: some of a fixed width, the others by what is in them.

use gpui::{
    AnyElement, App, AvailableSpace, Bounds, Element, ElementId, GlobalElementId, Hsla,
    InspectorElementId, IntoElement, LayoutId, ParentElement, Pixels, SharedString, Style, Styled,
    Window, div, fill, point, px, size,
};

use crate::{
    color::Colors,
    text::{Type, text},
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Width {
    Fixed(f32),
    /// Shares what the fixed ones leave, by its content.
    Content,
}

pub struct Column {
    title: SharedString,
    width: Width,
    end: bool,
}

pub fn column(title: impl Into<SharedString>, width: Width) -> Column {
    Column {
        title: title.into(),
        width,
        end: false,
    }
}

impl Column {
    /// Its content stands at the right.
    pub fn end(mut self) -> Self {
        self.end = true;
        self
    }
}

pub struct Row {
    cells: Vec<AnyElement>,
    /// Lies under the cells and takes the pointer: ground, mark, clicks.
    ground: Option<AnyElement>,
}

pub fn row(cells: Vec<AnyElement>) -> Row {
    Row {
        cells,
        ground: None,
    }
}

impl Row {
    pub fn ground(mut self, ground: impl IntoElement) -> Self {
        self.ground = Some(ground.into_any_element());
        self
    }
    /// What no longer counts.
    pub fn faded(mut self) -> Self {
        self.cells = self
            .cells
            .into_iter()
            .map(|cell| div().opacity(0.55).child(cell).into_any_element())
            .collect();
        self
    }
}

const SIDE: f32 = 11.;
const HEAD: f32 = 7.;
const CELL: f32 = 8.;
/// Lines between rows are shared by both.
const LINE: f32 = 1.;

/// A table `width` wide, `.c-table`.
pub struct Table {
    width: Pixels,
    columns: Vec<Column>,
    rows: Vec<Row>,
    titles: Vec<AnyElement>,
}

pub fn table(width: Pixels, columns: Vec<Column>, rows: Vec<Row>) -> Table {
    Table {
        width,
        columns,
        rows,
        titles: Vec::new(),
    }
}

pub struct Plan {
    widths: Vec<f32>,
    head: f32,
    heights: Vec<f32>,
}

/// Divides `room` among columns that want between `least` and `most`, as automatic table layout does.
fn divide(room: f32, wants: &[(f32, f32)]) -> Vec<f32> {
    let least: f32 = wants.iter().map(|(least, _)| least).sum();
    let most: f32 = wants.iter().map(|(_, most)| most).sum();
    if most <= room {
        return wants
            .iter()
            .map(|(_, want)| {
                want + (room - most)
                    * if most > 0. {
                        want / most
                    } else {
                        1. / wants.len() as f32
                    }
            })
            .collect();
    }
    if least >= room {
        return wants.iter().map(|(want, _)| *want).collect();
    }
    let share = (room - least) / (most - least);
    wants
        .iter()
        .map(|(least, most)| least + (most - least) * share)
        .collect()
}

fn natural(
    cell: &mut AnyElement,
    width: AvailableSpace,
    window: &mut Window,
    cx: &mut App,
) -> gpui::Size<Pixels> {
    cell.layout_as_root(size(width, AvailableSpace::MinContent), window, cx)
}

impl Table {
    fn plan(&mut self, window: &mut Window, cx: &mut App) -> Plan {
        let muted = cx.colors().fg_muted;
        self.titles = self
            .columns
            .iter()
            .map(|column| title(column, muted))
            .collect();
        let fixed: f32 = self
            .columns
            .iter()
            .map(|column| {
                if let Width::Fixed(width) = column.width {
                    width
                } else {
                    0.
                }
            })
            .sum();
        let mut wants = Vec::new();
        for (ix, column) in self.columns.iter().enumerate() {
            if column.width != Width::Content {
                continue;
            }
            let (mut least, mut most) = (0f32, 0f32);
            let cells = self
                .rows
                .iter_mut()
                .filter_map(|row| row.cells.get_mut(ix))
                .chain(self.titles.get_mut(ix));
            for cell in cells {
                most = most.max(
                    natural(cell, AvailableSpace::MaxContent, window, cx)
                        .width
                        .into(),
                );
                least = least.max(
                    natural(cell, AvailableSpace::MinContent, window, cx)
                        .width
                        .into(),
                );
            }
            wants.push((least + SIDE * 2., most + SIDE * 2.));
        }
        let mut shares = divide(f32::from(self.width) - fixed, &wants).into_iter();
        let widths: Vec<f32> = self
            .columns
            .iter()
            .map(|column| match column.width {
                Width::Fixed(width) => width,
                Width::Content => shares.next().unwrap_or(0.),
            })
            .collect();
        let tallest = |cells: &mut [AnyElement], window: &mut Window, cx: &mut App| {
            cells
                .iter_mut()
                .zip(&widths)
                .fold(0f32, |tallest, (cell, width)| {
                    let room = AvailableSpace::Definite(px((width - SIDE * 2.).max(0.)));
                    tallest.max(natural(cell, room, window, cx).height.into())
                })
        };
        let head = tallest(&mut self.titles, window, cx) + HEAD * 2. + LINE;
        let heights = self
            .rows
            .iter_mut()
            .map(|row| tallest(&mut row.cells, window, cx) + CELL * 2. + LINE)
            .collect();
        Plan {
            widths,
            head,
            heights,
        }
    }
}

fn title(column: &Column, color: Hsla) -> AnyElement {
    text(column.title.clone())
        .style(Type::TINY)
        .semibold()
        .color(color)
        .into_any_element()
}

impl Element for Table {
    type RequestLayoutState = Plan;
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
        cx: &mut App,
    ) -> (LayoutId, Plan) {
        let plan = self.plan(window, cx);
        let height = plan.head + plan.heights.iter().sum::<f32>();
        let style = Style {
            size: size(self.width.into(), px(height).into()),
            flex_shrink: 0.,
            ..Style::default()
        };
        (window.request_layout(style, [], cx), plan)
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        plan: &mut Plan,
        window: &mut Window,
        cx: &mut App,
    ) {
        let mut y = bounds.top() + px(plan.head);
        for (row, height) in self.rows.iter_mut().zip(&plan.heights) {
            if let Some(ground) = &mut row.ground {
                let whole = size(
                    AvailableSpace::Definite(bounds.size.width),
                    AvailableSpace::Definite(px(*height)),
                );
                ground.layout_as_root(whole, window, cx);
                ground.prepaint_at(point(bounds.left(), y), window, cx);
            }
            place(
                &mut row.cells,
                &self.columns,
                plan,
                (bounds.left(), y, height - LINE),
                CELL,
                window,
                cx,
            );
            y += px(*height);
        }
        // The titles stay at the upper edge of what scrolls.
        let top = window
            .content_mask()
            .bounds
            .top()
            .max(bounds.top())
            .min(bounds.bottom() - px(plan.head));
        place(
            &mut self.titles,
            &self.columns,
            plan,
            (bounds.left(), top, plan.head - LINE),
            HEAD,
            window,
            cx,
        );
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        plan: &mut Plan,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let (line, deep) = (cx.colors().line_soft, cx.colors().bg_deep);
        let across = |y: Pixels, height: f32| Bounds {
            origin: point(bounds.left(), y),
            size: size(bounds.size.width, px(height)),
        };
        let mut y = bounds.top() + px(plan.head);
        for (ix, (row, height)) in self.rows.iter_mut().zip(&plan.heights).enumerate() {
            if let Some(ground) = &mut row.ground {
                ground.paint(window, cx);
            }
            for cell in &mut row.cells {
                cell.paint(window, cx);
            }
            if ix > 0 {
                window.paint_quad(fill(across(y - px(LINE), LINE), line));
            }
            y += px(*height);
        }
        let top = window
            .content_mask()
            .bounds
            .top()
            .max(bounds.top())
            .min(bounds.bottom() - px(plan.head));
        window.paint_layer(|window| {
            window.paint_quad(fill(across(top, plan.head), deep));
            window.paint_quad(fill(across(top + px(plan.head - LINE), LINE), line));
            for title in &mut self.titles {
                title.paint(window, cx);
            }
        });
    }
}

/// Puts the cells of a row in their columns, halfway down it. `at` is where the row is and how high it is.
fn place(
    cells: &mut [AnyElement],
    columns: &[Column],
    plan: &Plan,
    at: (Pixels, Pixels, f32),
    pad: f32,
    window: &mut Window,
    cx: &mut App,
) {
    let (mut x, y, height) = at;
    for ((cell, width), column) in cells.iter_mut().zip(&plan.widths).zip(columns) {
        let room = px((width - SIDE * 2.).max(0.));
        // What stands at the right is no wider than it needs to be.
        let fits =
            column.end && natural(cell, AvailableSpace::MaxContent, window, cx).width <= room;
        let space = if fits {
            AvailableSpace::MaxContent
        } else {
            AvailableSpace::Definite(room)
        };
        let taken = natural(cell, space, window, cx);
        let left = if column.end {
            room - taken.width
        } else {
            px(0.)
        };
        let down = ((height - f32::from(taken.height)) / 2.).max(pad);
        cell.prepaint_at(point(x + px(SIDE) + left, y + px(down)), window, cx);
        x += px(*width);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_share_the_room_as_in_a_browser() {
        let shares = |room, wants: &[(f32, f32)]| {
            divide(room, wants)
                .iter()
                .map(|width| width.round())
                .collect::<Vec<_>>()
        };
        // Room to spare goes by what each wants.
        assert_eq!(shares(300., &[(50., 100.), (50., 50.)]), [200., 100.]);
        // Too little is taken from what exceeds the least.
        assert_eq!(shares(200., &[(50., 250.), (50., 150.)]), [117., 83.]);
        // Less than the least isn't taken away.
        assert_eq!(shares(80., &[(50., 250.), (50., 150.)]), [50., 50.]);
    }
}
