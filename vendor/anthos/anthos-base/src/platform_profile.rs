//! Orthogonal multiplatform axis types shared across Desktop `.exe`, Android `.apk`, and Web:
//! - [`PlatformFlavor`] (`Desktop` vs `AndroidNative` vs `Web`)
//! - [`InputModality`] (`PointerMouse` vs `TouchPrimary`)
//! - [`HapticKind`] + [`trigger_haptic`] bridge to OS haptics
//! - [`PredictiveBackState`] + [`GlobalPredictiveBack`] for Android predictive-back choreography
//! - [`HostWindowInsets`] + [`GlobalHostInsets`] updated live from Android `WindowInsets` / IME.

use std::sync::Arc;

pub use anthos_core::{
    focused_input_bounds, request_selection_menu, set_focused_input_bounds, set_haptic_sink,
    set_selection_menu_sink, trigger_haptic, GlobalFocusedInputBounds, GlobalHapticSink,
    GlobalSelectionMenuSink, HapticKind,
};
use gpui::{App, Global};

use crate::viewport::SafeAreaInsets;

/// Orthogonal UI idiom / target flavor decoupled from physical viewport width.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default, serde::Serialize, serde::Deserialize)]
pub enum PlatformFlavor {
    #[default]
    Desktop,
    AndroidNative,
    Web,
}

impl PlatformFlavor {
    /// Native flavor selected at compile time for the current binary target.
    #[inline]
    pub const fn host_default() -> Self {
        if cfg!(target_os = "android") {
            Self::AndroidNative
        } else if cfg!(target_family = "wasm") {
            Self::Web
        } else {
            Self::Desktop
        }
    }

    #[inline]
    pub const fn is_android(self) -> bool {
        matches!(self, Self::AndroidNative)
    }

    #[inline]
    pub const fn is_desktop(self) -> bool {
        matches!(self, Self::Desktop)
    }

    #[inline]
    pub const fn is_web(self) -> bool {
        matches!(self, Self::Web)
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Desktop => "Desktop",
            Self::AndroidNative => "Android M3",
            Self::Web => "Web",
        }
    }
}

/// Primary interaction modality driving target spacing, hover discipline, and drag slops.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default, serde::Serialize, serde::Deserialize)]
pub enum InputModality {
    #[default]
    PointerMouse,
    TouchPrimary,
}

impl InputModality {
    #[inline]
    pub const fn is_touch(self) -> bool {
        matches!(self, Self::TouchPrimary)
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::PointerMouse => "Pointer",
            Self::TouchPrimary => "Touch",
        }
    }
}

/// Live progress snapshot from Android 14+ `OnBackPressedCallback` predictive back gestures.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct PredictiveBackState {
    pub active: bool,
    pub progress: f32,
    pub from_left_edge: bool,
}

/// Global holder for live [`PredictiveBackState`].
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct GlobalPredictiveBack(pub PredictiveBackState);

impl Global for GlobalPredictiveBack {}

/// Reads the current Android predictive back gesture state.
pub fn predictive_back(cx: &App) -> PredictiveBackState {
    cx.try_global::<GlobalPredictiveBack>()
        .map(|g| g.0)
        .unwrap_or_default()
}

/// Updates the active predictive back state (`anthos-android-platform` / simulator).
pub fn set_predictive_back(state: PredictiveBackState, cx: &mut App) {
    cx.set_global(GlobalPredictiveBack(state));
}

/// Live OS-reported safe-area & soft-keyboard insets (in logical dp).
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct HostWindowInsets {
    pub safe_area: SafeAreaInsets,
    pub ime_bottom_px: f32,
}

/// Global holder for host-supplied [`HostWindowInsets`].
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct GlobalHostInsets(pub HostWindowInsets);

impl Global for GlobalHostInsets {}

/// Reads the live host-provided window & IME insets.
pub fn host_window_insets(cx: &App) -> HostWindowInsets {
    cx.try_global::<GlobalHostInsets>()
        .map(|g| g.0)
        .unwrap_or_default()
}

/// Publishes live OS safe-area & animated IME bottom insets from the platform host.
pub fn set_host_window_insets(insets: HostWindowInsets, cx: &mut App) {
    anthos_core::set_ime_bottom_px(insets.ime_bottom_px, cx);
    cx.set_global(GlobalHostInsets(insets));
}

/// Registered app-level handler for Android hardware/gesture Back events (`true` = handled inside app).
#[derive(Clone)]
pub struct GlobalBackHandler {
    pub can_go_back: Arc<dyn Fn(&App) -> bool + Send + Sync>,
    pub on_back: Arc<dyn Fn(&mut App) -> bool + Send + Sync>,
}

impl Global for GlobalBackHandler {}

/// Registers a stateful navigation back handler along with a pure readiness predicate so hosts
/// (e.g. Android `OnBackPressedCallback`) enable system gesture interception only when `can_go_back` is `true`.
pub fn set_back_handler(
    can_go_back: Arc<dyn Fn(&App) -> bool + Send + Sync>,
    on_back: Arc<dyn Fn(&mut App) -> bool + Send + Sync>,
    cx: &mut App,
) {
    cx.set_global(GlobalBackHandler {
        can_go_back,
        on_back,
    });
}

/// Registers the active navigation back handler (`m3_shell`, modals, detail panes).
pub fn set_back_action(handler: Arc<dyn Fn(&mut App) -> bool + Send + Sync>, cx: &mut App) {
    set_back_handler(Arc::new(|_| true), handler, cx);
}

/// Returns `true` when the active handler has an in-app screen/overlay to pop on Back.
pub fn can_navigate_back(cx: &App) -> bool {
    if let Some(cb) = cx.try_global::<GlobalBackHandler>().map(|g| g.can_go_back.clone()) {
        cb(cx)
    } else {
        false
    }
}

/// Dispatches a system Back action to the active handler; returns `false` at root screen.
pub fn dispatch_back_action(cx: &mut App) -> bool {
    if let Some(cb) = cx.try_global::<GlobalBackHandler>().map(|g| g.on_back.clone()) {
        cb(cx)
    } else {
        false
    }
}

