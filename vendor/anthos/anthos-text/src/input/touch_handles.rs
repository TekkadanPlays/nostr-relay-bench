//! Mobile touch selection handles, long-press word selection, and floating ActionMode
//! synchronization for `anthos_text::InputState`.

use anthos_core::{request_selection_menu, trigger_haptic, ActiveTheme, HapticKind};
use gpui::{
    fill, point, px, size, App, Bounds, Corners, DispatchPhase, Entity, LongPressEvent, Pixels,
    Point, TouchDragEvent, TouchPhase, Window,
};

use super::state::{InputState, TouchHandleDrag};

fn hit_around(center: Point<Pixels>, radius_px: f32) -> Bounds<Pixels> {
    let r = px(radius_px);
    Bounds::new(
        point(center.x - r, center.y - r),
        size(r * 2.0, r * 2.0),
    )
}

pub(super) fn paint_and_bind_touch_text(
    input_ent: &Entity<InputState>,
    bounds: Bounds<Pixels>,
    handles: Option<(Point<Pixels>, Point<Pixels>)>,
    window: &mut Window,
    cx: &mut App,
) {
    let primary = cx.theme().primary;
    if let Some((start_pt, end_pt)) = handles {
        let r = px(4.5);
        for pt in [start_pt, end_pt] {
            let knob = Bounds::new(point(pt.x - r, pt.y), size(r * 2.0, r * 2.0));
            window.paint_quad(fill(knob, primary).corner_radii(Corners::all(r)));
        }
    }

    // Long-press anywhere in the text input: claim exclusive gesture, select word, open ActionMode.
    let lp_ent = input_ent.clone();
    window.on_mouse_event(move |event: &LongPressEvent, phase, window, cx| match event.phase {
        TouchPhase::Started
            if phase == DispatchPhase::Bubble
                && !window.default_prevented()
                && bounds.contains(&event.start_position) =>
        {
            let disabled = lp_ent.read(cx).disabled;
            if disabled {
                return;
            }
            window.prevent_default();
            lp_ent.update(cx, |s, cx| {
                window.focus(&s.focus_handle, cx);
                s.touch_long_pressing = true;
                let idx = s.index_for_mouse_position(event.position);
                s.select_word_at(idx, cx);
            });
            trigger_haptic(HapticKind::LongPress, cx);
            request_selection_menu(f32::from(event.position.x), f32::from(event.position.y), cx);
            window.refresh();
            cx.stop_propagation();
        }
        TouchPhase::Moved
            if phase == DispatchPhase::Capture && lp_ent.read(cx).touch_long_pressing =>
        {
            let changed = lp_ent.update(cx, |s, cx| {
                let idx = s.index_for_mouse_position(event.position);
                let prev = s.selected_range.clone();
                if let Some(anchor) = s.selection_anchor_word.clone() {
                    let word = s.word_range_at(idx);
                    if idx < anchor.start {
                        s.selected_range = word.start..anchor.end;
                        s.selection_reversed = true;
                    } else {
                        s.selected_range = anchor.start..word.end;
                        s.selection_reversed = false;
                    }
                    cx.notify();
                } else {
                    s.select_to(idx, cx);
                }
                s.selected_range != prev
            });
            if changed {
                trigger_haptic(HapticKind::SelectionChanged, cx);
            }
            window.refresh();
            cx.stop_propagation();
        }
        TouchPhase::Ended | TouchPhase::Cancelled
            if phase == DispatchPhase::Capture && lp_ent.read(cx).touch_long_pressing =>
        {
            lp_ent.update(cx, |s, cx| {
                s.touch_long_pressing = false;
                cx.notify();
            });
            request_selection_menu(f32::from(event.position.x), f32::from(event.position.y), cx);
            window.refresh();
            cx.stop_propagation();
        }
        _ => {}
    });

    // Direct TouchDragEvent on visible teardrop selection handles.
    let drag_ent = input_ent.clone();
    window.on_mouse_event(move |event: &TouchDragEvent, phase, window, cx| {
        if let Some((start_pt, end_pt)) = handles {
            if event.phase == TouchPhase::Started
                && phase == DispatchPhase::Bubble
                && !window.default_prevented()
            {
                let hit_start = hit_around(start_pt, 18.0).contains(&event.start_position);
                let hit_end = hit_around(end_pt, 18.0).contains(&event.start_position);
                if hit_start || hit_end {
                    window.prevent_default();
                    drag_ent.update(cx, |s, _| {
                        if hit_end && !hit_start {
                            s.touch_handle_drag = TouchHandleDrag::End;
                            s.touch_handle_anchor = s.selected_range.start;
                        } else {
                            s.touch_handle_drag = TouchHandleDrag::Start;
                            s.touch_handle_anchor = s.selected_range.end;
                        }
                    });
                    trigger_haptic(HapticKind::Tick, cx);
                    window.refresh();
                    cx.stop_propagation();
                    return;
                }
            }
        }

        let active_kind = drag_ent.read(cx).touch_handle_drag;
        if phase == DispatchPhase::Capture && active_kind != TouchHandleDrag::None {
            match event.phase {
                TouchPhase::Moved => {
                    let changed = drag_ent.update(cx, |s, cx| {
                        let prev = s.selected_range.clone();
                        let idx = s.index_for_mouse_position(event.position);
                        let anchor = s.touch_handle_anchor.min(s.content.len());
                        if idx < anchor {
                            s.selected_range = idx..anchor;
                            s.selection_reversed = true;
                        } else {
                            s.selected_range = anchor..idx;
                            s.selection_reversed = false;
                        }
                        s.pause_blinking(cx);
                        cx.notify();
                        s.selected_range != prev
                    });
                    if changed {
                        trigger_haptic(HapticKind::SelectionChanged, cx);
                    }
                    window.refresh();
                    cx.stop_propagation();
                }
                TouchPhase::Ended | TouchPhase::Cancelled => {
                    drag_ent.update(cx, |s, cx| {
                        s.touch_handle_drag = TouchHandleDrag::None;
                        cx.notify();
                    });
                    request_selection_menu(
                        f32::from(event.position.x),
                        f32::from(event.position.y),
                        cx,
                    );
                    window.refresh();
                    cx.stop_propagation();
                }
                _ => {}
            }
        }
    });
}
