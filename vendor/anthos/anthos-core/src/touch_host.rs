//! Shared touch-host bridge globals (haptic feedback, focused input bounds,
//! selection menu sink, and live IME height) accessible from every Anthos crate without
//! introducing circular dependencies with `anthos-base`.

use std::sync::Arc;

use gpui::{App, Bounds, Global, Pixels, Window};

/// Semantic haptic impulse routed to [`GlobalHapticSink`] (`HapticFeedbackConstants` on Android).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
#[repr(u8)]
pub enum HapticKind {
    #[default]
    None = 0,
    Tick = 1,
    Confirm = 2,
    Reject = 3,
    LongPress = 4,
    GestureThreshold = 5,
    SelectionChanged = 6,
}

impl HapticKind {
    #[inline]
    pub const fn as_u8(self) -> u8 {
        self as u8
    }

    #[inline]
    pub const fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Tick,
            2 => Self::Confirm,
            3 => Self::Reject,
            4 => Self::LongPress,
            5 => Self::GestureThreshold,
            6 => Self::SelectionChanged,
            _ => Self::None,
        }
    }
}

/// Platform callback invoked by [`trigger_haptic`] to enqueue a native OS haptic pulse.
#[derive(Clone)]
pub struct GlobalHapticSink(pub Arc<dyn Fn(HapticKind) + Send + Sync>);

impl Global for GlobalHapticSink {}

/// Installs the process-wide haptic sink (`anthos-android-platform` or desktop test double).
pub fn set_haptic_sink(sink: Arc<dyn Fn(HapticKind) + Send + Sync>, cx: &mut App) {
    cx.set_global(GlobalHapticSink(sink));
}

/// Emits a non-blocking platform haptic pulse when running under a capable host.
pub fn trigger_haptic(kind: HapticKind, cx: &App) {
    if kind != HapticKind::None
        && let Some(sink) = cx.try_global::<GlobalHapticSink>()
    {
        (sink.0)(kind);
    }
}

/// Window bounds of the currently focused text input in logical pixels, used by scroll
/// viewports to keep the cursor unobstructed when the soft keyboard (`ime_bottom_px`) rises.
#[derive(Clone, Copy, Default)]
pub struct GlobalFocusedInputBounds(pub Option<Bounds<Pixels>>);

impl Global for GlobalFocusedInputBounds {}

pub fn set_focused_input_bounds(bounds: Option<Bounds<Pixels>>, cx: &mut App) {
    cx.set_global(GlobalFocusedInputBounds(bounds));
}

pub fn focused_input_bounds(cx: &App) -> Option<Bounds<Pixels>> {
    cx.try_global::<GlobalFocusedInputBounds>().and_then(|g| g.0)
}

/// Live OS soft-keyboard bottom occlusion height in logical dp (`0.0` when closed).
#[derive(Clone, Copy, Default)]
pub struct GlobalImeBottomPx(pub f32);

impl Global for GlobalImeBottomPx {}

pub fn set_ime_bottom_px(height_px: f32, cx: &mut App) {
    cx.set_global(GlobalImeBottomPx(height_px.max(0.0)));
}

pub fn ime_bottom_px(cx: &App) -> f32 {
    cx.try_global::<GlobalImeBottomPx>()
        .map(|g| g.0)
        .unwrap_or(0.0)
}

/// Platform callback invoked by touch text controls to open the native floating selection menu.
#[derive(Clone)]
pub struct GlobalSelectionMenuSink(pub Arc<dyn Fn(f32, f32) + Send + Sync>);

impl Global for GlobalSelectionMenuSink {}

pub fn set_selection_menu_sink(sink: Arc<dyn Fn(f32, f32) + Send + Sync>, cx: &mut App) {
    cx.set_global(GlobalSelectionMenuSink(sink));
}

pub fn request_selection_menu(x_px: f32, y_px: f32, cx: &App) {
    if let Some(sink) = cx.try_global::<GlobalSelectionMenuSink>() {
        (sink.0)(x_px, y_px);
    }
}

/// Returns `true` when the active window is touch-driven or compact phone width (`< 600dp`).
#[inline]
pub fn is_touch_viewport(window: &Window) -> bool {
    window.last_input_was_touch() || f32::from(window.viewport_size().width) < 600.0
}
