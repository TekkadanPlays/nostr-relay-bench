//! Touch long-press crosshair & slice scrubbing arena participant for `anthos-charts`.
//!
//! Claims [`gpui::LongPressEvent`] via `window.prevent_default()` so scrubbing across any
//! chart locks exclusive touch tracking (with detent haptics on index transitions) and never
//! collides with parent `DrawerGestureLayer` or `M3SwipePager`.

use anthos_core::{trigger_haptic, ActiveTheme, HapticKind};
use anthos_primitives::slot_id;
use gpui::{
    fill, point, px, size, AnyElement, App, Bounds, DispatchPhase, Element, ElementId, Entity,
    GlobalElementId, HitboxBehavior, InspectorElementId, IntoElement, LayoutId, LongPressEvent,
    Pixels, Point, TouchPhase, Window,
};
use std::f32::consts::{FRAC_PI_2, TAU};

#[derive(Clone)]
pub(crate) enum ScrubGeometry {
    HorizontalBuckets { count: usize, padded_ends: bool },
    VerticalBuckets { count: usize },
    PolarSlices { weights: Vec<f32>, total: f32 },
}

impl ScrubGeometry {
    fn index_at(&self, bounds: Bounds<Pixels>, pos: Point<Pixels>) -> Option<usize> {
        let w = f32::from(bounds.size.width);
        let h = f32::from(bounds.size.height);
        if w <= 2.0 || h <= 2.0 {
            return None;
        }
        match self {
            Self::HorizontalBuckets { count, padded_ends } => {
                let n = *count;
                if n == 0 {
                    return None;
                }
                let t = ((f32::from(pos.x) - f32::from(bounds.left())) / w).clamp(0.0, 0.9999);
                if *padded_ends && n > 1 {
                    Some((t * (n - 1) as f32).round().clamp(0.0, (n - 1) as f32) as usize)
                } else {
                    Some((t * n as f32).floor().clamp(0.0, (n - 1) as f32) as usize)
                }
            }
            Self::VerticalBuckets { count } => {
                let n = *count;
                if n == 0 {
                    return None;
                }
                let t = ((f32::from(pos.y) - f32::from(bounds.top())) / h).clamp(0.0, 0.9999);
                Some((t * n as f32).floor().clamp(0.0, (n - 1) as f32) as usize)
            }
            Self::PolarSlices { weights, total } => {
                if weights.is_empty() || *total <= 0.0001 {
                    return None;
                }
                let dx = f32::from(pos.x - bounds.center().x);
                let dy = f32::from(pos.y - bounds.center().y);
                let rel = (dy.atan2(dx) + FRAC_PI_2).rem_euclid(TAU);
                let mut acc = 0.0_f32;
                for (i, w_val) in weights.iter().enumerate() {
                    let span = (*w_val / *total) * TAU;
                    if rel >= acc && rel < acc + span {
                        return Some(i);
                    }
                    acc += span;
                }
                Some(weights.len() - 1)
            }
        }
    }
}

pub(crate) struct ChartTouchScrub {
    id: ElementId,
    hover_state: Entity<Option<usize>>,
    geometry: ScrubGeometry,
    draw_crosshair: bool,
    child: AnyElement,
}

impl ChartTouchScrub {
    pub fn new(
        id: impl Into<ElementId>,
        hover_state: Entity<Option<usize>>,
        geometry: ScrubGeometry,
        draw_crosshair: bool,
        child: impl IntoElement,
    ) -> Self {
        Self {
            id: slot_id(&id.into(), "touch_scrub"),
            hover_state,
            geometry,
            draw_crosshair,
            child: child.into_any_element(),
        }
    }
}

impl Element for ChartTouchScrub {
    type RequestLayoutState = Entity<bool>;
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let active = window.use_keyed_state(self.id.clone(), cx, |_, _| false);
        (self.child.request_layout(window, cx), active)
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _req: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let _ = window.insert_hitbox(bounds, HitboxBehavior::Normal);
        self.child.prepaint(window, cx);
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        active_ent: &mut Self::RequestLayoutState,
        _prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.child.paint(window, cx);

        let is_active = *active_ent.read(cx);
        if is_active && self.draw_crosshair {
            if let Some(ci) = *self.hover_state.read(cx) {
                if let ScrubGeometry::HorizontalBuckets { count, padded_ends } = &self.geometry {
                    let n = *count;
                    if n > 0 {
                        let w = f32::from(bounds.size.width);
                        let x_px = if *padded_ends && n > 1 {
                            let pad = 8.0_f32;
                            let uw = (w - pad * 2.0).max(1.0);
                            pad + uw * (ci as f32 / (n - 1) as f32)
                        } else {
                            w * ((ci as f32 + 0.5) / n as f32)
                        };
                        let guide_col = cx.theme().primary.opacity(0.55);
                        window.paint_quad(fill(
                            Bounds::new(
                                point(bounds.left() + px(x_px - 0.5), bounds.top()),
                                size(px(1.5), bounds.size.height),
                            ),
                            guide_col,
                        ));
                    }
                }
            }
        }

        let geom = self.geometry.clone();
        let hov = self.hover_state.clone();
        let active = active_ent.clone();
        window.on_mouse_event(move |event: &LongPressEvent, phase, window, cx| match event.phase {
            TouchPhase::Started
                if phase == DispatchPhase::Bubble
                    && !window.default_prevented()
                    && bounds.contains(&event.start_position) =>
            {
                window.prevent_default();
                active.update(cx, |a, _| *a = true);
                let next = geom.index_at(bounds, event.position);
                hov.update(cx, |cur, cx| {
                    *cur = next;
                    cx.notify();
                });
                trigger_haptic(HapticKind::LongPress, cx);
                window.refresh();
                cx.stop_propagation();
            }
            TouchPhase::Moved if phase == DispatchPhase::Capture && *active.read(cx) => {
                let next = geom.index_at(bounds, event.position);
                let mut changed = false;
                hov.update(cx, |cur, cx| {
                    if *cur != next {
                        *cur = next;
                        changed = true;
                        cx.notify();
                    }
                });
                if changed {
                    trigger_haptic(HapticKind::SelectionChanged, cx);
                }
                window.refresh();
                cx.stop_propagation();
            }
            TouchPhase::Ended | TouchPhase::Cancelled
                if phase == DispatchPhase::Capture && *active.read(cx) =>
            {
                active.update(cx, |a, _| *a = false);
                hov.update(cx, |cur, cx| {
                    *cur = None;
                    cx.notify();
                });
                window.refresh();
                cx.stop_propagation();
            }
            _ => {}
        });
    }
}
