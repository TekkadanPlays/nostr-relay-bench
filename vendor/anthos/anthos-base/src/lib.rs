//! # anthos-base
//!
//! Headless multiplatform UI foundation for Anthos Kit, cleanly separated from
//! application/workstation state:
//! - [`Root`] & `R1`-isolated [`OverlayHost`] (`open_root_window`)
//! - [`StateStyle`], [`h_flex`], [`v_flex`]
//! - [`ActiveDirection`], [`set_direction`], [`LogicalStyledExt`] (`LTR` / `RTL`)
//! - [`ViewportClass`], [`TouchDensity`], [`FormFactorPreset`], [`FramePresentation`], [`resolve_viewport`]
//! - [`NavStackState`] route stack
//! - [`PaneTree`] split/tab algebra & [`pack_responsive_bento`] grid compaction
//! - Re-exports headless primitives (`anthos-primitives`) and inertial scroll (`anthos-scroll`).

pub mod audio;
pub mod clipboard;
pub mod direction;
pub mod dock_tree;
pub mod grid_algebra;
pub mod history;
pub mod media;
pub mod motion_value;
pub mod nav_stack;
pub mod platform_profile;
pub mod program;
pub mod resource;
pub mod root;
pub mod router;
pub mod scrollable_mask;
pub mod state_style;
pub mod storage;
pub mod subscription;
pub mod video;
pub mod viewport;
pub mod webview;

pub use anthos_primitives::*;
pub use anthos_scroll::*;
pub use audio::{resample_and_scale_stereo, AudioOutputSink};
pub use clipboard::{read_clipboard_text, write_clipboard_text};
pub use direction::{set_direction, ActiveDirection, GlobalDirection, LogicalStyledExt};
pub use dock_tree::{
    resolve_pane_drop_zone, NodeId, PaneDropZone, PaneLeafRect, PaneNode, PaneRect, PaneTree,
    PanelId, SplitAxis,
};
pub use grid_algebra::{cells_overlap, pack_responsive_bento, GridItemSpec, PlacedGridCell};
pub use history::History;
pub use media::{MediaBackend, MediaCommand, MediaPlaybackSnapshot, MockMediaBackend};
pub use motion_value::{spring, transition, SpringConfig};
pub use nav_stack::{NavStackState, NavTransition};
pub use platform_profile::{
    can_navigate_back, dispatch_back_action, focused_input_bounds, host_window_insets,
    predictive_back, request_selection_menu, set_back_action, set_back_handler,
    set_focused_input_bounds, set_haptic_sink, set_host_window_insets, set_predictive_back,
    set_selection_menu_sink, trigger_haptic, GlobalBackHandler, GlobalFocusedInputBounds,
    GlobalHapticSink, GlobalHostInsets, GlobalPredictiveBack, GlobalSelectionMenuSink,
    HapticKind, HostWindowInsets, InputModality, PlatformFlavor, PredictiveBackState,
};
pub use program::{
    open_program_window, open_program_window_with_subscriptions, AppConfig, Command, ComponentView,
    FileDialogOptions, Scope,
};
pub use resource::AsyncResource;
pub use root::{open_root_window, OverlayEntry, OverlayHost, Root, ToggleInspector};
pub use router::{RouteCodec, Router, SharedState};
pub use scrollable_mask::{RoundedFrameCover, ScrollableMask};
pub use state_style::{h_flex, refine_element_style, v_flex, StateStyle};
pub use storage::{set_default_storage_root, AppStorage};
pub use subscription::Subscription;
pub use video::{VideoCanvasView, VideoFramePayload, VideoFrameSink};
pub use viewport::{
    is_mobile, record_touch_long_press, record_touch_pinch, resolve_viewport,
    set_viewport_simulator, touch_gesture_telemetry, viewport_simulator, with_consumed_safe_area,
    ConsumeSafeArea, FormFactorPreset, FramePresentation, SafeAreaInsets, TouchDensity,
    TouchGestureTelemetry, ViewportClass, ViewportMetrics, ViewportSimulatorConfig,
};
pub use webview::{
    extract_url_host, normalize_embed_url, RecordedWebViewState, RecordingWebViewHost,
    WebViewBounds, WebViewEvent, WebViewHost,
};

/// Initializes `anthos-core` globals, bundled fonts, and focus traversal keybindings (`anthos-primitives`).
pub fn init(cx: &mut gpui::App) {
    anthos_core::init(cx);
    anthos_core::register_bundled_fonts(cx);
    anthos_primitives::ensure_focus_keybindings(cx);
}
