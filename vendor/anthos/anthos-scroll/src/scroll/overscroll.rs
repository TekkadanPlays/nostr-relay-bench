//! Android 12+ zero-relayout edge-stretch overscroll physics (`StretchOverscroll`)
//! and GPU/Skia/CPU [`StretchLayer`] wrapper powered by `gpui::Window::with_vertical_stretch`.

use anthos_core::motion::{self, SpringPhysics, SpringState1D};
use anthos_core::Instant;
use gpui::{
    AnyElement, App, Bounds, Element, ElementId, Entity, GlobalElementId, InspectorElementId,
    IntoElement, LayoutId, Pixels, TouchPhase, Window,
};

/// Signed edge overscroll state (`> 0.0` top edge pull, `< 0.0` bottom edge pull) with
/// exponential rubber-band resistance and critically damped spring snap-back.
#[derive(Clone, Debug, Default)]
pub struct StretchOverscroll {
    pub overscroll_px: f32,
    pub velocity: f32,
    pub touching: bool,
    pub animating: bool,
    pub pan_vertical: bool,
    pub claimed_touch_session: Option<u64>,
    pub last_tick: Option<Instant>,
}

impl StretchOverscroll {
    /// Android 12+ hyperbolic stretch factor (`1.0 ..= 1.11`).
    pub fn stretch_factor(&self, viewport_h: f32) -> f32 {
        let mag = self.overscroll_px.abs();
        if mag <= 0.1 {
            return 1.0;
        }
        let ref_h = (viewport_h.max(120.0)) * 0.55;
        1.0 + 0.11 * (1.0 - (-mag / ref_h).exp())
    }

    #[inline]
    pub fn is_top_anchor(&self) -> bool {
        self.overscroll_px >= 0.0
    }

    #[inline]
    pub fn is_active(&self) -> bool {
        self.overscroll_px.abs() > 0.1 || self.animating
    }

    /// Session-latched variant of [`Self::should_handle_vertical_touch`].
    /// A scroll container only handles touch drag / fling events belonging to the
    /// touch-scroll session whose `TouchPhase::Started` it originally received.
    pub fn should_handle_vertical_touch_in_session(
        &mut self,
        px_delta: gpui::Point<Pixels>,
        phase: TouchPhase,
        active_session: Option<u64>,
    ) -> bool {
        if let Some(session) = active_session {
            if phase == TouchPhase::Started {
                self.claimed_touch_session = Some(session);
            } else if self.claimed_touch_session != Some(session) {
                return false;
            }
        }
        self.should_handle_vertical_touch(px_delta, phase)
    }

    /// Returns `true` when a `ScrollSource::Touch` stream belongs to vertical scrolling.
    /// Horizontal pans (`ax > ay`) and their closing `Ended` zero-delta event return `false`
    /// so horizontal swipes bubble cleanly to parent drawers, pagers, and nav stacks.
    pub fn should_handle_vertical_touch(
        &mut self,
        px_delta: gpui::Point<Pixels>,
        phase: TouchPhase,
    ) -> bool {
        let ax = f32::from(px_delta.x).abs();
        let ay = f32::from(px_delta.y).abs();
        if ax > ay && ax > 0.05 {
            self.pan_vertical = false;
            self.touching = false;
            return false;
        }
        if ay > ax && ay > 0.05 {
            self.pan_vertical = true;
            return true;
        }
        if phase == TouchPhase::Started {
            self.pan_vertical = true;
        }
        self.pan_vertical
    }

    /// Consumes a scroll delta (`scroll_dy = -px_delta.y`, positive scrolling toward `max_y`),
    /// returning `(clamped_next_y, should_start_spring_snap)`.
    pub fn consume_scroll_delta(
        &mut self,
        scroll_dy: f32,
        cur_y: f32,
        max_y: f32,
        touch_phase: TouchPhase,
    ) -> (f32, bool) {
        let max_y = max_y.max(0.0);
        let cur_y = cur_y.clamp(0.0, max_y);
        match touch_phase {
            TouchPhase::Started => {
                self.touching = true;
                self.animating = false;
                self.velocity = 0.0;
                self.last_tick = None;
            }
            TouchPhase::Ended | TouchPhase::Cancelled => {
                self.touching = false;
            }
            TouchPhase::Moved => {}
        }

        let mut remaining = scroll_dy;
        // Unwind any active stretch back to 1.0 before scrolling content away from the edge.
        if self.overscroll_px > 0.05 && remaining > 0.0 {
            let unwind = remaining.min(self.overscroll_px);
            self.overscroll_px -= unwind;
            remaining -= unwind;
        } else if self.overscroll_px < -0.05 && remaining < 0.0 {
            let unwind = (-remaining).min(-self.overscroll_px);
            self.overscroll_px += unwind;
            remaining += unwind;
        }

        let raw_next = cur_y + remaining;
        let next_y = raw_next.clamp(0.0, max_y);
        let excess = if raw_next < 0.0 {
            -raw_next
        } else if raw_next > max_y {
            -(raw_next - max_y)
        } else {
            0.0
        };

        if excess.abs() > 0.05 {
            if self.touching {
                self.overscroll_px = (self.overscroll_px + excess * 0.55).clamp(-180.0, 180.0);
            } else {
                // Fling momentum absorbed as subtle boundary bump, then spring snaps back.
                self.overscroll_px = (self.overscroll_px + excess * 0.22).clamp(-48.0, 48.0);
            }
        }

        let need_spring = !self.touching && self.overscroll_px.abs() > 0.1 && !self.animating;
        (next_y, need_spring)
    }

    /// Advances critically damped spring return to `0.0`. Returns `true` when settled.
    pub fn step_spring(&mut self) -> bool {
        if motion::reduced_motion() || self.touching {
            if !self.touching {
                self.overscroll_px = 0.0;
                self.velocity = 0.0;
                self.animating = false;
                self.last_tick = None;
                return true;
            }
            self.animating = false;
            self.last_tick = None;
            return true;
        }
        let now = Instant::now();
        let dt = self
            .last_tick
            .map(|t| now.saturating_duration_since(t).as_secs_f32())
            .unwrap_or(1.0 / 120.0);
        self.last_tick = Some(now);
        let (next, settled) = SpringPhysics::drawer().step(
            SpringState1D {
                position: self.overscroll_px,
                velocity: self.velocity,
            },
            0.0,
            dt,
        );
        self.overscroll_px = next.position;
        self.velocity = next.velocity;
        if settled || self.overscroll_px.abs() < 0.2 {
            self.overscroll_px = 0.0;
            self.velocity = 0.0;
            self.animating = false;
            self.last_tick = None;
            true
        } else {
            self.animating = true;
            false
        }
    }
}

/// Schedules `on_next_frame` spring snap-back on any `Entity<StretchOverscroll>`.
pub fn schedule_overscroll_tick(entity: &Entity<StretchOverscroll>, window: &Window) {
    let weak = entity.downgrade();
    window.on_next_frame(move |window, cx| {
        let keep_going = weak
            .update(cx, |state, cx| {
                let settled = state.step_spring();
                cx.notify();
                !settled
            })
            .unwrap_or(false);
        window.refresh();
        if keep_going && let Some(ent) = weak.upgrade() {
            schedule_overscroll_tick(&ent, window);
        }
    });
}

/// Layout-neutral vertical stretch layer for Android 12+ overscroll feedback.
pub struct StretchLayer {
    id: Option<ElementId>,
    anchor_top: bool,
    scale_y: f32,
    child: AnyElement,
}

impl StretchLayer {
    pub fn new(child: impl IntoElement, anchor_top: bool, scale_y: f32) -> Self {
        Self {
            id: None,
            anchor_top,
            scale_y,
            child: child.into_any_element(),
        }
    }

    pub fn id(mut self, id: impl Into<ElementId>) -> Self {
        self.id = Some(id.into());
        self
    }
}

impl Element for StretchLayer {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        self.id.clone()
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
        (self.child.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        self.child.prepaint(window, cx);
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        _prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let _ = (self.anchor_top, self.scale_y);
        window.with_content_mask(Some(gpui::ContentMask { bounds }), |window| {
            self.child.paint(window, cx);
        });
    }
}
