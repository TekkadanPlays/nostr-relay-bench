mod element;

use std::sync::Arc;
use anthos_core::{refine_style, ControlSize, Disableable, Sizable};
use anthos_primitives::{slot_id, Controllable};
use gpui::{
    div, prelude::*, px, AccessibleAction, App, ElementId, Entity, FocusHandle, Hitbox, Hsla,
    IntoElement, Orientation, Pixels, RenderOnce, Role, SharedString, StyleRefinement, Styled,
    Window,
};

/// High-precision native GPU Slider implementing W3C `setPointerCapture` semantics.
///
/// Unlike naive `div().on_mouse_move(...)` listeners (which drop drags the instant the
/// pointer drifts 1px outside the thin track hitbox) or zero-sized unstyled `canvas`
/// probes, `Slider` implements `gpui::Element` directly:
/// - Receives exact Taffy `Bounds<Pixels>` every frame in `prepaint` and `paint`.
/// - Persists active drag state across frames via `window.use_keyed_state`.
/// - Captures `MouseMoveEvent` in `DispatchPhase::Capture` across the entire window
///   until `MouseUpEvent`, allowing effortless scrubbing even when the cursor drifts
///   hundreds of pixels vertically or horizontally off the track.
#[derive(IntoElement)]
pub struct Slider {
    pub(super) id: ElementId,
    pub(super) style: StyleRefinement,
    pub(super) aria_label: Option<SharedString>,
    pub(super) value: f32,
    pub(super) min: f32,
    pub(super) max: f32,
    pub(super) step: f32,
    pub(super) disabled: bool,
    pub(super) uncontrolled: bool,
    pub(super) scale: f32,
    pub(super) custom_height: Option<Pixels>,
    pub(super) accent_color: Option<Hsla>,
    pub(super) track_color: Option<Hsla>,
    pub(super) thumb_fill: Option<Hsla>,
    pub(super) on_change: Option<Arc<dyn Fn(f32, &mut Window, &mut App) + 'static>>,
    pub(super) caller: &'static core::panic::Location<'static>,
}

pub struct SliderLayoutState {
    pub(super) val_ctrl: Controllable<f32>,
    pub(super) drag_state: Entity<bool>,
    pub(super) touch_x: Entity<f32>,
    pub(super) focus: FocusHandle,
}

pub struct SliderPrepaintState {
    pub(super) hitbox: Hitbox,
}

impl Slider {
    #[track_caller]
    pub fn new(id: impl Into<ElementId>, value: f32) -> Self {
        Self {
            id: id.into(),
            style: StyleRefinement::default(),
            aria_label: None,
            value,
            min: 0.0,
            max: 100.0,
            step: 0.0,
            disabled: false,
            uncontrolled: false,
            scale: 1.0,
            custom_height: None,
            accent_color: None,
            track_color: None,
            thumb_fill: None,
            on_change: None,
            caller: core::panic::Location::caller(),
        }
    }

    pub fn min(mut self, min: f32) -> Self {
        self.min = min;
        self
    }

    pub fn max(mut self, max: f32) -> Self {
        self.max = max;
        self
    }

    pub fn step(mut self, step: f32) -> Self {
        self.step = step.max(0.0);
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Keep slider state internally managed even when `on_change` is attached.
    pub fn uncontrolled(mut self) -> Self {
        self.uncontrolled = true;
        self
    }

    /// Proportional visual zoom multiplier (e.g. `vp.zoom` when embedded inside a `FlowCanvas` node).
    pub fn scale(mut self, scale: f32) -> Self {
        self.scale = scale.clamp(0.15, 4.0);
        self
    }

    /// Optional explicit element height (scales proportionally if `.scale(...)` is also set).
    pub fn height(mut self, height: Pixels) -> Self {
        self.custom_height = Some(height);
        self
    }

    /// Override active range fill, thumb border, and focus halo tint.
    pub fn accent_color(mut self, color: impl Into<Hsla>) -> Self {
        self.accent_color = Some(color.into());
        self
    }

    /// Override background pill track fill.
    pub fn track_color(mut self, color: impl Into<Hsla>) -> Self {
        self.track_color = Some(color.into());
        self
    }

    /// Override circular thumb interior fill.
    pub fn thumb_fill(mut self, color: impl Into<Hsla>) -> Self {
        self.thumb_fill = Some(color.into());
        self
    }

    pub fn on_change(mut self, handler: impl Fn(f32, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Arc::new(handler));
        self
    }

    pub fn aria_label(mut self, label: impl Into<SharedString>) -> Self {
        self.aria_label = Some(label.into());
        self
    }
}

impl Styled for Slider {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl Sizable for Slider {
    fn with_control_size(mut self, size: ControlSize) -> Self {
        self.scale = match size {
            ControlSize::Xs => 0.78,
            ControlSize::Sm => 0.88,
            ControlSize::Md => 1.0,
            ControlSize::Lg => 1.18,
        };
        self
    }
}

impl Disableable for Slider {
    fn with_disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

impl RenderOnce for Slider {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let val_ctrl = Controllable::prop_synced(
            slot_id(&self.id, "val"),
            self.value,
            self.uncontrolled,
            window,
            cx,
        );
        let val = val_ctrl.get().clamp(self.min, self.max);
        let min = self.min;
        let max = self.max;
        let step = self.step;
        let disabled = self.disabled;
        let key_step = if step > 0.0 {
            step
        } else {
            ((max - min) * 0.05).max(0.05)
        };
        let aria_lbl = self
            .aria_label
            .clone()
            .unwrap_or_else(|| SharedString::new_static("Slider"));

        let emit_inc = val_ctrl.emitter(self.on_change.clone());
        let emit_dec = val_ctrl.emitter(self.on_change.clone());
        let emit_set = val_ctrl.emitter(self.on_change.clone());
        let style = self.style.clone();

        let wrapper = div()
            .id(self.id.clone())
            .role(Role::Slider)
            .aria_label(aria_lbl)
            .aria_numeric_value(val as f64)
            .aria_min_numeric_value(min as f64)
            .aria_max_numeric_value(max as f64)
            .when(step > 0.0, |d| d.aria_numeric_value_step(step as f64))
            .aria_orientation(Orientation::Horizontal)
            .when(!disabled, |d| {
                d.on_a11y_action(AccessibleAction::Increment, move |_, win, app| {
                    let mut next = (val + key_step).clamp(min, max);
                    if step > 0.0 {
                        next = (((next - min) / step).round() * step + min).clamp(min, max);
                    }
                    emit_inc(next, win, app);
                })
                .on_a11y_action(AccessibleAction::Decrement, move |_, win, app| {
                    let mut next = (val - key_step).clamp(min, max);
                    if step > 0.0 {
                        next = (((next - min) / step).round() * step + min).clamp(min, max);
                    }
                    emit_dec(next, win, app);
                })
                .on_a11y_action(AccessibleAction::SetValue, move |data, win, app| {
                    if let Some(accesskit::ActionData::NumericValue(v)) = data {
                        let mut next = (*v as f32).clamp(min, max);
                        if step > 0.0 {
                            next = (((next - min) / step).round() * step + min).clamp(min, max);
                        }
                        emit_set(next, win, app);
                    }
                })
            })
            .w_full()
            .min_w(px(112.0 * self.scale))
            .child(element::SliderElement { slider: self });

        refine_style(wrapper, &style)
    }
}
