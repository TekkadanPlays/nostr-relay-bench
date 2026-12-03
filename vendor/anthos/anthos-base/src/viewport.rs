//! Unified multiplatform viewport size classes, mobile touch density, safe areas,
//! and responsive simulator presets shared across desktop and mobile Anthos targets.

use std::cell::RefCell;

use anthos_primitives::ControlSize;
use gpui::{App, Global, Window};

use crate::platform_profile::{
    host_window_insets, HostWindowInsets, InputModality, PlatformFlavor,
};

thread_local! {
    static CONSUMED_SAFE_AREA: RefCell<(SafeAreaInsets, bool)> =
        const { RefCell::new((SafeAreaInsets::zero(), false)) };
}

struct ConsumedSafeAreaGuard((SafeAreaInsets, bool));

impl Drop for ConsumedSafeAreaGuard {
    fn drop(&mut self) {
        CONSUMED_SAFE_AREA.with(|cell| {
            *cell.borrow_mut() = self.0;
        });
    }
}

/// Accumulates already-consumed `SafeAreaInsets` (and optionally `ime_bottom_px`) for the duration
/// of `f` (matching Android Jetpack `consumeWindowInsets`), so nested bars never double-pad insets.
pub fn with_consumed_safe_area<R>(
    consumed: SafeAreaInsets,
    consume_ime: bool,
    f: impl FnOnce() -> R,
) -> R {
    let prev = CONSUMED_SAFE_AREA.with(|cell| {
        let mut guard = cell.borrow_mut();
        let prev = *guard;
        *guard = (
            SafeAreaInsets {
                top: (prev.0.top + consumed.top.max(0.0)).max(0.0),
                right: (prev.0.right + consumed.right.max(0.0)).max(0.0),
                bottom: (prev.0.bottom + consumed.bottom.max(0.0)).max(0.0),
                left: (prev.0.left + consumed.left.max(0.0)).max(0.0),
            },
            prev.1 || consume_ime,
        );
        prev
    });
    let _reset = ConsumedSafeAreaGuard(prev);
    f()
}

fn current_consumed_safe_area() -> (SafeAreaInsets, bool) {
    CONSUMED_SAFE_AREA.with(|cell| *cell.borrow())
}

/// Consumes host `SafeAreaInsets` (and optionally IME bottom reserve) across child
/// layout, prepaint, and paint phases so nested bars never double-pad OS insets.
pub struct ConsumeSafeArea {
    consumed: SafeAreaInsets,
    consume_ime: bool,
    child: gpui::AnyElement,
}

impl ConsumeSafeArea {
    pub fn new(
        consumed: SafeAreaInsets,
        consume_ime: bool,
        child: impl gpui::IntoElement,
    ) -> Self {
        Self {
            consumed,
            consume_ime,
            child: child.into_any_element(),
        }
    }
}

impl gpui::Element for ConsumeSafeArea {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<gpui::ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&gpui::GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (gpui::LayoutId, Self::RequestLayoutState) {
        let layout_id = std::cell::Cell::new(None);
        with_consumed_safe_area(self.consumed, self.consume_ime, || {
            layout_id.set(Some(self.child.request_layout(window, cx)));
        });
        (layout_id.into_inner().expect("child layout id"), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&gpui::GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        _bounds: gpui::Bounds<gpui::Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        with_consumed_safe_area(self.consumed, self.consume_ime, || {
            self.child.prepaint(window, cx);
        });
    }

    fn paint(
        &mut self,
        _id: Option<&gpui::GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        _bounds: gpui::Bounds<gpui::Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        _prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        with_consumed_safe_area(self.consumed, self.consume_ime, || {
            self.child.paint(window, cx);
        });
    }
}

/// Compile-time mobile platform check (unified with native Android/iOS ergonomics).
#[inline]
pub const fn is_mobile() -> bool {
    cfg!(any(target_os = "android", target_os = "ios"))
}

/// Material / Compose / SwiftUI responsive width classes (`< 600px`, `600..840px`, `>= 840px`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum ViewportClass {
    Compact,
    Medium,
    #[default]
    Expanded,
}

impl ViewportClass {
    pub fn from_width(width_px: f32) -> Self {
        if width_px < 600.0 {
            Self::Compact
        } else if width_px < 840.0 {
            Self::Medium
        } else {
            Self::Expanded
        }
    }

    pub fn is_compact(self) -> bool {
        matches!(self, Self::Compact)
    }

    pub fn is_medium(self) -> bool {
        matches!(self, Self::Medium)
    }

    pub fn is_expanded(self) -> bool {
        matches!(self, Self::Expanded)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Compact => "Compact",
            Self::Medium => "Medium",
            Self::Expanded => "Expanded",
        }
    }
}

/// Control hit-target density automatically adapted for pointer vs touch form factors.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum TouchDensity {
    #[default]
    DesktopCompact,
    MobileTouch,
}

impl TouchDensity {
    pub fn is_touch(self) -> bool {
        matches!(self, Self::MobileTouch)
    }

    pub fn min_target_px(self) -> f32 {
        match self {
            Self::DesktopCompact => 36.0,
            Self::MobileTouch => 44.0,
        }
    }

    /// Control outer height honoring Material/iOS touch minimums on mobile/compact screens.
    pub fn control_height_px(self, size: ControlSize) -> f32 {
        match (self, size) {
            (Self::DesktopCompact, _) => size.height_px(),
            (Self::MobileTouch, ControlSize::Xs) => 28.0,
            (Self::MobileTouch, ControlSize::Sm) => 36.0,
            (Self::MobileTouch, ControlSize::Md) => 44.0,
            (Self::MobileTouch, ControlSize::Lg) => 48.0,
        }
    }

    /// Square icon-button outer dimension for desktop vs touch targets.
    pub fn button_icon_height_px(self) -> f32 {
        match self {
            Self::DesktopCompact => 36.0,
            Self::MobileTouch => 44.0,
        }
    }
}

/// Logical viewport safe-area insets for system status bars, notches, and gesture bars.
#[derive(Clone, Copy, Debug, PartialEq, Default, serde::Serialize, serde::Deserialize)]
pub struct SafeAreaInsets {
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub left: f32,
}

impl SafeAreaInsets {
    pub const fn zero() -> Self {
        Self { top: 0.0, right: 0.0, bottom: 0.0, left: 0.0 }
    }

    pub const fn mobile_portrait() -> Self {
        Self { top: 24.0, right: 0.0, bottom: 20.0, left: 0.0 }
    }

    pub const fn foldable_portrait() -> Self {
        Self { top: 16.0, right: 0.0, bottom: 12.0, left: 0.0 }
    }
}

/// Responsive form-factor presets enabling instant desktop-to-mobile verification in `Handbook`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default, serde::Serialize, serde::Deserialize)]
pub enum FormFactorPreset {
    #[default]
    Responsive,
    Phone390x844,
    Foldable673x841,
    Tablet1024x768,
}

impl FormFactorPreset {
    pub const ALL: [Self; 4] = [
        Self::Responsive,
        Self::Phone390x844,
        Self::Foldable673x841,
        Self::Tablet1024x768,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Responsive => "Auto (Responsive)",
            Self::Phone390x844 => "Phone 390×844",
            Self::Foldable673x841 => "Foldable 673×841",
            Self::Tablet1024x768 => "Tablet 1024×768",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Self::Responsive => "Auto",
            Self::Phone390x844 => "Phone",
            Self::Foldable673x841 => "Fold",
            Self::Tablet1024x768 => "Tablet",
        }
    }

    pub fn logical_size(self) -> Option<(f32, f32)> {
        match self {
            Self::Responsive => None,
            Self::Phone390x844 => Some((390.0, 844.0)),
            Self::Foldable673x841 => Some((673.0, 841.0)),
            Self::Tablet1024x768 => Some((1024.0, 768.0)),
        }
    }

    pub fn default_safe_area(self) -> SafeAreaInsets {
        match self {
            Self::Responsive => SafeAreaInsets::zero(),
            Self::Phone390x844 => SafeAreaInsets::mobile_portrait(),
            Self::Foldable673x841 => SafeAreaInsets::foldable_portrait(),
            Self::Tablet1024x768 => SafeAreaInsets::foldable_portrait(),
        }
    }
}

/// Mobile chrome presentation style matching edge-to-edge vs framed preview inspection.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default, serde::Serialize, serde::Deserialize)]
pub enum FramePresentation {
    #[default]
    EdgeToEdge,
    DeviceBezel,
}

impl FramePresentation {
    pub fn label(self) -> &'static str {
        match self {
            Self::EdgeToEdge => "Edge-to-Edge",
            Self::DeviceBezel => "Device Frame",
        }
    }

    pub fn toggle(self) -> Self {
        match self {
            Self::EdgeToEdge => Self::DeviceBezel,
            Self::DeviceBezel => Self::EdgeToEdge,
        }
    }
}

/// Global live touch telemetry updated by portable/mobile hosts for pinch zoom & long-press inspection.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct TouchGestureTelemetry {
    pub pinch_scale: f32,
    pub last_pinch_pos: Option<(f32, f32)>,
    pub last_long_press: Option<(f32, f32)>,
    pub long_press_count: u64,
    pub pinch_events: u64,
}

impl Global for TouchGestureTelemetry {}

/// Records an active pinch-zoom delta in global telemetry for zoomable containers and inspectors.
pub fn record_touch_pinch(x_px: f32, y_px: f32, scale_delta: f32, cx: &mut App) {
    let mut cur = cx.try_global::<TouchGestureTelemetry>().copied().unwrap_or(TouchGestureTelemetry {
        pinch_scale: 1.0,
        ..Default::default()
    });
    cur.pinch_scale = (cur.pinch_scale * (1.0 + scale_delta)).clamp(0.25, 4.0);
    cur.last_pinch_pos = Some((x_px, y_px));
    cur.pinch_events += 1;
    cx.set_global(cur);
}

/// Records a long-press gesture at `(x_px, y_px)` logical pixels.
pub fn record_touch_long_press(x_px: f32, y_px: f32, cx: &mut App) {
    let mut cur = cx.try_global::<TouchGestureTelemetry>().copied().unwrap_or(TouchGestureTelemetry {
        pinch_scale: 1.0,
        ..Default::default()
    });
    cur.last_long_press = Some((x_px, y_px));
    cur.long_press_count += 1;
    cx.set_global(cur);
}

/// Reads the current [`TouchGestureTelemetry`] (defaults to scale `1.0` with no events).
pub fn touch_gesture_telemetry(cx: &App) -> TouchGestureTelemetry {
    cx.try_global::<TouchGestureTelemetry>().copied().unwrap_or(TouchGestureTelemetry {
        pinch_scale: 1.0,
        ..Default::default()
    })
}

/// Global simulator override used by components and `Handbook` adaptive chrome.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct ViewportSimulatorConfig {
    pub preset: FormFactorPreset,
    pub presentation: FramePresentation,
    pub flavor_override: Option<PlatformFlavor>,
}

impl Global for ViewportSimulatorConfig {}

/// Updates the global responsive [`ViewportSimulatorConfig`].
pub fn set_viewport_simulator(cfg: ViewportSimulatorConfig, cx: &mut App) {
    cx.set_global(cfg);
}

/// Reads the active [`ViewportSimulatorConfig`] (defaults to `Responsive` + `EdgeToEdge`).
pub fn viewport_simulator(cx: &App) -> ViewportSimulatorConfig {
    cx.try_global::<ViewportSimulatorConfig>()
        .copied()
        .unwrap_or_default()
}

/// Resolved effective viewport metrics combining physical window bounds, OS insets, and active simulator preset.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ViewportMetrics {
    pub width_px: f32,
    pub height_px: f32,
    pub class: ViewportClass,
    pub touch_density: TouchDensity,
    pub flavor: PlatformFlavor,
    pub modality: InputModality,
    pub safe_area: SafeAreaInsets,
    pub ime_bottom_px: f32,
    pub preset: FormFactorPreset,
    pub presentation: FramePresentation,
    pub simulated: bool,
}

impl ViewportMetrics {
    pub fn from_dimensions(width_px: f32, height_px: f32, cfg: ViewportSimulatorConfig) -> Self {
        Self::from_dimensions_with_host(width_px, height_px, cfg, HostWindowInsets::default())
    }

    pub fn from_dimensions_with_host(
        width_px: f32,
        height_px: f32,
        cfg: ViewportSimulatorConfig,
        host: HostWindowInsets,
    ) -> Self {
        let (eff_w, eff_h, simulated) = match cfg.preset.logical_size() {
            Some((sw, sh)) => (sw.min(width_px.max(320.0)), sh, true),
            None => (width_px, height_px, false),
        };
        let class = ViewportClass::from_width(eff_w);
        let flavor = cfg.flavor_override.unwrap_or_else(PlatformFlavor::host_default);
        let modality = if flavor.is_android()
            || is_mobile()
            || simulated
            || (flavor.is_web() && (class.is_compact() || wasm_has_touch_points()))
        {
            InputModality::TouchPrimary
        } else {
            InputModality::PointerMouse
        };
        let touch_density = if modality.is_touch() || class.is_compact() {
            TouchDensity::MobileTouch
        } else {
            TouchDensity::DesktopCompact
        };
        let safe_area = if simulated {
            cfg.preset.default_safe_area()
        } else if host.safe_area != SafeAreaInsets::zero() {
            host.safe_area
        } else if is_mobile() {
            SafeAreaInsets::mobile_portrait()
        } else {
            SafeAreaInsets::zero()
        };
        Self {
            width_px: eff_w,
            height_px: eff_h,
            class,
            touch_density,
            flavor,
            modality,
            safe_area,
            ime_bottom_px: host.ime_bottom_px.max(0.0),
            preset: cfg.preset,
            presentation: cfg.presentation,
            simulated,
        }
    }

    pub fn grid_columns(self) -> u16 {
        match self.class {
            ViewportClass::Compact => 1,
            ViewportClass::Medium => 6,
            ViewportClass::Expanded => 12,
        }
    }
}

/// Resolves the active [`ViewportMetrics`] for `window`.
pub fn resolve_viewport(window: &Window, cx: &App) -> ViewportMetrics {
    let vp = window.viewport_size();
    let cfg = viewport_simulator(cx);
    let win_insets = window.insets();
    let mut host = host_window_insets(cx);
    host.safe_area.top = host.safe_area.top.max(f32::from(win_insets.safe_area.top));
    host.safe_area.right = host.safe_area.right.max(f32::from(win_insets.safe_area.right));
    host.safe_area.bottom = host.safe_area.bottom.max(f32::from(win_insets.safe_area.bottom));
    host.safe_area.left = host.safe_area.left.max(f32::from(win_insets.safe_area.left));
    host.ime_bottom_px = host
        .ime_bottom_px
        .max(f32::from(win_insets.ime.bottom))
        .max(wasm_visual_viewport_keyboard_inset());
    let mut metrics =
        ViewportMetrics::from_dimensions_with_host(f32::from(vp.width), f32::from(vp.height), cfg, host);
    let (consumed, consume_ime) = current_consumed_safe_area();
    metrics.safe_area = SafeAreaInsets {
        top: (metrics.safe_area.top - consumed.top).max(0.0),
        right: (metrics.safe_area.right - consumed.right).max(0.0),
        bottom: (metrics.safe_area.bottom - consumed.bottom).max(0.0),
        left: (metrics.safe_area.left - consumed.left).max(0.0),
    };
    if consume_ime {
        metrics.ime_bottom_px = 0.0;
    }
    metrics
}

#[cfg(target_family = "wasm")]
fn wasm_visual_viewport_keyboard_inset() -> f32 {
    use wasm_bindgen::JsValue;
    let Some(win) = web_sys::window() else {
        return 0.0;
    };
    let Ok(inner_h) = win.inner_height() else {
        return 0.0;
    };
    let Some(inner_h) = inner_h.as_f64() else {
        return 0.0;
    };
    let Ok(vv) = js_sys::Reflect::get(&win, &JsValue::from_str("visualViewport")) else {
        return 0.0;
    };
    if vv.is_null() || vv.is_undefined() {
        return 0.0;
    }
    let vv_h = js_sys::Reflect::get(&vv, &JsValue::from_str("height"))
        .ok()
        .and_then(|v| v.as_f64())
        .unwrap_or(inner_h);
    let vv_top = js_sys::Reflect::get(&vv, &JsValue::from_str("offsetTop"))
        .ok()
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0);
    let inset = (inner_h - vv_h - vv_top).max(0.0) as f32;
    if inset > 32.0 { inset } else { 0.0 }
}

#[cfg(not(target_family = "wasm"))]
#[inline]
fn wasm_visual_viewport_keyboard_inset() -> f32 {
    0.0
}

#[cfg(target_family = "wasm")]
fn wasm_has_touch_points() -> bool {
    use wasm_bindgen::JsValue;
    let Some(win) = web_sys::window() else {
        return false;
    };
    let Ok(nav) = js_sys::Reflect::get(&win, &JsValue::from_str("navigator")) else {
        return false;
    };
    js_sys::Reflect::get(&nav, &JsValue::from_str("maxTouchPoints"))
        .ok()
        .and_then(|v| v.as_f64())
        .is_some_and(|n| n > 0.0)
}

#[cfg(not(target_family = "wasm"))]
#[inline]
fn wasm_has_touch_points() -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn viewport_breakpoints_and_touch_density_adapt_cleanly() {
        assert_eq!(ViewportClass::from_width(390.0), ViewportClass::Compact);
        assert_eq!(ViewportClass::from_width(600.0), ViewportClass::Medium);
        assert_eq!(ViewportClass::from_width(673.0), ViewportClass::Medium);
        assert_eq!(ViewportClass::from_width(840.0), ViewportClass::Expanded);
        assert_eq!(ViewportClass::from_width(1440.0), ViewportClass::Expanded);

        let desktop = ViewportMetrics::from_dimensions(1440.0, 900.0, ViewportSimulatorConfig::default());
        assert_eq!(desktop.class, ViewportClass::Expanded);
        assert_eq!(desktop.flavor, PlatformFlavor::Desktop);
        assert_eq!(desktop.modality, InputModality::PointerMouse);
        assert_eq!(desktop.touch_density, TouchDensity::DesktopCompact);
        assert_eq!(desktop.touch_density.control_height_px(ControlSize::Md), 36.0);
        assert_eq!(desktop.grid_columns(), 12);

        let sim_phone = ViewportMetrics::from_dimensions(
            1440.0,
            900.0,
            ViewportSimulatorConfig {
                preset: FormFactorPreset::Phone390x844,
                presentation: FramePresentation::DeviceBezel,
                flavor_override: Some(PlatformFlavor::AndroidNative),
            },
        );
        assert!(sim_phone.simulated);
        assert_eq!(sim_phone.width_px, 390.0);
        assert_eq!(sim_phone.class, ViewportClass::Compact);
        assert_eq!(sim_phone.flavor, PlatformFlavor::AndroidNative);
        assert_eq!(sim_phone.modality, InputModality::TouchPrimary);
        assert_eq!(sim_phone.touch_density, TouchDensity::MobileTouch);
        assert_eq!(sim_phone.touch_density.control_height_px(ControlSize::Md), 44.0);
        assert_eq!(sim_phone.grid_columns(), 1);

        let android_tablet = ViewportMetrics::from_dimensions_with_host(
            1024.0,
            768.0,
            ViewportSimulatorConfig {
                flavor_override: Some(PlatformFlavor::AndroidNative),
                ..Default::default()
            },
            HostWindowInsets {
                safe_area: SafeAreaInsets { top: 28.0, right: 0.0, bottom: 24.0, left: 0.0 },
                ime_bottom_px: 280.0,
            },
        );
        assert_eq!(android_tablet.class, ViewportClass::Expanded);
        assert_eq!(android_tablet.flavor, PlatformFlavor::AndroidNative);
        assert_eq!(android_tablet.touch_density, TouchDensity::MobileTouch);
        assert_eq!(android_tablet.safe_area.top, 28.0);
        assert_eq!(android_tablet.ime_bottom_px, 280.0);

        let outer = SafeAreaInsets { top: 44.0, right: 0.0, bottom: 24.0, left: 0.0 };
        with_consumed_safe_area(SafeAreaInsets { bottom: 24.0, ..SafeAreaInsets::zero() }, true, || {
            let (c1, ime1) = current_consumed_safe_area();
            assert_eq!(c1.bottom, 24.0);
            assert_eq!(c1.top, 0.0);
            assert!(ime1);
            with_consumed_safe_area(SafeAreaInsets { top: 44.0, ..SafeAreaInsets::zero() }, false, || {
                let (c2, _) = current_consumed_safe_area();
                assert_eq!((outer.top - c2.top).max(0.0), 0.0);
                assert_eq!((outer.bottom - c2.bottom).max(0.0), 0.0);
            });
            assert_eq!(current_consumed_safe_area().0.top, 0.0);
        });
        assert_eq!(current_consumed_safe_area(), (SafeAreaInsets::zero(), false));
    }
}
