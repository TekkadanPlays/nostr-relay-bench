//! Interactive DataTable matching `shadcn/ui` v4 (`data-table-demo.tsx`).
//!
//! Combines live [`anthos_text::Input`] filtering, multi-column sorting, column
//! visibility toggling via [`DropdownMenu`], indeterminate Select-All [`Checkbox`],
//! per-row `⋯` action menus (with OS clipboard copy), and real page slicing.

mod chrome;
mod row;

use std::cmp::Ordering;
use std::collections::BTreeSet;
use std::sync::Arc;

use anthos_core::{refine_style, ActiveTheme, ControlSize, Sizable};
use anthos_icons::{Icon, Lucide};
use anthos_primitives::{child_id, slot_id, Controllable, DragAxis, DragFrame, PointerDrag};
use anthos_scroll::{SmoothScrollState, SmoothScrollViewport};
use anthos_text::Input;
use gpui::{
    div, prelude::*, px, AnyElement, App, ElementId, IntoElement, KeyDownEvent, Pixels,
    RenderOnce, SharedString, StyleRefinement, Styled, Window,
};

use crate::checkbox::CheckedState;

use chrome::{render_footer, render_header_row, render_top_bar};
use row::{render_data_table_row, DataRowParams};
use crate::typography::Text;

/// Computes `(start_idx, end_idx, top_spacer_px, bottom_spacer_px)` for fixed-height virtualized rows
/// with a 4-row overscan buffer so 100k+ row tables render in `O(visible_rows)` time.
pub fn compute_virtual_row_window(
    total_rows: usize,
    row_h_px: f32,
    scroll_y_px: f32,
    viewport_h_px: f32,
) -> (usize, usize, f32, f32) {
    if total_rows == 0 || row_h_px <= 1.0 {
        return (0, 0, 0.0, 0.0);
    }
    let overscan = 4usize;
    let first_visible = (scroll_y_px.max(0.0) / row_h_px).floor() as usize;
    let visible_count = (viewport_h_px.max(row_h_px) / row_h_px).ceil() as usize + 1;
    let start = first_visible.saturating_sub(overscan).min(total_rows);
    let end = (first_visible + visible_count + overscan).min(total_rows);
    let top_spacer = (start as f32) * row_h_px;
    let bottom_spacer = (total_rows.saturating_sub(end) as f32) * row_h_px;
    (start, end, top_spacer, bottom_spacer)
}

/// Generic column descriptor for domain-independent [`DataTable::with_columns`].
#[derive(Clone, Debug)]
pub struct DataTableColumn {
    pub id: SharedString,
    pub header: SharedString,
    pub sortable: bool,
    pub width: Option<Pixels>,
    pub min_width: Pixels,
    pub max_width: Option<Pixels>,
    pub auto_width: bool,
    pub resizable: bool,
    pub pinned_left: bool,
}

impl DataTableColumn {
    pub fn new(id: impl Into<SharedString>, header: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            header: header.into(),
            sortable: true,
            width: None,
            min_width: px(72.0),
            max_width: None,
            auto_width: false,
            resizable: false,
            pinned_left: false,
        }
    }

    pub fn sortable(mut self, sortable: bool) -> Self {
        self.sortable = sortable;
        self
    }

    pub fn width(mut self, width: Pixels) -> Self {
        self.width = Some(width);
        self
    }

    pub fn min_width(mut self, min_width: Pixels) -> Self {
        self.min_width = min_width.max(px(40.0));
        self
    }

    pub fn max_width(mut self, max_width: Pixels) -> Self {
        self.max_width = Some(max_width);
        self
    }

    /// Automatically computes intrinsic column width from the header and sampled cell contents.
    pub fn auto_width(mut self) -> Self {
        self.auto_width = true;
        self
    }

    pub fn resizable(mut self, resizable: bool) -> Self {
        self.resizable = resizable;
        self
    }

    pub fn pinned_left(mut self, pinned: bool) -> Self {
        self.pinned_left = pinned;
        self
    }
}

#[derive(Clone, Debug)]
pub struct DataTableRow {
    pub id: SharedString,
    pub status: SharedString,
    pub email: SharedString,
    pub amount: f32,
    pub selected: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SortColumn {
    Status,
    Email,
    Amount,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SortDir {
    Asc,
    Desc,
}

#[derive(IntoElement)]
pub struct DataTable {
    id: ElementId,
    rows: Vec<DataTableRow>,
    columns: Vec<DataTableColumn>,
    custom_rows: Vec<Vec<SharedString>>,
    page_size: usize,
    virtual_height: Option<Pixels>,
    resizable_columns: bool,
    filter_placeholder: SharedString,
    size: ControlSize,
    style: StyleRefinement,
    on_toggle_row: Option<Arc<dyn Fn(usize, &mut Window, &mut App) + 'static>>,
    on_row_click: Option<Arc<dyn Fn(usize, &mut Window, &mut App) + 'static>>,
    on_row_activate: Option<Arc<dyn Fn(usize, &mut Window, &mut App) + 'static>>,
}

impl DataTable {
    pub fn new(id: impl Into<ElementId>, rows: Vec<DataTableRow>) -> Self {
        Self {
            id: id.into(),
            rows,
            columns: Vec::new(),
            custom_rows: Vec::new(),
            page_size: 5,
            virtual_height: None,
            resizable_columns: false,
            filter_placeholder: "Filter emails...".into(),
            size: ControlSize::default(),
            style: StyleRefinement::default(),
            on_toggle_row: None,
            on_row_click: None,
            on_row_activate: None,
        }
    }

    /// Creates a domain-agnostic sortable, filterable, paginated [`DataTable`].
    pub fn with_columns(
        id: impl Into<ElementId>,
        columns: Vec<DataTableColumn>,
        rows: Vec<Vec<SharedString>>,
    ) -> Self {
        Self {
            id: id.into(),
            rows: Vec::new(),
            columns,
            custom_rows: rows,
            page_size: 8,
            virtual_height: None,
            resizable_columns: false,
            filter_placeholder: "Filter rows...".into(),
            size: ControlSize::default(),
            style: StyleRefinement::default(),
            on_toggle_row: None,
            on_row_click: None,
            on_row_activate: None,
        }
    }

    /// Enables fixed-height `SmoothScrollViewport` row virtualization (`O(visible_rows)` for 100k+ rows).
    pub fn virtualized(mut self, viewport_height: Pixels) -> Self {
        self.virtual_height = Some(viewport_height.max(px(120.0)));
        self
    }

    /// Enables pointer-drag column width resizing across all columns.
    pub fn resizable_columns(mut self, resizable: bool) -> Self {
        self.resizable_columns = resizable;
        self
    }

    pub fn on_row_activate(
        mut self,
        handler: impl Fn(usize, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_row_activate = Some(Arc::new(handler));
        self
    }

    pub fn columns(mut self, columns: impl IntoIterator<Item = DataTableColumn>) -> Self {
        self.columns = columns.into_iter().collect();
        self
    }

    pub fn custom_rows(
        mut self,
        rows: impl IntoIterator<Item = impl IntoIterator<Item = impl Into<SharedString>>>,
    ) -> Self {
        self.custom_rows = rows
            .into_iter()
            .map(|r| r.into_iter().map(Into::into).collect())
            .collect();
        self
    }

    pub fn page_size(mut self, size: usize) -> Self {
        self.page_size = size.max(1);
        self
    }

    pub fn filter_placeholder(mut self, text: impl Into<SharedString>) -> Self {
        self.filter_placeholder = text.into();
        self
    }

    pub fn on_toggle_row(
        mut self,
        handler: impl Fn(usize, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_toggle_row = Some(Arc::new(handler));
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

impl Sizable for DataTable {
    fn with_control_size(mut self, size: ControlSize) -> Self {
        self.size = size;
        self
    }
}

impl Styled for DataTable {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for DataTable {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme().clone();

        // 1. Live search query state
        let query_state =
            window.use_keyed_state(slot_id(&self.id, "query"), cx, |_, _| String::new());
        let query = query_state.read(cx).clone();
        let page_state = window.use_keyed_state(slot_id(&self.id, "page"), cx, |_, _| 1usize);

        if !self.columns.is_empty() || !self.custom_rows.is_empty() {
            let generic_sort_state = window.use_keyed_state(
                slot_id(&self.id, "generic_sort"),
                cx,
                |_, _| None::<(usize, SortDir)>,
            );
            let active_sort = *generic_sort_state.read(cx);
            let q_lower = query.trim().to_ascii_lowercase();

            let mut filtered: Vec<(usize, Vec<SharedString>)> = self
                .custom_rows
                .into_iter()
                .enumerate()
                .filter(|(_, cells)| {
                    q_lower.is_empty()
                        || cells
                            .iter()
                            .any(|c| c.as_ref().to_ascii_lowercase().contains(&q_lower))
                })
                .collect();

            if let Some((col_idx, dir)) = active_sort {
                filtered.sort_by(|(_, a), (_, b)| {
                    let av = a.get(col_idx).map(SharedString::as_ref).unwrap_or("");
                    let bv = b.get(col_idx).map(SharedString::as_ref).unwrap_or("");
                    let ord = match (av.trim().parse::<f64>(), bv.trim().parse::<f64>()) {
                        (Ok(an), Ok(bn)) => an.partial_cmp(&bn).unwrap_or(Ordering::Equal),
                        _ => av.to_ascii_lowercase().cmp(&bv.to_ascii_lowercase()),
                    };
                    match dir {
                        SortDir::Asc => ord,
                        SortDir::Desc => ord.reverse(),
                    }
                });
            }

            let total_filtered = filtered.len();
            let total_pages = ((total_filtered + self.page_size - 1) / self.page_size).max(1);
            let page = (*page_state.read(cx)).clamp(1, total_pages);
            let row_h = match self.size {
                ControlSize::Xs => px(32.0),
                ControlSize::Sm => px(36.0),
                ControlSize::Md => px(42.0),
                ControlSize::Lg => px(48.0),
            };
            let row_h_px = f32::from(row_h);

            let v_scroll = window.use_keyed_state(slot_id(&self.id, "vscroll"), cx, |_, _| {
                SmoothScrollState::new()
            });
            let active_cell_state = window.use_keyed_state(
                slot_id(&self.id, "active_cell"),
                cx,
                |_, _| (0usize, 0usize),
            );
            let table_focus = window
                .use_keyed_state(slot_id(&self.id, "focus"), cx, |_, cx| cx.focus_handle())
                .read(cx)
                .clone();

            // Ordered column display sequence: pinned_left columns first, preserving relative order.
            let col_order: Vec<usize> = {
                let mut pinned = Vec::new();
                let mut rest = Vec::new();
                for (i, c) in self.columns.iter().enumerate() {
                    if c.pinned_left {
                        pinned.push(i);
                    } else {
                        rest.push(i);
                    }
                }
                pinned.extend(rest);
                pinned
            };
            let last_pinned_pos = col_order
                .iter()
                .rposition(|&i| self.columns[i].pinned_left);

            let compute_col_widths = || {
                self.columns
                    .iter()
                    .enumerate()
                    .map(|(col_idx, c)| {
                        if let Some(w) = c.width {
                            return w;
                        }
                        if c.auto_width {
                            let max_chars = filtered
                                .iter()
                                .take(64)
                                .filter_map(|(_, row)| row.get(col_idx))
                                .map(|s| s.chars().count())
                                .fold(c.header.chars().count(), usize::max);
                            let estimated = px((max_chars as f32 * 7.6) + 32.0);
                            let upper = c.max_width.unwrap_or(px(420.0)).max(c.min_width);
                            return estimated.clamp(c.min_width, upper);
                        }
                        px(156.0)
                    })
                    .collect::<Vec<_>>()
            };

            let col_widths_ent = window.use_keyed_state(
                slot_id(&self.id, "col_widths"),
                cx,
                |_, _| compute_col_widths(),
            );
            let live_widths = {
                let stored = col_widths_ent.read(cx);
                if stored.len() == self.columns.len() {
                    stored.clone()
                } else {
                    compute_col_widths()
                }
            };

            let (start, end, top_spacer_px, bottom_spacer_px, virtual_range) =
                if let Some(vp_h) = self.virtual_height {
                    let sy = v_scroll.read(cx).scroll_y();
                    let (s, e, top_sp, bot_sp) = compute_virtual_row_window(
                        total_filtered,
                        row_h_px,
                        sy,
                        f32::from(vp_h),
                    );
                    (s, e, top_sp, bot_sp, Some((s, e)))
                } else {
                    let s = (page - 1) * self.page_size;
                    let e = (s + self.page_size).min(total_filtered);
                    (s, e, 0.0, 0.0, None)
                };

            let page_slice: Vec<(usize, usize, Vec<SharedString>)> = filtered
                .into_iter()
                .enumerate()
                .skip(start)
                .take(end.saturating_sub(start))
                .map(|(vis_row_idx, (orig_idx, cells))| (vis_row_idx, orig_idx, cells))
                .collect();
            let slice_len = page_slice.len();

            let q_cell = query_state;
            let p_reset = page_state.clone();
            let search_bar = div().w(px(280.0)).max_w_full().child(
                Input::new(slot_id(&self.id, "generic_filter"))
                    .placeholder(self.filter_placeholder)
                    .value(query)
                    .on_change(move |val, _, app| {
                        q_cell.update(app, |q, cx| {
                            *q = val;
                            cx.notify();
                        });
                        p_reset.update(app, |p, _| *p = 1);
                    }),
            );

            let fg = theme.foreground;
            let col_specs = self.columns.clone();
            let resizables_global = self.resizable_columns;
            let header = div()
                .flex()
                .items_center()
                .h_10()
                .px_4()
                .gap_3()
                .rounded_t(anthos_core::inner_radius(theme.radius_md()))
                .border_b_1()
                .border_color(theme.border)
                .bg(theme.muted.opacity(0.35))
                .text_xs()
                .font_weight(gpui::FontWeight::MEDIUM)
                .text_color(theme.muted_foreground)
                .children(col_order.iter().enumerate().map(|(disp_pos, &c_idx)| {
                    let col = &col_specs[c_idx];
                    let s_state = generic_sort_state.clone();
                    let sort_ic = match active_sort {
                        Some((sc, SortDir::Asc)) if sc == c_idx => Lucide::ArrowUp,
                        Some((sc, SortDir::Desc)) if sc == c_idx => Lucide::ArrowDown,
                        _ => Lucide::ArrowUpDown,
                    };
                    let has_explicit_w =
                        col.width.is_some() || col.auto_width || resizables_global || col.resizable;
                    let col_w = live_widths.get(c_idx).copied().unwrap_or(px(156.0));
                    let is_pin_edge = last_pinned_pos == Some(disp_pos);
                    let is_res = resizables_global || col.resizable;
                    let cw_ent = col_widths_ent.clone();
                    let min_w_f = f32::from(col.min_width);
                    let col_count = col_specs.len();

                    let resize_handle = is_res.then(|| {
                        let handle_bar = div()
                            .w(px(6.0))
                            .h(px(20.0))
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .hover(|s| s.bg(theme.ring.opacity(0.25)))
                            .child(div().w_px().h(px(14.0)).bg(theme.border));
                        PointerDrag::new(child_id(&self.id, "col_resize", c_idx), handle_bar)
                            .axis(DragAxis::Horizontal)
                            .on_drag_move(move |frame: DragFrame, _, app| {
                                let dx = f32::from(frame.delta.x);
                                if dx.abs() < 0.25 {
                                    return;
                                }
                                cw_ent.update(app, |widths, cx| {
                                    if widths.len() != col_count {
                                        widths.resize(col_count, px(156.0));
                                    }
                                    let cur = f32::from(widths[c_idx]);
                                    widths[c_idx] = px((cur + dx).clamp(min_w_f, 640.0));
                                    cx.notify();
                                });
                            })
                    });

                    div()
                        .id(child_id(&self.id, "g_col", c_idx))
                        .role(gpui::Role::ColumnHeader)
                        .aria_label(col.header.clone())
                        .when(has_explicit_w, |d| d.w(col_w).flex_shrink_0())
                        .when(!has_explicit_w, |d| d.flex_1().min_w_0())
                        .when(is_pin_edge, |d| d.pr_2().border_r_1().border_color(theme.border))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_1()
                        .child(
                            div()
                                .id(child_id(&self.id, "g_sort", c_idx))
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .items_center()
                                .gap_1()
                                .when(col.sortable, |d| {
                                    d.hover(move |s| s.text_color(fg)).on_click(move |_, _, app| {
                                        s_state.update(app, |cur, cx| {
                                            *cur = match *cur {
                                                Some((sc, SortDir::Asc)) if sc == c_idx => {
                                                    Some((c_idx, SortDir::Desc))
                                                }
                                                Some((sc, SortDir::Desc)) if sc == c_idx => None,
                                                _ => Some((c_idx, SortDir::Asc)),
                                            };
                                            cx.notify();
                                        });
                                    })
                                })
                                .child(
                                    div()
                                        .min_w_0()
                                        .truncate()
                                        .child(col.header.clone()),
                                )
                                .when(col.sortable, |d| d.child(Icon::new(sort_ic).size(px(12.0)))),
                        )
                        .children(resize_handle)
                }));

            let (act_row, act_col) = *active_cell_state.read(cx);
            let nav_orig_indices: Vec<usize> = page_slice.iter().map(|(_, oi, _)| *oi).collect();

            let mut rows_col = div().w_full().min_w_0().flex().flex_col();
            if top_spacer_px > 0.5 {
                rows_col = rows_col.child(div().w_full().h(px(top_spacer_px)));
            }

            if page_slice.is_empty() {
                rows_col = rows_col.child(
                    div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .h(px(96.0))
                        .text_sm()
                        .text_color(theme.muted_foreground)
                        .child("No matching results."),
                );
            } else {
                let on_row_click = self.on_row_click.clone();
                for (vis_i, (abs_row_idx, orig_idx, cells)) in page_slice.into_iter().enumerate() {
                    let is_last = vis_i + 1 == slice_len && bottom_spacer_px <= 0.5;
                    let is_active_row = abs_row_idx == act_row;
                    let cb_opt = on_row_click.clone();
                    let cell_sel_ent = active_cell_state.clone();
                    let cols_ref = col_specs.clone();
                    let widths_ref = live_widths.clone();
                    let order_ref = col_order.clone();
                    let focus_click = table_focus.clone();

                    rows_col = rows_col.child(
                        div()
                            .id(child_id(&self.id, "g_row", orig_idx))
                            .role(gpui::Role::Row)
                            .aria_row_index(abs_row_idx + 2)
                            .aria_selected(is_active_row)
                            .flex()
                            .items_center()
                            .h(row_h)
                            .px_4()
                            .gap_3()
                            .when(!is_last, |d| d.border_b_1().border_color(theme.border))
                            .when(is_last, |d| {
                                d.rounded_b(anthos_core::inner_radius(theme.radius_md()))
                            })
                            .when(is_active_row, |d| d.bg(theme.accent.opacity(0.45)))
                            .text_sm()
                            .text_color(theme.foreground)
                            .hover(|s| s.bg(theme.muted.opacity(0.3)))
                            .on_click(move |_, win, app| {
                                win.focus(&focus_click, app);
                                cell_sel_ent.update(app, |cell, cx| {
                                    cell.0 = abs_row_idx;
                                    cx.notify();
                                });
                                if let Some(ref cb) = cb_opt {
                                    cb(orig_idx, win, app);
                                }
                            })
                            .children(order_ref.into_iter().enumerate().map(move |(disp_pos, c_idx)| {
                                let col = &cols_ref[c_idx];
                                let val = cells.get(c_idx).cloned().unwrap_or_default();
                                let has_explicit_w =
                        col.width.is_some() || col.auto_width || resizables_global || col.resizable;
                                let col_w = widths_ref.get(c_idx).copied().unwrap_or(px(156.0));
                                let is_pin_edge = last_pinned_pos == Some(disp_pos);
                                let is_focused_cell = is_active_row && disp_pos == act_col;
                                div()
                                    .when(has_explicit_w, |d| d.w(col_w).flex_shrink_0())
                                    .when(!has_explicit_w, |d| d.flex_1().min_w_0())
                                    .when(is_pin_edge, |d| {
                                        d.pr_2().border_r_1().border_color(theme.border)
                                    })
                                    .child(
                                        Text::body_sm(val)
                                            .when(is_focused_cell, |t| t.primary())
                                            .truncate(),
                                    )
                            })),
                    );
                }
            }
            if bottom_spacer_px > 0.5 {
                rows_col = rows_col.child(div().w_full().h(px(bottom_spacer_px)));
            }

            let body_el: AnyElement = if let Some(vp_h) = self.virtual_height {
                div()
                    .w_full()
                    .h(vp_h)
                    .min_h_0()
                    .overflow_hidden()
                    .child(SmoothScrollViewport::new(slot_id(&self.id, "vscroll_vp"), &v_scroll).child(rows_col))
                    .into_any_element()
            } else {
                rows_col.into_any_element()
            };

            let nav_cell = active_cell_state.clone();
            let nav_scroll = v_scroll.clone();
            let nav_cols_len = col_order.len().max(1);
            let nav_activate = self.on_row_activate.or(self.on_row_click);
            let vp_h_num = self.virtual_height.map(f32::from).unwrap_or(320.0);

            let table_card = div()
                .id(slot_id(&self.id, "table_card"))
                .role(gpui::Role::Grid)
                .aria_row_count(total_filtered + 1)
                .aria_column_count(col_specs.len())
                .track_focus(&table_focus)
                .w_full()
                .min_w_0()
                .rounded(theme.radius_md())
                .border_1()
                .border_color(theme.border)
                .bg(theme.card)
                .on_key_down(move |ev: &KeyDownEvent, win, app| {
                    if total_filtered == 0 {
                        return;
                    }
                    let k = ev.keystroke.key.as_str();
                    match k {
                        "down" | "up" | "home" | "end" | "left" | "right" => {
                            app.stop_propagation();
                            let next_row = nav_cell.update(app, |(r, c), cx| {
                                match k {
                                    "down" => *r = (*r + 1).min(total_filtered - 1),
                                    "up" => *r = r.saturating_sub(1),
                                    "home" => *r = 0,
                                    "end" => *r = total_filtered - 1,
                                    "left" => *c = c.saturating_sub(1),
                                    "right" => *c = (*c + 1).min(nav_cols_len - 1),
                                    _ => {}
                                }
                                cx.notify();
                                *r
                            });
                            if virtual_range.is_some() {
                                nav_scroll.update(app, |s, cx| {
                                    let row_top = (next_row as f32) * row_h_px;
                                    let cur_y = s.scroll_y();
                                    if row_top < cur_y {
                                        s.set_scroll_y_synced(row_top);
                                        cx.notify();
                                    } else if row_top + row_h_px > cur_y + vp_h_num {
                                        s.set_scroll_y_synced((row_top + row_h_px - vp_h_num).max(0.0));
                                        cx.notify();
                                    }
                                });
                            }
                        }
                        "enter" => {
                            let cur_r = nav_cell.read(app).0;
                            if let Some(&orig) = nav_orig_indices.get(cur_r.saturating_sub(start))
                                && let Some(ref cb) = nav_activate
                            {
                                app.stop_propagation();
                                cb(orig, win, app);
                            }
                        }
                        _ => {}
                    }
                })
                .child(header)
                .child(body_el);

            let footer = render_footer(
                &self.id,
                &theme,
                page,
                total_pages,
                0,
                total_filtered,
                page_state,
                virtual_range,
            );

            let root = div()
                .id(self.id)
                .flex()
                .flex_col()
                .w_full()
                .min_w_0()
                .gap_3()
                .child(search_bar)
                .child(table_card)
                .child(footer);

            return refine_style(root, &self.style);
        }

        // 2. Column visibility: [Status, Email, Amount]
        let vis_state =
            window.use_keyed_state(slot_id(&self.id, "col_vis"), cx, |_, _| [true, true, true]);
        let cols_vis = *vis_state.read(cx);

        // 3. Sort state: Option<(SortColumn, SortDir)>
        let sort_state = window.use_keyed_state(
            slot_id(&self.id, "sort"),
            cx,
            |_, _| None::<(SortColumn, SortDir)>,
        );
        let current_sort = *sort_state.read(cx);

        // 4. Selection set seeded from initial `row.selected`
        let initial_selected: BTreeSet<SharedString> = self
            .rows
            .iter()
            .filter(|r| r.selected)
            .map(|r| r.id.clone())
            .collect();
        let sel_ctrl = Controllable::new(
            slot_id(&self.id, "selected_ids"),
            None,
            initial_selected,
            window,
            cx,
        );
        let selected_ids = sel_ctrl.get();
        let sel_setter = sel_ctrl.setter();

        // Filter rows
        let q_lower = query.trim().to_ascii_lowercase();
        let mut filtered: Vec<(usize, DataTableRow)> = self
            .rows
            .into_iter()
            .enumerate()
            .filter(|(_, r)| {
                if q_lower.is_empty() {
                    true
                } else {
                    r.email.as_ref().to_ascii_lowercase().contains(&q_lower)
                        || r.status.as_ref().to_ascii_lowercase().contains(&q_lower)
                        || r.id.as_ref().to_ascii_lowercase().contains(&q_lower)
                }
            })
            .collect();

        // Sort filtered rows
        if let Some((col, dir)) = current_sort {
            filtered.sort_by(|(_, a), (_, b)| {
                let ord = match col {
                    SortColumn::Status => a.status.as_ref().cmp(b.status.as_ref()),
                    SortColumn::Email => a
                        .email
                        .as_ref()
                        .to_ascii_lowercase()
                        .cmp(&b.email.as_ref().to_ascii_lowercase()),
                    SortColumn::Amount => a.amount.partial_cmp(&b.amount).unwrap_or(Ordering::Equal),
                };
                match dir {
                    SortDir::Asc => ord,
                    SortDir::Desc => ord.reverse(),
                }
            });
        }

        let total_filtered = filtered.len();
        let total_pages = ((total_filtered + self.page_size - 1) / self.page_size).max(1);
        let page = (*page_state.read(cx)).clamp(1, total_pages);

        let selected_filtered_count = filtered
            .iter()
            .filter(|(_, r)| selected_ids.contains(&r.id))
            .count();

        let header_check_state = if total_filtered == 0 || selected_filtered_count == 0 {
            CheckedState::Unchecked
        } else if selected_filtered_count == total_filtered {
            CheckedState::Checked
        } else {
            CheckedState::Indeterminate
        };

        let top_bar = render_top_bar(
            &self.id,
            self.filter_placeholder,
            query,
            query_state,
            page_state.clone(),
            vis_state,
            cols_vis,
        );

        let filtered_ids: Vec<SharedString> =
            filtered.iter().map(|(_, r)| r.id.clone()).collect();
        let header_row = render_header_row(
            &self.id,
            &theme,
            cols_vis,
            current_sort,
            sort_state,
            header_check_state,
            filtered_ids,
            selected_ids.clone(),
            sel_setter.clone(),
        );

        // Visible page slice
        let start = (page - 1) * self.page_size;
        let page_slice: Vec<(usize, DataTableRow)> = filtered
            .into_iter()
            .skip(start)
            .take(self.page_size)
            .collect();
        let slice_len = page_slice.len();

        let mut table_container = div()
            .w_full()
            .rounded(theme.radius_md())
            .border_1()
            .border_color(theme.border)
            .bg(theme.card)
            .child(header_row);

        if page_slice.is_empty() {
            table_container = table_container.child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .h(px(96.0))
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child("No matching results."),
            );
        } else {
            let on_toggle_ext = self.on_toggle_row.clone();
            for (vis_i, (orig_idx, row)) in page_slice.into_iter().enumerate() {
                let is_sel = selected_ids.contains(&row.id);
                let is_last = vis_i + 1 == slice_len;
                let tr = render_data_table_row(DataRowParams {
                    id: &self.id,
                    orig_idx,
                    row,
                    is_sel,
                    is_last,
                    size: self.size,
                    cols_vis,
                    selected_ids: &selected_ids,
                    sel_setter: &sel_setter,
                    on_toggle_row: &on_toggle_ext,
                    theme: &theme,
                });
                table_container = table_container.child(tr);
            }
        }

        let footer = render_footer(
            &self.id,
            &theme,
            page,
            total_pages,
            selected_filtered_count,
            total_filtered,
            page_state,
            None,
        );

        let root = div()
            .id(self.id)
            .flex()
            .flex_col()
            .w_full()
            .gap_3()
            .child(top_bar)
            .child(table_container)
            .child(footer);

        refine_style(root, &self.style)
    }
}

#[cfg(test)]
mod tests {
    use super::compute_virtual_row_window;

    #[test]
    fn virtual_row_window_handles_100k_rows_in_constant_slice() {
        let (start, end, top, bot) = compute_virtual_row_window(100_000, 36.0, 0.0, 360.0);
        assert_eq!(start, 0);
        assert!(end <= 16);
        assert_eq!(top, 0.0);
        assert!(bot > 3_590_000.0);

        let (start_mid, end_mid, top_mid, bot_mid) =
            compute_virtual_row_window(100_000, 36.0, 1_800_000.0, 360.0);
        assert!(start_mid >= 49_990);
        assert!(end_mid - start_mid <= 20);
        assert!(top_mid > 1_790_000.0);
        assert!(bot_mid > 1_790_000.0);
    }
}
