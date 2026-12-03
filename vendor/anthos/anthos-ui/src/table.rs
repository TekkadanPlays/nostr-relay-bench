use std::sync::Arc;

use anthos_core::{refine_style, ActiveTheme, ControlSize, Sizable, StyledExt};
use gpui::{
    div, prelude::*, px, App, ElementId, IntoElement, RenderOnce, Role, SharedString,
    StyleRefinement, Styled, Window,
};

#[derive(Clone, Debug)]
pub struct TableColumn {
    pub header: SharedString,
    pub width: Option<f32>,
}

impl TableColumn {
    pub fn new(header: impl Into<SharedString>) -> Self {
        Self {
            header: header.into(),
            width: None,
        }
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width.max(24.0));
        self
    }
}

pub struct TableRowData {
    pub cells: Vec<SharedString>,
}

#[derive(IntoElement)]
pub struct Table {
    id: ElementId,
    headers: Vec<SharedString>,
    columns: Vec<TableColumn>,
    rows: Vec<Vec<SharedString>>,
    selected_row: Option<usize>,
    caption: Option<SharedString>,
    size: ControlSize,
    style: StyleRefinement,
    on_row_click: Option<Arc<dyn Fn(usize, &mut Window, &mut App) + 'static>>,
}

impl Table {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            headers: Vec::new(),
            columns: Vec::new(),
            rows: Vec::new(),
            selected_row: None,
            caption: None,
            size: ControlSize::default(),
            style: StyleRefinement::default(),
            on_row_click: None,
        }
    }

    pub fn headers(mut self, headers: impl IntoIterator<Item = impl Into<SharedString>>) -> Self {
        self.headers = headers.into_iter().map(|h| h.into()).collect();
        self
    }

    pub fn columns(mut self, cols: impl IntoIterator<Item = TableColumn>) -> Self {
        self.columns = cols.into_iter().collect();
        self
    }

    pub fn row(mut self, row: impl IntoIterator<Item = impl Into<SharedString>>) -> Self {
        self.rows.push(row.into_iter().map(|c| c.into()).collect());
        self
    }

    pub fn selected_row(mut self, row: Option<usize>) -> Self {
        self.selected_row = row;
        self
    }

    pub fn caption(mut self, caption: impl Into<SharedString>) -> Self {
        self.caption = Some(caption.into());
        self
    }

    pub fn on_row_click(
        mut self,
        handler: impl Fn(usize, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_row_click = Some(Arc::new(handler));
        self
    }
}

impl Sizable for Table {
    fn with_control_size(mut self, size: ControlSize) -> Self {
        self.size = size;
        self
    }
}

impl Styled for Table {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for Table {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme().clone();

        let table_id = self.id.clone();
        let row_count = self.rows.len();
        let has_caption = self.caption.is_some();
        let outer_r = theme.radius_lg();
        let (cell_px, cell_py) = match self.size {
            ControlSize::Xs => (px(8.0), px(6.0)),
            ControlSize::Sm => (px(12.0), px(8.0)),
            ControlSize::Md => (px(16.0), px(12.0)),
            ControlSize::Lg => (px(20.0), px(14.0)),
        };

        let effective_cols: Vec<TableColumn> = if !self.columns.is_empty() {
            self.columns
        } else {
            self.headers.into_iter().map(TableColumn::new).collect()
        };
        let col_widths: Vec<Option<f32>> = effective_cols.iter().map(|c| c.width).collect();
        let selected_row = self.selected_row;
        let on_row_click = self.on_row_click;

        let col_count = effective_cols.len();
        let root_id = self.id.clone();
        let root = div()
            .id(self.id)
            .role(Role::Table)
            .when_some(self.caption.clone(), |d, cap| d.aria_label(cap))
            .aria_row_count(row_count + 1)
            .aria_column_count(col_count)
            .flex()
            .flex_col()
            .w_full()
            .border_1()
            .border_color(theme.border)
            .rounded(outer_r)
            .overflow_hidden()
            .bg(theme.card)
            // Table Header Row
            .child(
                div()
                    .id(anthos_primitives::slot_id(&root_id, "hdr_row"))
                    .role(Role::Row)
                    .aria_row_index(1)
                    .flex()
                    .w_full()
                    .rounded_t_inner(outer_r)
                    .bg(theme.muted.opacity(0.5))
                    .border_b_1()
                    .border_color(theme.border)
                    .children(effective_cols.into_iter().enumerate().map(|(c_idx, col)| {
                        div()
                            .id(anthos_primitives::child_id(&root_id, "th", c_idx))
                            .role(Role::ColumnHeader)
                            .aria_label(col.header.clone())
                            .aria_column_index(c_idx + 1)
                            .when_some(col.width, |d, w| d.w(px(w)).flex_shrink_0())
                            .when(col.width.is_none(), |d| d.flex_1().min_w_0())
                            .px(cell_px)
                            .py(cell_py)
                            .text_xs()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(theme.muted_foreground)
                            .child(col.header)
                    })),
            )
            // Table Body Rows
            .children(self.rows.into_iter().enumerate().map(move |(idx, row)| {
                let border_b = idx > 0;
                let round_bottom = !has_caption && idx + 1 == row_count;
                let row_id = anthos_primitives::child_id(&table_id, "tr", idx);
                let is_sel = selected_row == Some(idx);
                let row_cb = on_row_click.clone();
                let widths_row = col_widths.clone();
                div()
                    .id(row_id.clone())
                    .role(Role::Row)
                    .aria_row_index(idx + 2)
                    .aria_selected(is_sel)
                    .flex()
                    .w_full()
                    .when(border_b, |this| this.border_t_1().border_color(theme.border))
                    .when(round_bottom, |this| this.rounded_b_inner(outer_r))
                    .when(is_sel, |d| d.bg(theme.accent))
                    .hover(|s| s.bg(theme.muted))
                    .when_some(row_cb, |d, cb| {
                        d.on_click(move |_, win, app| cb(idx, win, app))
                    })
                    .children(row.into_iter().enumerate().map(move |(c_idx, cell)| {
                        let w_opt = widths_row.get(c_idx).copied().flatten();
                        div()
                            .id(anthos_primitives::child_id(&row_id, "td", c_idx))
                            .role(Role::Cell)
                            .aria_label(cell.clone())
                            .aria_column_index(c_idx + 1)
                            .when_some(w_opt, |d, w| d.w(px(w)).flex_shrink_0())
                            .when(w_opt.is_none(), |d| d.flex_1().min_w_0())
                            .px(cell_px)
                            .py(cell_py)
                            .text_sm()
                            .text_color(theme.foreground)
                            .child(cell)
                    }))
            }))
            // Caption
            .children(self.caption.map(|caption| {
                div()
                    .px(cell_px)
                    .py_2()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(caption)
            }));

        refine_style(root, &self.style)
    }
}
