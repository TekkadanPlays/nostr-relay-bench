//! Axis-locked pointer-captured drag-to-reorder primitive (`@dnd-kit/sortable` / Framer `Reorder` equivalent).
//!
//! Built on [`PointerDrag`] so fast vertical or horizontal drags never drop pointer capture:
//! - The grabbed item lifts into a floating `absolute()` grip layer (`CursorStyle::ClosedHand`,
//!   elevated shadow, ring highlight) moving 1:1 with the user's cursor.
//! - Non-dragged sibling items smoothly glide (`~140ms` exponential ease-out) around the moving
//!   card via relative offsets while an exact-dimension in-flow spacer preserves 100% constant
//!   outer container height (`0.0px` page reflow).

mod session;

use std::sync::Arc;

use anthos_core::{ActiveTheme, Instant};
use gpui::{
    canvas, div, prelude::*, px, AnyElement, App, Bounds, CursorStyle, ElementId, IntoElement,
    Pixels, RenderOnce, ScrollEvent, Window,
};

use crate::drag::{DragAxis, PointerDrag, TouchDragActivation};
use crate::id::{child_id, slot_id};

pub use session::{compute_drop_index, reorder_vec, target_displacement};
use session::{schedule_slide_tick, SortableSession};

/// Vertical or horizontal drag-reorderable list container.
#[derive(IntoElement)]
pub struct SortableList {
    id: ElementId,
    axis: DragAxis,
    item_stride: f32,
    gap_px: f32,
    max_height: Option<Pixels>,
    items: Vec<AnyElement>,
    on_reorder: Option<Arc<dyn Fn(usize, usize, &mut Window, &mut App) + 'static>>,
}

impl SortableList {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            axis: DragAxis::Vertical,
            item_stride: 44.0,
            gap_px: 0.0,
            max_height: None,
            items: Vec::new(),
            on_reorder: None,
        }
    }

    pub fn axis(mut self, axis: DragAxis) -> Self {
        self.axis = axis;
        self
    }

    /// Caps height and enables mouse-wheel scrolling + edge auto-scroll during pointer drags.
    pub fn max_height(mut self, height: impl Into<Pixels>) -> Self {
        self.max_height = Some(height.into());
        self
    }

    /// Approximate height (vertical) or width (horizontal) of one item in pixels,
    /// used as initial fallback before the first drag frame measures exact bounds.
    pub fn item_stride(mut self, stride_px: f32) -> Self {
        self.item_stride = stride_px.max(16.0);
        self
    }

    pub fn gap(mut self, gap_px: f32) -> Self {
        self.gap_px = gap_px.max(0.0);
        self
    }

    pub fn item(mut self, element: impl IntoElement) -> Self {
        self.items.push(element.into_any_element());
        self
    }

    pub fn items(mut self, elements: impl IntoIterator<Item = impl IntoElement>) -> Self {
        for el in elements {
            self.items.push(el.into_any_element());
        }
        self
    }

    pub fn on_reorder(
        mut self,
        handler: impl Fn(usize, usize, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_reorder = Some(Arc::new(handler));
        self
    }
}

impl RenderOnce for SortableList {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme().clone();
        let total = self.items.len();
        let axis = self.axis;
        let on_reorder = self.on_reorder;

        let session = window.use_keyed_state(
            slot_id(&self.id, "sortable_session"),
            cx,
            |_, _| SortableSession::default(),
        );
        let snap = session.read(cx).clone();
        let item_extent = if snap.measured_item_px > 1.0 {
            snap.measured_item_px
        } else {
            self.item_stride
        };
        let stride = (item_extent + self.gap_px).max(16.0);
        let fallback_stride = (self.item_stride + self.gap_px).max(16.0);
        let gap_px = self.gap_px;
        let target_idx = snap
            .active_from
            .filter(|_| snap.dragging)
            .map(|from| compute_drop_index(from, total, snap.delta_px, stride));

        let is_vertical = matches!(axis, DragAxis::Vertical | DragAxis::Both);
        let max_scroll_px = self
            .max_height
            .map(|mh| ((total as f32 * stride) - f32::from(mh)).max(0.0))
            .unwrap_or(0.0);
        if (snap.max_scroll_px - max_scroll_px).abs() > 0.5 || snap.scroll_px > max_scroll_px {
            session.update(cx, |s, _| {
                s.max_scroll_px = max_scroll_px;
                if s.scroll_px > max_scroll_px {
                    s.scroll_px = max_scroll_px;
                }
            });
        }

        let mut container = div()
            .id(self.id.clone())
            .relative()
            .flex()
            .w_full()
            .min_w_0()
            .gap(px(gap_px))
            .when(self.max_height.is_some() && is_vertical, |d| {
                d.top(px(-snap.scroll_px))
            });

        container = if is_vertical {
            container.flex_col()
        } else {
            container.flex_row().items_center()
        };

        // Subtle landing-slot well painted behind all siblings at `target_idx * stride`
        if let Some(target) = target_idx {
            let slot_origin = target as f32 * stride;
            let well = if is_vertical {
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .top(px(slot_origin))
                    .h(px(item_extent))
                    .rounded(theme.radius_md())
                    .border_1()
                    .border_color(theme.primary.opacity(0.35))
                    .bg(theme.muted.opacity(0.28))
            } else {
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(px(slot_origin))
                    .w(px(item_extent))
                    .rounded(theme.radius_md())
                    .border_1()
                    .border_color(theme.primary.opacity(0.35))
                    .bg(theme.muted.opacity(0.28))
            };
            container = container.child(well);
        }

        let mut floating_item: Option<(usize, AnyElement)> = None;

        for (idx, child) in self.items.into_iter().enumerate() {
            let is_dragged = snap.dragging && snap.active_from == Some(idx);

            let slot = if is_dragged {
                floating_item = Some((idx, child));
                // Invisible exact-dimension spacer keeps outer container layout 100% invariant
                // while keeping `PointerDrag` mounted with the same `drag_id` & pointer capture.
                if is_vertical {
                    div().w_full().min_w_0().h(px(item_extent))
                } else {
                    div().h_full().w(px(item_extent))
                }
            } else {
                let offset = snap.visual_offsets.get(idx).copied().unwrap_or(0.0);
                if is_vertical {
                    div()
                        .w_full()
                        .min_w_0()
                        .relative()
                        .top(px(offset))
                        .child(child)
                } else {
                    div()
                        .relative()
                        .left(px(offset))
                        .child(child)
                }
            };

            let sess_start = session.clone();
            let sess_move = session.clone();
            let sess_end = session.clone();
            let reorder_cb = on_reorder.clone();
            let drag_id = child_id(&self.id, "sort_row", idx);

            let drag_wrapped = PointerDrag::new(drag_id, slot)
                .axis(axis)
                .touch_activation(TouchDragActivation::LongPress)
                .cursor(CursorStyle::OpenHand)
                .active_cursor(CursorStyle::ClosedHand)
                .on_drag_start(move |_, win, app| {
                    let lift_now = win.last_input_was_touch();
                    sess_start.update(app, |s, app| {
                        s.active_from = Some(idx);
                        s.last_drop_target = Some(idx);
                        s.dragging = lift_now;
                        s.delta_px = 0.0;
                        s.raw_delta_px = 0.0;
                        s.grab_scroll_px = s.scroll_px;
                        s.auto_scroll_vel = 0.0;
                        s.visual_offsets.resize(total, 0.0);
                        s.visual_offsets.fill(0.0);
                        s.anim_scheduled = false;
                        s.last_tick = None;
                        if lift_now {
                            app.notify();
                        }
                    });
                })
                .on_drag_move(move |frame, win, app| {
                    let (raw_delta, measured) = if is_vertical {
                        (
                            f32::from(frame.position.y - frame.start_position.y),
                            f32::from(frame.element_bounds.size.height),
                        )
                    } else {
                        (
                            f32::from(frame.position.x - frame.start_position.x),
                            f32::from(frame.element_bounds.size.width),
                        )
                    };
                    let should_start_tick = sess_move.update(app, |s, app| {
                        if measured > 1.0 {
                            s.measured_item_px = measured;
                        }
                        s.raw_delta_px = raw_delta;
                        let delta = raw_delta + (s.scroll_px - s.grab_scroll_px);
                        s.delta_px = delta;
                        s.auto_scroll_vel = if is_vertical && s.max_scroll_px > 0.0 {
                            if let Some(vp) = s.viewport_bounds {
                                let py = f32::from(frame.position.y);
                                let top = f32::from(vp.top());
                                let bot = f32::from(vp.bottom());
                                if py < top + 36.0 && s.scroll_px > 0.0 {
                                    -240.0
                                } else if py > bot - 36.0 && s.scroll_px < s.max_scroll_px {
                                    240.0
                                } else {
                                    0.0
                                }
                            } else {
                                0.0
                            }
                        } else {
                            0.0
                        };
                        if raw_delta.abs() >= 3.0 {
                            s.dragging = true;
                        }
                        let mut kick = false;
                        if s.dragging {
                            let cur_stride = if s.measured_item_px > 1.0 {
                                (s.measured_item_px + gap_px).max(16.0)
                            } else {
                                fallback_stride
                            };
                            let target = compute_drop_index(idx, total, delta, cur_stride);
                            if s.last_drop_target != Some(target) {
                                s.last_drop_target = Some(target);
                                if win.last_input_was_touch() {
                                    anthos_core::trigger_haptic(
                                        anthos_core::HapticKind::SelectionChanged,
                                        app,
                                    );
                                }
                            }
                            s.visual_offsets.resize(total, 0.0);
                            let needs_slide = (0..total).any(|i| {
                                let goal = target_displacement(i, idx, target, cur_stride);
                                (s.visual_offsets[i] - goal).abs() > 0.35
                            });
                            if (needs_slide || s.auto_scroll_vel.abs() > 0.5) && !s.anim_scheduled {
                                s.anim_scheduled = true;
                                s.last_tick = Some(Instant::now());
                                kick = true;
                            }
                            app.notify();
                        }
                        kick
                    });
                    if should_start_tick {
                        schedule_slide_tick(&sess_move, total, gap_px, fallback_stride, win);
                    }
                })
                .on_drag_end(move |win, app| {
                    let (was_dragging, from_opt, end_delta, end_measured) = {
                        let r = sess_end.read(app);
                        (r.dragging, r.active_from, r.delta_px, r.measured_item_px)
                    };
                    sess_end.update(app, |s, app| {
                        s.active_from = None;
                        s.last_drop_target = None;
                        s.dragging = false;
                        s.delta_px = 0.0;
                        s.raw_delta_px = 0.0;
                        s.auto_scroll_vel = 0.0;
                        s.visual_offsets.fill(0.0);
                        s.anim_scheduled = false;
                        s.last_tick = None;
                        if was_dragging {
                            app.notify();
                        }
                    });
                    if was_dragging {
                        if let Some(from) = from_opt {
                            let end_stride = if end_measured > 1.0 {
                                (end_measured + gap_px).max(16.0)
                            } else {
                                fallback_stride
                            };
                            let to = compute_drop_index(from, total, end_delta, end_stride);
                            if from != to {
                                if let Some(ref cb) = reorder_cb {
                                    cb(from, to, win, app);
                                }
                            }
                        }
                    }
                });

            container = if is_vertical {
                container.child(div().w_full().min_w_0().child(drag_wrapped))
            } else {
                container.child(div().child(drag_wrapped))
            };
        }

        // Paint the floating gripped tile LAST so it stays elevated above every sliding sibling
        if let Some((from, dragged_child)) = floating_item {
            let max_origin = (total.saturating_sub(1) as f32) * stride;
            let float_pos = (from as f32 * stride + snap.delta_px).clamp(-6.0, max_origin + 6.0);
            let gripped = if is_vertical {
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .top(px(float_pos))
                    .rounded(theme.radius_md())
                    .bg(theme.card)
                    .border_1()
                    .border_color(theme.ring)
                    .shadow_lg()
                    .cursor(CursorStyle::ClosedHand)
                    .child(dragged_child)
            } else {
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(px(float_pos))
                    .w(px(item_extent))
                    .rounded(theme.radius_md())
                    .bg(theme.card)
                    .border_1()
                    .border_color(theme.ring)
                    .shadow_lg()
                    .cursor(CursorStyle::ClosedHand)
                    .child(dragged_child)
            };
            container = container.child(gripped);
        }

        if let Some(max_h) = self.max_height {
            let sess_wheel = session.clone();
            let sess_bounds = session;
            div()
                .id(slot_id(&self.id, "viewport"))
                .relative()
                .w_full()
                .min_w_0()
                .max_h(max_h)
                .overflow_hidden()
                .child(
                    canvas(
                        move |bounds: Bounds<Pixels>, _, cx| {
                            sess_bounds.update(cx, |s, _| {
                                s.viewport_bounds = Some(bounds);
                            });
                        },
                        |_, _, _, _| {},
                    )
                    .absolute()
                    .inset_0(),
                )
                .on_scroll(move |ev: &ScrollEvent, _win, cx| {
                    let dy = f32::from(ev.delta.pixel_delta(px(24.0)).y);
                    if dy.abs() > 0.1 {
                        sess_wheel.update(cx, |s, cx| {
                            s.scroll_px = (s.scroll_px - dy).clamp(0.0, s.max_scroll_px);
                            cx.notify();
                        });
                        cx.stop_propagation();
                    }
                })
                .child(container)
                .into_any_element()
        } else {
            container.into_any_element()
        }
    }
}
