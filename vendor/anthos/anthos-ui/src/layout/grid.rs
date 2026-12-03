//! Intrinsic 2D CSS Grid layout wrappers (`Grid` and `GridItem`) over GPUI's Taffy grid engine.

use anthos_core::{refine_style, ActiveTheme, Space};
use gpui::{
    div, AnyElement, App, IntoElement, ParentElement, RenderOnce, StyleRefinement, Styled, Window,
};

#[derive(Clone, Copy, Debug)]
enum GridColsMode {
    Fixed(u16),
    MinContent(u16),
    MaxContent(u16),
}

/// 2D CSS Grid container supporting equal columns, min-content/max-content tracks,
/// explicit row counts, and [`GridItem`] column/row spans without manual column calculation.
#[derive(IntoElement)]
pub struct Grid {
    style: StyleRefinement,
    cols: GridColsMode,
    rows: Option<u16>,
    gap: Option<Space>,
    gap_x: Option<Space>,
    gap_y: Option<Space>,
    children: Vec<AnyElement>,
}

impl Grid {
    /// Creates an equal-fraction `n`-column CSS grid (`grid-template-columns: repeat(n, minmax(0, 1fr))`).
    pub fn cols(cols: u16) -> Self {
        Self {
            style: StyleRefinement::default(),
            cols: GridColsMode::Fixed(cols.max(1)),
            rows: None,
            gap: Some(Space::Md),
            gap_x: None,
            gap_y: None,
            children: Vec::new(),
        }
    }

    /// Creates an `n`-column grid whose tracks size to `min-content`.
    pub fn min_content_cols(cols: u16) -> Self {
        Self {
            cols: GridColsMode::MinContent(cols.max(1)),
            ..Self::cols(cols)
        }
    }

    /// Creates an `n`-column grid whose tracks size to `max-content`.
    pub fn max_content_cols(cols: u16) -> Self {
        Self {
            cols: GridColsMode::MaxContent(cols.max(1)),
            ..Self::cols(cols)
        }
    }

    pub fn rows(mut self, rows: u16) -> Self {
        self.rows = Some(rows.max(1));
        self
    }

    pub fn gap(mut self, gap: Space) -> Self {
        self.gap = Some(gap);
        self
    }

    pub fn gap_x(mut self, gap: Space) -> Self {
        self.gap_x = Some(gap);
        self
    }

    pub fn gap_y(mut self, gap: Space) -> Self {
        self.gap_y = Some(gap);
        self
    }
}

impl Styled for Grid {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl ParentElement for Grid {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for Grid {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme().clone();
        let mut el = div().w_full().min_w_0().grid();

        el = match self.cols {
            GridColsMode::Fixed(n) => el.grid_cols(n),
            GridColsMode::MinContent(n) => el.grid_cols_min_content(n),
            GridColsMode::MaxContent(n) => el.grid_cols_max_content(n),
        };

        if let Some(rows) = self.rows {
            el = el.grid_rows(rows);
        }

        if let Some(gap) = self.gap {
            el = el.gap(theme.space(gap));
        }
        if let Some(gx) = self.gap_x {
            el = el.gap_x(theme.space(gx));
        }
        if let Some(gy) = self.gap_y {
            el = el.gap_y(theme.space(gy));
        }

        el = el.children(self.children);
        refine_style(el, &self.style)
    }
}

/// Child wrapper for [`Grid`] configuring explicit column/row spans and grid line placements.
#[derive(IntoElement)]
pub struct GridItem {
    style: StyleRefinement,
    col_span: Option<u16>,
    col_span_full: bool,
    col_start: Option<i16>,
    col_end: Option<i16>,
    row_span: Option<u16>,
    row_span_full: bool,
    row_start: Option<i16>,
    row_end: Option<i16>,
    children: Vec<AnyElement>,
}

impl GridItem {
    pub fn new() -> Self {
        Self {
            style: StyleRefinement::default(),
            col_span: None,
            col_span_full: false,
            col_start: None,
            col_end: None,
            row_span: None,
            row_span_full: false,
            row_start: None,
            row_end: None,
            children: Vec::new(),
        }
    }

    pub fn col_span(mut self, span: u16) -> Self {
        self.col_span = Some(span.max(1));
        self
    }

    pub fn col_span_full(mut self) -> Self {
        self.col_span_full = true;
        self
    }

    pub fn col_start(mut self, line: i16) -> Self {
        self.col_start = Some(line);
        self
    }

    pub fn col_end(mut self, line: i16) -> Self {
        self.col_end = Some(line);
        self
    }

    pub fn row_span(mut self, span: u16) -> Self {
        self.row_span = Some(span.max(1));
        self
    }

    pub fn row_span_full(mut self) -> Self {
        self.row_span_full = true;
        self
    }

    pub fn row_start(mut self, line: i16) -> Self {
        self.row_start = Some(line);
        self
    }

    pub fn row_end(mut self, line: i16) -> Self {
        self.row_end = Some(line);
        self
    }
}

impl Default for GridItem {
    fn default() -> Self {
        Self::new()
    }
}

impl Styled for GridItem {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl ParentElement for GridItem {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for GridItem {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let mut el = div().min_w_0();
        if self.col_span_full {
            el = el.col_span_full();
        } else if let Some(span) = self.col_span {
            el = el.col_span(span);
        }
        if let Some(start) = self.col_start {
            el = el.col_start(start);
        }
        if let Some(end) = self.col_end {
            el = el.col_end(end);
        }
        if self.row_span_full {
            el = el.row_span_full();
        } else if let Some(span) = self.row_span {
            el = el.row_span(span);
        }
        if let Some(start) = self.row_start {
            el = el.row_start(start);
        }
        if let Some(end) = self.row_end {
            el = el.row_end(end);
        }
        el = el.children(self.children);
        refine_style(el, &self.style)
    }
}
