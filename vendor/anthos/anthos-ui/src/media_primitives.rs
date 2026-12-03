//! Composable GPU media transport primitives: [`VideoSurface`], [`MediaTimeline`],
//! [`AutoHideHud`], and [`format_media_timecode`].

use std::sync::Arc;

use anthos_core::{
    refine_style, ActiveTheme, ControlSize, Disableable, Sizable, StyledExt,
};
use anthos_icons::{Icon, Lucide};
use anthos_primitives::{child_id, slot_id, Controllable, DragAxis, PointerDrag};
use gpui::{
    canvas, div, prelude::*, px, AnyElement, App, Bounds, ElementId, FontWeight, IntoElement,
    MouseButton, MouseMoveEvent, ParentElement, Pixels, RenderOnce, SharedString, StyleRefinement,
    Styled, Window,
};

use crate::aspect_ratio::AspectRatio;
use crate::badge::{Badge, BadgeVariant};

/// Formats playback seconds as `MM:SS` under 1 hour or `HH:MM:SS` at 1 hour and above.
///
/// Non-finite or negative values clamp to `"00:00"`.
pub fn format_media_timecode(seconds: f32) -> String {
    if !seconds.is_finite() || seconds <= 0.0 {
        return "00:00".into();
    }
    let total = seconds.round() as u32;
    let hours = total / 3600;
    let mins = (total % 3600) / 60;
    let secs = total % 60;
    if hours > 0 {
        format!("{hours:02}:{mins:02}:{secs:02}")
    } else {
        format!("{mins:02}:{secs:02}")
    }
}

/// Playback lifecycle status shown on [`VideoSurface`].
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub enum MediaStatus {
    #[default]
    Idle,
    Playing,
    Paused,
    Buffering,
    Live,
    Error(SharedString),
}

/// Interactive `16:9` (configurable) video & watch-party stage slot with bounds measurement.
#[derive(IntoElement)]
pub struct VideoSurface {
    id: ElementId,
    style: StyleRefinement,
    aspect_ratio: f32,
    title: Option<SharedString>,
    subtitle: Option<SharedString>,
    status: MediaStatus,
    poster: Option<AnyElement>,
    video_canvas: Option<gpui::Entity<anthos_base::VideoCanvasView>>,
    on_toggle_play: Option<Arc<dyn Fn(&mut Window, &mut App) + 'static>>,
    on_bounds: Option<Arc<dyn Fn(Bounds<Pixels>, &mut Window, &mut App) + 'static>>,
}

impl VideoSurface {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            style: StyleRefinement::default(),
            aspect_ratio: 16.0 / 9.0,
            title: None,
            subtitle: None,
            status: MediaStatus::Idle,
            poster: None,
            video_canvas: None,
            on_toggle_play: None,
            on_bounds: None,
        }
    }

    pub fn aspect_ratio(mut self, ratio: f32) -> Self {
        self.aspect_ratio = ratio.clamp(0.25, 4.0);
        self
    }

    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = Some(title.into());
        self
    }

    pub fn subtitle(mut self, subtitle: impl Into<SharedString>) -> Self {
        self.subtitle = Some(subtitle.into());
        self
    }

    pub fn status(mut self, status: MediaStatus) -> Self {
        self.status = status;
        self
    }

    pub fn poster(mut self, poster: impl IntoElement) -> Self {
        self.poster = Some(poster.into_any_element());
        self
    }

    /// Attaches an isolated `R0` [`anthos_base::VideoCanvasView`] leaf element to render live decoded frames.
    pub fn video_canvas(mut self, canvas: gpui::Entity<anthos_base::VideoCanvasView>) -> Self {
        self.video_canvas = Some(canvas);
        self
    }

    pub fn on_toggle_play(
        mut self,
        handler: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_toggle_play = Some(Arc::new(handler));
        self
    }

    /// Invoked whenever layout resolves the video surface's screen bounds (useful for hybrid DOM/native overlays).
    pub fn on_bounds(
        mut self,
        handler: impl Fn(Bounds<Pixels>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_bounds = Some(Arc::new(handler));
        self
    }
}

impl Styled for VideoSurface {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for VideoSurface {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme().clone();
        let last_bounds = window.use_keyed_state(
            slot_id(&self.id, "last_bounds"),
            cx,
            |_, _| None::<Bounds<Pixels>>,
        );
        let on_bounds = self.on_bounds;
        let bounds_probe = canvas(
            move |bounds: Bounds<Pixels>, win, app| {
                let changed = last_bounds.update(app, |prev, _| {
                    let diff = prev.map_or(true, |b| {
                        (f32::from(b.origin.x) - f32::from(bounds.origin.x)).abs() > 0.5
                            || (f32::from(b.origin.y) - f32::from(bounds.origin.y)).abs() > 0.5
                            || (f32::from(b.size.width) - f32::from(bounds.size.width)).abs() > 0.5
                            || (f32::from(b.size.height) - f32::from(bounds.size.height)).abs() > 0.5
                    });
                    if diff {
                        *prev = Some(bounds);
                    }
                    diff
                });
                if changed {
                    if let Some(ref cb) = on_bounds {
                        cb(bounds, win, app);
                    }
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0();

        let (status_badge, center_icon) = match &self.status {
            MediaStatus::Playing => (None, None),
            MediaStatus::Live => (
                Some(Badge::new("LIVE").variant(BadgeVariant::Destructive)),
                None,
            ),
            MediaStatus::Paused => (
                Some(Badge::new("Paused").variant(BadgeVariant::Secondary)),
                Some(Lucide::Play),
            ),
            MediaStatus::Buffering => (
                Some(Badge::new("Buffering...").variant(BadgeVariant::Outline)),
                Some(Lucide::Loader2),
            ),
            MediaStatus::Idle => (None, Some(Lucide::Play)),
            MediaStatus::Error(msg) => (
                Some(Badge::new(msg.clone()).variant(BadgeVariant::Destructive)),
                Some(Lucide::AlertCircle),
            ),
        };

        let has_live_frame = self
            .video_canvas
            .as_ref()
            .is_some_and(|vc| vc.read(cx).has_frame());
        let hide_placeholder =
            has_live_frame && matches!(self.status, MediaStatus::Playing | MediaStatus::Live);

        let on_toggle = self.on_toggle_play;
        let inner = div()
            .id(self.id)
            .relative()
            .size_full()
            .min_w_0()
            .overflow_hidden()
            .rounded(theme.radius_lg())
            .border_1()
            .border_color(theme.border)
            .bg(theme.surface_sunken())
            .when_some(on_toggle, |d, cb| {
                d.on_click(move |_, win, app| cb(win, app))
            })
            .child(bounds_probe)
            .when_some(self.poster, |d, el| {
                d.child(div().absolute().inset_0().overflow_hidden().child(el))
            })
            .when_some(self.video_canvas, |d, vc| {
                d.child(div().absolute().inset_0().overflow_hidden().child(vc))
            })
            .when(!hide_placeholder && (center_icon.is_some() || self.title.is_some()), |d| {
                d.child(
                    div()
                        .size_full()
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .gap_2()
                        .p_4()
                        .when_some(center_icon, |col, ic| {
                            col.child(
                                div()
                                    .size(px(44.0))
                                    .rounded(theme.radius_full())
                                    .bg(theme.primary.opacity(0.16))
                                    .border_1()
                                    .border_color(theme.primary.opacity(0.45))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(Icon::new(ic).size(px(20.0)).color(theme.primary)),
                            )
                        })
                        .when_some(self.title, |col, t| {
                            col.child(
                                div()
                                    .max_w_full()
                                    .truncate()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme.foreground)
                                    .child(t),
                            )
                        })
                        .when_some(self.subtitle, |col, sub| {
                            col.child(
                                div()
                                    .max_w_full()
                                    .truncate()
                                    .text_xs()
                                    .text_color(theme.muted_foreground)
                                    .child(sub),
                            )
                        }),
                )
            })
            .when_some(status_badge, |d, badge| {
                d.child(div().absolute().top_2p5().right_2p5().child(badge))
            });

        let root = div()
            .w_full()
            .min_w_0()
            .child(AspectRatio::new(self.aspect_ratio).child(inner));

        refine_style(root, &self.style)
    }
}

/// Interactive media timeline scrubber supporting buffered ranges, chapter notches, and hover preview.
#[derive(IntoElement)]
pub struct MediaTimeline {
    id: ElementId,
    style: StyleRefinement,
    size: ControlSize,
    position_secs: f32,
    duration_secs: f32,
    buffered_ranges: Vec<(f32, f32)>,
    chapters: Vec<(f32, SharedString)>,
    disabled: bool,
    uncontrolled: bool,
    on_seek: Option<Arc<dyn Fn(f32, &mut Window, &mut App) + 'static>>,
}

impl MediaTimeline {
    pub fn new(id: impl Into<ElementId>, position_secs: f32, duration_secs: f32) -> Self {
        Self {
            id: id.into(),
            style: StyleRefinement::default(),
            size: ControlSize::Md,
            position_secs: position_secs.max(0.0),
            duration_secs: duration_secs.max(0.1),
            buffered_ranges: Vec::new(),
            chapters: Vec::new(),
            disabled: false,
            uncontrolled: false,
            on_seek: None,
        }
    }

    pub fn buffered_secs(mut self, end_secs: f32) -> Self {
        let clamped = end_secs.clamp(0.0, self.duration_secs);
        self.buffered_ranges = vec![(0.0, clamped)];
        self
    }

    pub fn buffered_ranges(mut self, ranges: Vec<(f32, f32)>) -> Self {
        self.buffered_ranges = ranges;
        self
    }

    pub fn chapters(mut self, chapters: Vec<(f32, SharedString)>) -> Self {
        self.chapters = chapters;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Treats `position_secs` as initial seed even when `on_seek` is attached.
    pub fn uncontrolled(mut self) -> Self {
        self.uncontrolled = true;
        self
    }

    pub fn size(mut self, size: ControlSize) -> Self {
        self.size = size;
        self
    }

    pub fn on_seek(
        mut self,
        handler: impl Fn(f32, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_seek = Some(Arc::new(handler));
        self
    }
}

impl Styled for MediaTimeline {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl Sizable for MediaTimeline {
    fn with_control_size(mut self, size: ControlSize) -> Self {
        self.size = size;
        self
    }
}

impl Disableable for MediaTimeline {
    fn with_disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

impl RenderOnce for MediaTimeline {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme().clone();
        let dur = self.duration_secs.max(0.1);
        let clamped_seed = self.position_secs.clamp(0.0, dur);
        let pos_ctrl = Controllable::prop_synced(
            slot_id(&self.id, "pos"),
            clamped_seed,
            self.uncontrolled,
            window,
            cx,
        );
        let pos = pos_ctrl.get().clamp(0.0, dur);
        let emit_seek = pos_ctrl.emitter(self.on_seek);
        let ratio = (pos / dur).clamp(0.0, 1.0);

        let hover_ratio_ent = window.use_keyed_state(
            slot_id(&self.id, "hover_ratio"),
            cx,
            |_, _| None::<f32>,
        );
        let hover_ratio = *hover_ratio_ent.read(cx);
        let last_width_ent =
            window.use_keyed_state(slot_id(&self.id, "track_w"), cx, |_, _| 240.0_f32);
        let track_origin_x_ent =
            window.use_keyed_state(slot_id(&self.id, "track_x"), cx, |_, _| 0.0_f32);

        let track_h = match self.size {
            ControlSize::Xs | ControlSize::Sm => px(4.0),
            ControlSize::Md => px(6.0),
            ControlSize::Lg => px(8.0),
        };
        let thumb_px = match self.size {
            ControlSize::Xs | ControlSize::Sm => px(10.0),
            ControlSize::Md => px(12.0),
            ControlSize::Lg => px(14.0),
        };

        let lw_w = last_width_ent.clone();
        let ox_w = track_origin_x_ent.clone();
        let measure_canvas = canvas(
            move |bounds: Bounds<Pixels>, _, app| {
                let w = f32::from(bounds.size.width).max(1.0);
                let ox = f32::from(bounds.origin.x);
                lw_w.update(app, |v, _| *v = w);
                ox_w.update(app, |v, _| *v = ox);
            },
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0();

        let mut bar = div()
            .relative()
            .w_full()
            .h(track_h)
            .rounded(theme.radius_full())
            .bg(theme.muted)
            .child(measure_canvas);

        for (start_s, end_s) in self.buffered_ranges {
            let s_r = (start_s / dur).clamp(0.0, 1.0);
            let e_r = (end_s / dur).clamp(s_r, 1.0);
            if e_r > s_r {
                bar = bar.child(
                    div()
                        .absolute()
                        .top_0()
                        .bottom_0()
                        .left(gpui::relative(s_r))
                        .w(gpui::relative(e_r - s_r))
                        .rounded(theme.radius_full())
                        .bg(theme.muted_foreground.opacity(0.32)),
                );
            }
        }

        bar = bar.child(
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .left_0()
                .w(gpui::relative(ratio))
                .rounded(theme.radius_full())
                .bg(theme.primary),
        );

        for (idx, (ch_secs, _label)) in self.chapters.iter().enumerate() {
            let ch_r = (*ch_secs / dur).clamp(0.0, 1.0);
            bar = bar.child(
                div()
                    .id(child_id(&self.id, "ch", idx))
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(gpui::relative(ch_r))
                    .w(px(2.0))
                    .bg(theme.background),
            );
        }

        let hover_marker = hover_ratio.map(|hr| {
            let hover_secs = hr * dur;
            let chap_label = self
                .chapters
                .iter()
                .rev()
                .find(|(s, _)| *s <= hover_secs)
                .map(|(_, l)| l.clone());
            let tip = match chap_label {
                Some(ch) => format!("{} · {}", format_media_timecode(hover_secs), ch),
                None => format_media_timecode(hover_secs),
            };
            div()
                .absolute()
                .bottom(px(18.0))
                .left(gpui::relative((hr - 0.08).clamp(0.0, 0.84)))
                .px_1p5()
                .py_0p5()
                .rounded(theme.radius_sm())
                .bg(theme.popover)
                .border_1()
                .border_color(theme.border)
                .elevation_sm()
                .text_xs()
                .font_family(theme.font_mono.clone())
                .text_color(theme.popover_foreground)
                .whitespace_nowrap()
                .child(tip)
        });

        let track_inner = div()
            .id(slot_id(&self.id, "hit"))
            .relative()
            .w_full()
            .h(px(20.0))
            .flex()
            .items_center()
            .disabled_style(self.disabled)
            .child(bar)
            .child(
                div()
                    .absolute()
                    .left(gpui::relative(ratio))
                    .ml(px(-f32::from(thumb_px) * 0.5))
                    .size(thumb_px)
                    .rounded(theme.radius_full())
                    .bg(theme.primary)
                    .border_2()
                    .border_color(theme.background)
                    .elevation_xs(),
            )
            .when_some(hover_marker, |d, m| d.child(m));

        let interactive = if self.disabled {
            track_inner.into_any_element()
        } else {
            let emit_click = emit_seek.clone();
            let emit_drag = emit_seek.clone();
            let ox_click = track_origin_x_ent;
            let lw_click = last_width_ent;
            let hr_move = hover_ratio_ent.clone();
            let hr_leave = hover_ratio_ent;
            let ox_hover = ox_click.clone();
            let lw_hover = lw_click.clone();

            let emit_start = emit_seek.clone();
            let ox_start = ox_click.clone();
            let lw_start = lw_click.clone();

            let clickable = track_inner
                .on_mouse_down(MouseButton::Left, move |ev, win, app| {
                    let ox = *ox_click.read(app);
                    let w = (*lw_click.read(app)).max(1.0);
                    let next_r = ((f32::from(ev.position.x) - ox) / w).clamp(0.0, 1.0);
                    emit_click(next_r * dur, win, app);
                })
                .on_mouse_move(move |ev: &MouseMoveEvent, _win, app| {
                    let ox = *ox_hover.read(app);
                    let w = (*lw_hover.read(app)).max(1.0);
                    let hr = ((f32::from(ev.position.x) - ox) / w).clamp(0.0, 1.0);
                    hr_move.update(app, |v, cx| {
                        *v = Some(hr);
                        cx.notify();
                    });
                })
                .on_hover(move |hovered, _win, app| {
                    if !hovered {
                        hr_leave.update(app, |v, cx| {
                            if v.is_some() {
                                *v = None;
                                cx.notify();
                            }
                        });
                    }
                });

            PointerDrag::new(slot_id(&self.id, "drag"), clickable)
                .axis(DragAxis::Horizontal)
                .on_drag_start(move |pos, win, app| {
                    let ox = *ox_start.read(app);
                    let w = (*lw_start.read(app)).max(1.0);
                    let rel = ((f32::from(pos.x) - ox) / w).clamp(0.0, 1.0);
                    emit_start(rel * dur, win, app);
                })
                .on_drag_move(move |frame, win, app| {
                    let w = f32::from(frame.element_bounds.size.width).max(1.0);
                    let rel = (f32::from(frame.position.x - frame.element_bounds.origin.x) / w)
                        .clamp(0.0, 1.0);
                    emit_drag(rel * dur, win, app);
                })
                .into_any_element()
        };

        let timeline_step = (dur * 0.05).max(1.0);
        let emit_inc = emit_seek.clone();
        let emit_dec = emit_seek.clone();
        let emit_set = emit_seek;
        let root = div()
            .id(self.id)
            .role(gpui::Role::Slider)
            .aria_label("Playback timeline")
            .aria_numeric_value(pos as f64)
            .aria_min_numeric_value(0.0)
            .aria_max_numeric_value(dur as f64)
            .aria_numeric_value_step(timeline_step as f64)
            .aria_orientation(gpui::Orientation::Horizontal)
            .when(!self.disabled, |d| {
                d.on_a11y_action(gpui::AccessibleAction::Increment, move |_, win, app| {
                    emit_inc((pos + timeline_step).clamp(0.0, dur), win, app);
                })
                .on_a11y_action(gpui::AccessibleAction::Decrement, move |_, win, app| {
                    emit_dec((pos - timeline_step).clamp(0.0, dur), win, app);
                })
                .on_a11y_action(gpui::AccessibleAction::SetValue, move |data, win, app| {
                    if let Some(accesskit::ActionData::NumericValue(v)) = data {
                        emit_set((*v as f32).clamp(0.0, dur), win, app);
                    }
                })
            })
            .w_full()
            .min_w_0()
            .flex()
            .flex_col()
            .child(interactive);

        refine_style(root, &self.style)
    }
}

/// Container for overlay media HUD controls that stays visible when hovered or `pinned`.
#[derive(IntoElement)]
pub struct AutoHideHud {
    id: ElementId,
    style: StyleRefinement,
    pinned: bool,
    children: Vec<AnyElement>,
}

impl AutoHideHud {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            style: StyleRefinement::default(),
            pinned: true,
            children: Vec::new(),
        }
    }

    /// Keeps HUD controls at full opacity even when the cursor leaves the overlay region.
    pub fn pinned(mut self, pinned: bool) -> Self {
        self.pinned = pinned;
        self
    }

    pub fn child(mut self, child: impl IntoElement) -> Self {
        self.children.push(child.into_any_element());
        self
    }

    pub fn children(mut self, children: impl IntoIterator<Item = impl IntoElement>) -> Self {
        self.children.extend(children.into_iter().map(IntoElement::into_any_element));
        self
    }
}

impl Styled for AutoHideHud {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl ParentElement for AutoHideHud {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for AutoHideHud {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme().clone();
        let hovered_state =
            window.use_keyed_state(slot_id(&self.id, "hud_hover"), cx, |_, _| false);
        let hovered = *hovered_state.read(cx);
        let visible = self.pinned || hovered;

        let el = div()
            .id(self.id)
            .w_full()
            .min_w_0()
            .rounded(theme.radius_md())
            .bg(theme.background.opacity(if visible { 0.86 } else { 0.24 }))
            .border_1()
            .border_color(theme.border.opacity(if visible { 0.9 } else { 0.25 }))
            .px_3()
            .py_2()
            .opacity(if visible { 1.0 } else { 0.32 })
            .on_hover(move |is_over, _win, app| {
                hovered_state.update(app, |v, cx| {
                    if *v != *is_over {
                        *v = *is_over;
                        cx.notify();
                    }
                });
            })
            .children(self.children);

        refine_style(el, &self.style)
    }
}

#[cfg(test)]
mod tests {
    use super::format_media_timecode;

    #[test]
    fn formats_mm_ss_and_hh_mm_ss_safely() {
        assert_eq!(format_media_timecode(0.0), "00:00");
        assert_eq!(format_media_timecode(-5.0), "00:00");
        assert_eq!(format_media_timecode(f32::NAN), "00:00");
        assert_eq!(format_media_timecode(125.4), "02:05");
        assert_eq!(format_media_timecode(3661.0), "01:01:01");
    }
}
