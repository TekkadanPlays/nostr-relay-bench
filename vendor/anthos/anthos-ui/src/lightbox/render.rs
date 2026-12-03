use anthos_core::{refine_style, ActiveTheme, StyledExt};
use anthos_icons::Lucide;
use anthos_primitives::{child_id, slot_id, Controllable, DragAxis, ModalLayout, ModalPortal, PointerDrag};
use gpui::{
    div, prelude::*, px, App, FontWeight, IntoElement, KeyDownEvent, RenderOnce, SharedString,
    Window,
};

use crate::badge::{Badge, BadgeVariant};
use crate::button::{Button, ButtonSize, ButtonVariant};

use super::{
    clamp_zoom_percent, Lightbox, LightboxSlide, MAX_ZOOM_PERCENT, MIN_ZOOM_PERCENT,
    ZOOM_STEP_PERCENT,
};

impl RenderOnce for Lightbox {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme().clone();
        let open_state = Controllable::new(
            slot_id(&self.id, "open"),
            self.open,
            self.default_open,
            window,
            cx,
        );
        let idx_state = Controllable::new(
            slot_id(&self.id, "index"),
            self.active_index,
            self.default_index,
            window,
            cx,
        );
        let zoom_state = Controllable::new(
            slot_id(&self.id, "zoom"),
            self.zoom_percent,
            self.default_zoom_percent,
            window,
            cx,
        );

        let is_open = open_state.get();
        let emit_open = open_state.emitter(self.on_open_change);
        let emit_nav = idx_state.emitter(self.on_navigate);
        let emit_zoom = zoom_state.emitter(self.on_zoom_change);

        let total = self.slides.len();
        let safe_idx = if total == 0 {
            0
        } else {
            idx_state.get().min(total - 1)
        };
        let zoom = clamp_zoom_percent(zoom_state.get());
        let current_slide = self
            .slides
            .get(safe_idx)
            .cloned()
            .unwrap_or_else(|| LightboxSlide::new("Empty Lightbox"));

        let lb_id = self.id.clone();
        let close_fn = emit_open.clone();
        let content_style = self.style;
        let pan_state = window.use_keyed_state(slot_id(&lb_id, "pan"), cx, |_, _| (0.0_f32, 0.0_f32));
        let pan_base_state =
            window.use_keyed_state(slot_id(&lb_id, "pan_base"), cx, |_, _| (0.0_f32, 0.0_f32));
        let focus = window
            .use_keyed_state(slot_id(&lb_id, "focus"), cx, |_, cx| cx.focus_handle())
            .read(cx)
            .clone();

        ModalPortal::new(self.id)
            .open(is_open)
            .layout(ModalLayout::Centered)
            .priority(92)
            .on_open_change_arc(Some(emit_open))
            .content(move |_win, app| {
                let z_out = emit_zoom.clone();
                let z_reset = emit_zoom.clone();
                let z_in = emit_zoom.clone();
                let z_key = emit_zoom.clone();
                let nav_prev = emit_nav.clone();
                let nav_next = emit_nav.clone();
                let nav_key_prev = emit_nav.clone();
                let nav_key_next = emit_nav.clone();
                let close_x = close_fn.clone();
                let close_key = close_fn;
                let pan = *pan_state.read(app);
                let pan_reset_btn = pan_state.clone();
                let pan_reset_key = pan_state.clone();
                let pan_start = pan_state.clone();
                let pan_base_start = pan_base_state.clone();
                let pan_move = pan_state;
                let pan_base_move = pan_base_state;

                let prev_idx = if total <= 1 {
                    0
                } else if safe_idx == 0 {
                    total - 1
                } else {
                    safe_idx - 1
                };
                let next_idx = if total <= 1 { 0 } else { (safe_idx + 1) % total };

                let dots = (0..total).map(|i| {
                    let nav_dot = emit_nav.clone();
                    let active = i == safe_idx;
                    div()
                        .id(child_id(&lb_id, "dot", i))
                        .h(px(6.0))
                        .w(if active { px(18.0) } else { px(6.0) })
                        .rounded(theme.radius_full())
                        .bg(if active { theme.primary } else { theme.border })
                        .on_click(move |_ev, w, app| nav_dot(i, w, app))
                });

                let panel = div()
                    .id(slot_id(&lb_id, "panel"))
                    .track_focus(&focus)
                    .on_key_down(move |ev: &KeyDownEvent, w, cx| {
                        match ev.keystroke.key.as_str() {
                            "escape" => {
                                cx.stop_propagation();
                                close_key(false, w, cx);
                            }
                            "left" if total > 1 => {
                                cx.stop_propagation();
                                nav_key_prev(prev_idx, w, cx);
                            }
                            "right" if total > 1 => {
                                cx.stop_propagation();
                                nav_key_next(next_idx, w, cx);
                            }
                            "=" | "+" => {
                                cx.stop_propagation();
                                z_key(clamp_zoom_percent(zoom + ZOOM_STEP_PERCENT), w, cx);
                            }
                            "-" => {
                                cx.stop_propagation();
                                z_key(
                                    clamp_zoom_percent(zoom.saturating_sub(ZOOM_STEP_PERCENT)),
                                    w,
                                    cx,
                                );
                            }
                            "0" => {
                                cx.stop_propagation();
                                pan_reset_key.update(cx, |p, _| *p = (0.0, 0.0));
                                z_key(100, w, cx);
                            }
                            _ => {}
                        }
                    })
                    .w(px(760.0))
                    .max_w_full()
                    .min_w_0()
                    .overflow_hidden()
                    .flex()
                    .flex_col()
                    .rounded(theme.radius_xl())
                    .border_1()
                    .border_color(theme.border)
                    .bg(theme.background)
                    .text_color(theme.foreground)
                    .elevation_lg()
                    .child(
                        div()
                            .w_full()
                            .min_w_0()
                            .rounded_t_inner(theme.radius_xl())
                            .px_4()
                            .py_2p5()
                            .border_b_1()
                            .border_color(theme.border)
                            .bg(theme.card)
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_3()
                            .child(
                                div()
                                    .flex()
                                    .flex_1()
                                    .min_w_0()
                                    .items_center()
                                    .gap_2p5()
                                    .child(Badge::mono(SharedString::from(format!(
                                        "{} / {}",
                                        if total == 0 { 0 } else { safe_idx + 1 },
                                        total
                                    ))))
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(theme.foreground)
                                            .truncate()
                                            .child(current_slide.title.clone()),
                                    )
                                    .children(current_slide.dimensions_label.clone().map(|dim| {
                                        Badge::new(dim).variant(BadgeVariant::Outline)
                                    })),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_shrink_0()
                                    .items_center()
                                    .gap_1p5()
                                    .child(
                                        Button::new(slot_id(&lb_id, "zoom_out"), "")
                                            .size(ButtonSize::Xs)
                                            .variant(ButtonVariant::Outline)
                                            .icon(Lucide::ZoomOut)
                                            .disabled(zoom <= MIN_ZOOM_PERCENT)
                                            .on_click(move |_ev, w, app| {
                                                z_out(
                                                    clamp_zoom_percent(
                                                        zoom.saturating_sub(ZOOM_STEP_PERCENT),
                                                    ),
                                                    w,
                                                    app,
                                                );
                                            }),
                                    )
                                    .child(
                                        Button::new(
                                            slot_id(&lb_id, "zoom_reset"),
                                            SharedString::from(format!("{zoom}%")),
                                        )
                                        .size(ButtonSize::Xs)
                                        .variant(ButtonVariant::Secondary)
                                        .on_click(move |_ev, w, app| {
                                            pan_reset_btn.update(app, |p, _| *p = (0.0, 0.0));
                                            z_reset(100, w, app);
                                        }),
                                    )
                                    .child(
                                        Button::new(slot_id(&lb_id, "zoom_in"), "")
                                            .size(ButtonSize::Xs)
                                            .variant(ButtonVariant::Outline)
                                            .icon(Lucide::ZoomIn)
                                            .disabled(zoom >= MAX_ZOOM_PERCENT)
                                            .on_click(move |_ev, w, app| {
                                                z_in(
                                                    clamp_zoom_percent(zoom + ZOOM_STEP_PERCENT),
                                                    w,
                                                    app,
                                                );
                                            }),
                                    )
                                    .child(
                                        Button::new(slot_id(&lb_id, "close"), "")
                                            .size(ButtonSize::Xs)
                                            .variant(ButtonVariant::Ghost)
                                            .icon(Lucide::X)
                                            .on_click(move |_ev, w, app| close_x(false, w, app)),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .w_full()
                            .h(px(340.0))
                            .px_3()
                            .bg(theme.surface_sunken())
                            .overflow_hidden()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_3()
                            .child(
                                Button::new(slot_id(&lb_id, "prev"), "")
                                    .size(ButtonSize::Icon)
                                    .variant(ButtonVariant::Outline)
                                    .icon(Lucide::ChevronLeft)
                                    .disabled(total <= 1)
                                    .on_click(move |_ev, w, app| nav_prev(prev_idx, w, app)),
                            )
                            .child(
                                PointerDrag::new(
                                    slot_id(&lb_id, "pan_drag"),
                                    div()
                                        .flex_1()
                                        .h_full()
                                        .overflow_hidden()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .child(
                                            div()
                                                .relative()
                                                .left(px(pan.0))
                                                .top(px(pan.1))
                                                .child(current_slide.render_preview(zoom, &theme)),
                                        ),
                                )
                                .axis(DragAxis::Both)
                                .on_drag_start(move |_, _, cx| {
                                    let cur = *pan_start.read(cx);
                                    pan_base_start.update(cx, |b, _| *b = cur);
                                })
                                .on_drag_move(move |frame, _, cx| {
                                    let base = *pan_base_move.read(cx);
                                    let dx = f32::from(frame.position.x - frame.start_position.x);
                                    let dy = f32::from(frame.position.y - frame.start_position.y);
                                    pan_move.update(cx, |p, app| {
                                        *p = (
                                            (base.0 + dx).clamp(-260.0, 260.0),
                                            (base.1 + dy).clamp(-220.0, 220.0),
                                        );
                                        app.notify();
                                    });
                                }),
                            )
                            .child(
                                Button::new(slot_id(&lb_id, "next"), "")
                                    .size(ButtonSize::Icon)
                                    .variant(ButtonVariant::Outline)
                                    .icon(Lucide::ChevronRight)
                                    .disabled(total <= 1)
                                    .on_click(move |_ev, w, app| nav_next(next_idx, w, app)),
                            ),
                    )
                    .child(
                        div()
                            .w_full()
                            .min_w_0()
                            .rounded_b_inner(theme.radius_xl())
                            .px_4()
                            .py_3()
                            .border_t_1()
                            .border_color(theme.border)
                            .bg(theme.card)
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_4()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_sm()
                                    .text_color(theme.muted_foreground)
                                    .child(current_slide.caption.unwrap_or_else(|| {
                                        SharedString::from("Click 100% to reset zoom level.")
                                    })),
                            )
                            .child(div().flex().items_center().gap_1p5().children(dots)),
                    );

                refine_style(panel, &content_style)
            })
    }
}
