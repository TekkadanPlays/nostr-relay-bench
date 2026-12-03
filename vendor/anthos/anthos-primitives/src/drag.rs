//! W3C `setPointerCapture`-style pointer drag primitive (`PointerDrag`).
//!
//! Captures `MouseDownEvent` inside the element's hitbox and tracks `MouseMoveEvent`
//! and `MouseUpEvent` across the entire window until release, even when the cursor
//! moves rapidly outside the narrow handle or track bounds.

use std::sync::Arc;

use anthos_core::{trigger_haptic, HapticKind};
use gpui::{
    App, Bounds, CursorStyle, DispatchPhase, Element, ElementId, Entity, GlobalElementId, Hitbox,
    HitboxBehavior, InspectorElementId, IntoElement, LayoutId, LongPressEvent, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, TouchDragEvent, TouchPhase,
    Window,
};

use crate::id::slot_id;

/// Controls how [`PointerDrag`] activates on touchscreens (`TouchGestureRecognizer`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum TouchDragActivation {
    /// Claim `TouchDragEvent` immediately on finger-down (sliders, splitters, scrims).
    #[default]
    Immediate,
    /// Wait for `LongPressEvent` (`~450ms`) so vertical scrolling isn't blocked (reorderable rows).
    LongPress,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum DragAxis {
    #[default]
    Horizontal,
    Vertical,
    Both,
}

#[derive(Clone, Copy, Debug)]
pub struct DragFrame {
    /// Current pointer position in window coordinates.
    pub position: Point<Pixels>,
    /// Pointer position when the drag began.
    pub start_position: Point<Pixels>,
    /// Incremental delta since the previous `MouseMoveEvent`.
    pub delta: Point<Pixels>,
    /// Bounds of this drag element on the current frame.
    pub element_bounds: Bounds<Pixels>,
}

#[doc(hidden)]
#[derive(Clone, Copy)]
pub struct DragSession {
    active: bool,
    start: Point<Pixels>,
    last: Point<Pixels>,
}

/// Headless pointer-capturing wrapper around any visual child element.
pub struct PointerDrag {
    id: ElementId,
    axis: DragAxis,
    touch_activation: TouchDragActivation,
    disabled: bool,
    cursor: Option<CursorStyle>,
    active_cursor: Option<CursorStyle>,
    child: gpui::AnyElement,
    on_drag_start: Option<Arc<dyn Fn(Point<Pixels>, &mut Window, &mut App) + 'static>>,
    on_drag_move: Option<Arc<dyn Fn(DragFrame, &mut Window, &mut App) + 'static>>,
    on_drag_end: Option<Arc<dyn Fn(&mut Window, &mut App) + 'static>>,
}

pub struct PointerDragPrepaintState {
    hitbox: Hitbox,
}

impl PointerDrag {
    pub fn new(id: impl Into<ElementId>, child: impl IntoElement) -> Self {
        Self {
            id: id.into(),
            axis: DragAxis::Horizontal,
            touch_activation: TouchDragActivation::Immediate,
            disabled: false,
            cursor: None,
            active_cursor: None,
            child: child.into_any_element(),
            on_drag_start: None,
            on_drag_move: None,
            on_drag_end: None,
        }
    }

    pub fn axis(mut self, axis: DragAxis) -> Self {
        self.axis = axis;
        self
    }

    pub fn touch_activation(mut self, activation: TouchDragActivation) -> Self {
        self.touch_activation = activation;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn cursor(mut self, cursor: CursorStyle) -> Self {
        self.cursor = Some(cursor);
        self
    }

    pub fn active_cursor(mut self, cursor: CursorStyle) -> Self {
        self.active_cursor = Some(cursor);
        self
    }

    pub fn on_drag_start(
        mut self,
        handler: impl Fn(Point<Pixels>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_drag_start = Some(Arc::new(handler));
        self
    }

    pub fn on_drag_move(
        mut self,
        handler: impl Fn(DragFrame, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_drag_move = Some(Arc::new(handler));
        self
    }

    pub fn on_drag_end(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_drag_end = Some(Arc::new(handler));
        self
    }

    fn resolved_cursor(&self) -> CursorStyle {
        if self.disabled {
            return CursorStyle::OperationNotAllowed;
        }
        if let Some(c) = self.cursor {
            return c;
        }
        match self.axis {
            DragAxis::Horizontal => CursorStyle::ResizeLeftRight,
            DragAxis::Vertical => CursorStyle::ResizeUpDown,
            DragAxis::Both => CursorStyle::PointingHand,
        }
    }
}

impl Element for PointerDrag {
    type RequestLayoutState = Entity<DragSession>;
    type PrepaintState = PointerDragPrepaintState;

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
        let session = window.use_keyed_state(
            slot_id(&self.id, "pointer_drag"),
            cx,
            |_, _| DragSession {
                active: false,
                start: Point::default(),
                last: Point::default(),
            },
        );
        let child_layout_id = self.child.request_layout(window, cx);
        (child_layout_id, session)
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        // Expand interactive hit target to at least 10px along the drag axis so thin
        // 1px/2px splitters are effortless to grab, matching web CSS ::after hit areas.
        let mut hit_bounds = bounds;
        let min_hit = gpui::px(if window.last_input_was_touch() { 20.0 } else { 10.0 });
        match self.axis {
            DragAxis::Horizontal if hit_bounds.size.width < min_hit => {
                let pad = (min_hit - hit_bounds.size.width) * 0.5;
                hit_bounds.origin.x -= pad;
                hit_bounds.size.width = min_hit;
            }
            DragAxis::Vertical if hit_bounds.size.height < min_hit => {
                let pad = (min_hit - hit_bounds.size.height) * 0.5;
                hit_bounds.origin.y -= pad;
                hit_bounds.size.height = min_hit;
            }
            _ => {}
        }
        self.child.prepaint(window, cx);
        let hitbox = window.insert_hitbox(hit_bounds, HitboxBehavior::Normal);
        PointerDragPrepaintState { hitbox }
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        session_state: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.child.paint(window, cx);

        let hover_cursor = self.resolved_cursor();
        window.set_cursor_style(hover_cursor, &prepaint.hitbox);

        let is_active = session_state.read(cx).active;
        if is_active {
            let drag_cursor = self.active_cursor.unwrap_or(hover_cursor);
            window.set_window_cursor_style(drag_cursor);
        }

        if self.disabled {
            return;
        }

        let hitbox = prepaint.hitbox.clone();
        let state_down = session_state.clone();
        let on_start = self.on_drag_start.clone();
        window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
            if phase == DispatchPhase::Bubble
                && event.button == MouseButton::Left
                && hitbox.is_hovered(window)
            {
                window.capture_pointer(hitbox.id);
                window.prevent_default();
                state_down.update(cx, |s, cx| {
                    s.active = true;
                    s.start = event.position;
                    s.last = event.position;
                    cx.notify();
                });
                if let Some(cb) = on_start.as_ref() {
                    cb(event.position, window, cx);
                }
                window.refresh();
                cx.stop_propagation();
            }
        });

        let state_move = session_state.clone();
        let on_move = self.on_drag_move.clone();
        window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
            if phase != DispatchPhase::Capture || !state_move.read(cx).active {
                return;
            }
            if !event.dragging() {
                state_move.update(cx, |s, cx| {
                    s.active = false;
                    cx.notify();
                });
                window.release_pointer();
                return;
            }
            let frame = state_move.update(cx, |s, _| {
                let delta = event.position - s.last;
                s.last = event.position;
                DragFrame {
                    position: event.position,
                    start_position: s.start,
                    delta,
                    element_bounds: bounds,
                }
            });
            if let Some(cb) = on_move.as_ref() {
                cb(frame, window, cx);
            }
            window.refresh();
            cx.stop_propagation();
        });

        let state_up = session_state.clone();
        let on_end = self.on_drag_end.clone();
        window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
            if phase == DispatchPhase::Capture
                && event.button == MouseButton::Left
                && state_up.read(cx).active
            {
                state_up.update(cx, |s, cx| {
                    s.active = false;
                    cx.notify();
                });
                window.release_pointer();
                if let Some(cb) = on_end.as_ref() {
                    cb(window, cx);
                }
                window.refresh();
            }
        });

        let touch_bounds = prepaint.hitbox.bounds;
        let state_touch = session_state.clone();
        let on_touch_start = self.on_drag_start.clone();
        let on_touch_move = self.on_drag_move.clone();
        let on_touch_end = self.on_drag_end.clone();
        match self.touch_activation {
            TouchDragActivation::Immediate => {
                window.on_mouse_event(move |event: &TouchDragEvent, phase, window, cx| {
                    match event.phase {
                        TouchPhase::Started
                            if phase == DispatchPhase::Bubble
                                && !window.default_prevented()
                                && touch_bounds.contains(&event.start_position) =>
                        {
                            window.prevent_default();
                            state_touch.update(cx, |s, cx| {
                                s.active = true;
                                s.start = event.start_position;
                                s.last = event.position;
                                cx.notify();
                            });
                            if let Some(ref cb) = on_touch_start {
                                cb(event.start_position, window, cx);
                            }
                            window.refresh();
                            cx.stop_propagation();
                        }
                        TouchPhase::Moved
                            if phase == DispatchPhase::Capture && state_touch.read(cx).active =>
                        {
                            let frame = state_touch.update(cx, |s, _| {
                                let delta = event.position - s.last;
                                s.last = event.position;
                                DragFrame {
                                    position: event.position,
                                    start_position: s.start,
                                    delta,
                                    element_bounds: bounds,
                                }
                            });
                            if let Some(ref cb) = on_touch_move {
                                cb(frame, window, cx);
                            }
                            window.refresh();
                            cx.stop_propagation();
                        }
                        TouchPhase::Ended | TouchPhase::Cancelled
                            if phase == DispatchPhase::Capture && state_touch.read(cx).active =>
                        {
                            state_touch.update(cx, |s, cx| {
                                s.active = false;
                                cx.notify();
                            });
                            if let Some(ref cb) = on_touch_end {
                                cb(window, cx);
                            }
                            window.refresh();
                            cx.stop_propagation();
                        }
                        _ => {}
                    }
                });
            }
            TouchDragActivation::LongPress => {
                window.on_mouse_event(move |event: &LongPressEvent, phase, window, cx| {
                    match event.phase {
                        TouchPhase::Started
                            if phase == DispatchPhase::Bubble
                                && !window.default_prevented()
                                && touch_bounds.contains(&event.start_position) =>
                        {
                            window.prevent_default();
                            trigger_haptic(HapticKind::LongPress, cx);
                            state_touch.update(cx, |s, cx| {
                                s.active = true;
                                s.start = event.start_position;
                                s.last = event.position;
                                cx.notify();
                            });
                            if let Some(ref cb) = on_touch_start {
                                cb(event.start_position, window, cx);
                            }
                            window.refresh();
                            cx.stop_propagation();
                        }
                        TouchPhase::Moved
                            if phase == DispatchPhase::Capture && state_touch.read(cx).active =>
                        {
                            let frame = state_touch.update(cx, |s, _| {
                                let delta = event.position - s.last;
                                s.last = event.position;
                                DragFrame {
                                    position: event.position,
                                    start_position: s.start,
                                    delta,
                                    element_bounds: bounds,
                                }
                            });
                            if let Some(ref cb) = on_touch_move {
                                cb(frame, window, cx);
                            }
                            window.refresh();
                            cx.stop_propagation();
                        }
                        TouchPhase::Ended | TouchPhase::Cancelled
                            if phase == DispatchPhase::Capture && state_touch.read(cx).active =>
                        {
                            state_touch.update(cx, |s, cx| {
                                s.active = false;
                                cx.notify();
                            });
                            if let Some(ref cb) = on_touch_end {
                                cb(window, cx);
                            }
                            window.refresh();
                            cx.stop_propagation();
                        }
                        _ => {}
                    }
                });
            }
        }
    }
}
