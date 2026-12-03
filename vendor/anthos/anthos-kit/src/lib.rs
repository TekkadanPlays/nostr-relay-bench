//! # anthos-kit
//!
//! Clean, multiplatform pure-Rust GPU UI framework umbrella built on GPUI:
//! `gpui` -> `anthos-core` -> `anthos-base` -> `anthos-icons` + `anthos-ui` + optional studio kits.
//!
//! Zero workstation, agent, graph-store, issue-tracker, or persistent state-supervisor coupling.
//!
//! ```ignore
//! use anthos_kit::prelude::*;
//!
//! gpui_platform::application().run(|cx| {
//!     anthos_kit::init(cx);
//!     // anthos_kit::open_window(...)
//! });
//! ```

pub use anthos_base as base;
pub use anthos_core as core;
pub use anthos_icons as icons;
pub use anthos_primitives as primitives;
pub use anthos_scroll as scroll;
pub use anthos_ui as ui;

#[cfg(feature = "charts")]
pub use anthos_charts as charts;
#[cfg(feature = "syntax")]
pub use anthos_syntax as syntax;
#[cfg(feature = "text")]
pub use anthos_text as text;

pub mod inspector;

pub use anthos_base::{
    can_navigate_back, cells_overlap, dispatch_back_action, extract_url_host, h_flex,
    host_window_insets, is_mobile, normalize_embed_url, open_program_window,
    open_program_window_with_subscriptions, open_root_window as open_window,
    pack_responsive_bento, predictive_back, read_clipboard_text, record_touch_long_press,
    record_touch_pinch, refine_element_style, resample_and_scale_stereo, resolve_pane_drop_zone,
    resolve_viewport, set_back_action, set_back_handler, set_default_storage_root, set_direction,
    set_haptic_sink, set_host_window_insets, set_predictive_back, set_viewport_simulator, spring,
    touch_gesture_telemetry, transition, trigger_haptic, v_flex, viewport_simulator,
    with_consumed_safe_area, write_clipboard_text, ActiveDirection, AppConfig, AppStorage,
    AsyncResource, AudioOutputSink,
    Command, ComponentView, ConsumeSafeArea, FileDialogOptions, FormFactorPreset, FramePresentation,
    GlobalBackHandler, GlobalDirection, GlobalHapticSink, GlobalHostInsets, GlobalPredictiveBack,
    GridItemSpec, HapticKind, History, HostWindowInsets, InputModality, LogicalStyledExt,
    MediaBackend, MediaCommand, MediaPlaybackSnapshot, MockMediaBackend, NavStackState,
    NavTransition, NodeId, OverlayEntry, OverlayHost, PaneDropZone, PaneLeafRect, PaneNode,
    PaneRect, PaneTree, PanelId, PlacedGridCell, PlatformFlavor, PredictiveBackState,
    RecordedWebViewState, RecordingWebViewHost, Root, RoundedFrameCover, RouteCodec, Router,
    SafeAreaInsets, Scope, ScrollableMask, SharedState, SplitAxis, SpringConfig, StateStyle,
    Subscription, ToggleInspector, TouchDensity, TouchGestureTelemetry, VideoCanvasView,
    VideoFramePayload, VideoFrameSink, ViewportClass, ViewportMetrics, ViewportSimulatorConfig,
    WebViewBounds, WebViewEvent, WebViewHost,
};
pub use anthos_core::brand;
pub use anthos_core::{
    bundled_fonts, capture_audit_spans, capture_painted_texts, chain_assets, concentric_radius,
    format_keystroke_hint, inner_radius, is_focus_visible, is_text_audit_active, modal_shadow,
    parse_hex_color, popover_shadow, raised_shadow, record_audit_input, record_painted_text,
    refine_style, register_bundled_fonts, relative_luminance, set_global_settings_observer,
    set_locale, shadow_xs, tr, verify_text_system, wcag_contrast, ActiveAppSettings, ActiveTheme,
    Appearance, AssetSourceExt, AuditInputSpan, BaseColor, ChainedAssets, ColorVisionMode,
    ControlSize, DensityTier, Direction, Disableable, DomainMood, GlobalAppSettings,
    GlobalSettingsObserver, I18n, Instant, InteractionState, Locale, PaintedTextSpan, RadiusPreset,
    Selectable, ShortcutRegistry, ShortcutSpec, Sizable, Space, SpacingTokens, StyleProfile,
    StyledExt, SyntaxTheme, TextRole, TextSpec, Theme, ThemeMode, UiScale, WidgetStatus,
};
pub use anthos_icons::{Icon, IconAssetSource, IconSource, Lucide};
pub use anthos_primitives::{
    child_id, compute_overlay_priority, current_overlay_depth, ensure_focus_keybindings,
    focus_scope, raise, reorder_vec, search_filter_weights, slot_id, use_form, Align, Animatable,
    Collapse, ContainerMetrics, ContainerQuery, ContainerTier, Controllable, DockCorner, DragAxis,
    FocusNextPane, FocusPaneEntry, FocusPaneRegistry, FocusPrevPane, FocusScope, FormSchema,
    FormState, Layer, ModalLayout, ModalPortal, PointPortal, PointerDrag, Popper, Presence, RaisedOverlay, Rule,
    Side, SortableList, SubgridRowSpec, TransitionElement, TransitionExt, TranslateLayer, ViewportDock,
};
pub use anthos_scroll::{
    compute_intelligent_turn_scroll_y, scroll_sync_probe, SmoothScrollState, SmoothScrollViewport,
    ScrollSyncGroup, ScrollSyncMode, ScrollSyncProbe,
};
#[allow(ambiguous_glob_reexports)]
pub use anthos_ui::*;

#[cfg(feature = "syntax")]
pub use anthos_syntax::{
    cst_error_ranges, enclosing_nodes_at_offset, expand_selection_range, extract_injections,
    extract_symbol_outline, format_symbol_outline, highlight_ranges, shrink_selection_range,
    styled_code, tokenize, tokenize_with_injections, CstKind, EditDelta, LanguageInjection,
    OutlineSymbol, OutlineSymbolKind, SyntaxLang, SyntaxMap, SyntaxNodeSpan, SyntaxTree,
    TokenKind,
};

#[cfg(feature = "text")]
pub use anthos_text::{
    read_snapshot_numbered_lines, BufferDiff, BufferDiffHunk, CodeBuffer, CodeEditorState,
    DisplayMap, DisplayPoint, DisplayRowItem, DisplaySnapshot, EditMatchError, FoldMap, FoldRange,
    GutterDiffKind, InlayHintSpec, InlayKind, InlayMap, Input, InputState, LineEnding,
    SelectionsCollection, SnippetSession, SnippetTabstop, TabMap, TextObjectResolver, VimEffect,
    VimMode, VimOperator, VimState, VimTextObject, WrapMap,
};

/// Intentional GPUI escape hatches for custom paint, canvas, and raw layout primitives.
pub mod raw {
    pub use gpui::*;
}

/// Everything a multiplatform UI application needs.
pub mod prelude {
    pub use crate::*;
}

/// Strict framework prelude excluding raw `gpui::div` so application code composes over
/// `anthos-kit` primitives (`VStack`, `HStack`, `Surface`, `Text`, `Pressable`, `ModalShell`, `AppShell`).
pub mod prelude_strict {
    pub use crate::core::brand;
    #[cfg(feature = "text")]
    pub use crate::{Input, InputState};
    pub use crate::{
        chain_assets, concentric_radius, format_keystroke_hint, h_flex, hstack, inner_radius,
        is_focus_visible, modal_shadow, normalize_embed_url, parse_hex_color, parse_image_source,
        popover_shadow, raised_shadow, read_clipboard_text, refine_style, relative_luminance,
        reorder_vec, resolve_pane_drop_zone, resolve_viewport, responsive_grid,
        set_back_handler, set_global_settings_observer, set_locale,
        shadow_xs, split_view, spring, toast, toast_action, toast_error, toast_info,
        toast_success, tr, transition, use_form, v_flex, verify_text_system, vstack,
        wcag_contrast, with_consumed_safe_area, write_clipboard_text, Accordion, AccordionItem, ActionBar, ActiveAppSettings, ActiveTheme, Alert, AlertDialog, AlertVariant, Align, AppConfig,
        AppShell, AppStorage, Appearance, AspectRatio, AssetSourceExt, AsyncImage, AsyncResource,
        AudioOutputSink, AutoHideHud, Avatar, AvatarGroup, Badge, BadgeVariant, BaseColor,
        Blockquote, BoundField, Button, ButtonSize, ButtonVariant, Card, CardDensity,
        ChainedAssets, Checkbox, ColorVisionMode, Command, ComponentView, Composer,
        ComposerAttachment, ComposerState, ComposerSubmission, ComposerSuggestion, ComposerTrigger,
        ComposerTriggerKind, ContextMenu, ControlSize, DataTable, DataTableColumn, DensityTier,
        Dialog, Direction, Disableable, DockArea, DockPanelInfo, DomainMood, Drawer, DropdownMenu,
        DropdownMenuItem, EmptyState, Field, FieldDescription, FieldError, FieldGroup, FieldLabel,
        FieldSet, FileDialogOptions, FileDropArea, FloatingHud, FormSchema, FormState, GlassBar,
        GlobalAppSettings, GlobalSettingsObserver, Grid, GridItem, HStack, HeaderBar, Heading, History, I18n, Icon,
        IconButton, IconSource, ImageFit, InlineCode, InlineSpan, Instant, InteractionState, Kbd, Lead, Locale, Lucide,
        MediaBackend, MediaCommand, MediaPlaybackSnapshot, MediaStatus, MediaTimeline,
        MessageScroller, MockMediaBackend, ModalLayout, ModalPortal, ModalShell, Muted,
        NavTransition, NodeId, NumberInput, Page, PageHeader, Pane, PaneDropZone, PaneTree,
        PaneTone, PanelId, Paragraph, Popover, Pressable,
        Progress, RadioGroup, RadioItem, RadiusPreset, RecordedWebViewState, RecordingWebViewHost,
        ResizableHandle, ResizableOrientation, ResizablePanel, ResizablePanelGroup, ResourceView,
        ResponsiveGrid, RichText, Root, RouteCodec, Router, Rule, SafeAreaInsets, Scope, Scrim,
        ScrimDirection, ScrollArea, SearchInput, Section, SegmentItem, SegmentedControl, Select,
        SelectOption, Selectable, SelectableText, SelectionArea, Separator, SharedState, Sheet, ShortcutRegistry, ShortcutSpec,
        Side, Sizable, Skeleton, Slider, SmoothScrollState, SmoothScrollViewport, SortableList,
        Space, SpacingTokens, Spinner, SplitAxis, SplitPane, SplitView, StackAlign, StackJustify,
        StateStyle, StyleProfile, StyledExt, Subscription, Surface, SurfaceTone, SvgPicture, Switch,
        SyntaxTheme, TabTrigger, TabsContent, TabsList, Text, TextRole, TextSpec, Textarea, Theme,
        ThemeMode, Toast, ToastVariant, Toaster, Toggle, Toolbar, ToolbarGroup, ToolbarSeparator,
        Tooltip, TranslateLayer, UiScale, VStack, VideoCanvasView, VideoFramePayload, VideoFrameSink,
        VideoSurface, ViewportClass, ViewportMetrics, WebViewBounds, WebViewEvent, WebViewHost,
        WebViewSurface, WidgetStatus, apply_composer_suggestion, compute_virtual_row_window,
        detect_composer_trigger, format_media_timecode, open_detached_dock_window,
    };
    pub use gpui::{
        prelude::*, px, AnyElement, App, ClickEvent, Context, ElementId, Entity, IntoElement,
        KeyDownEvent, MouseButton, ParentElement, Pixels, Render, RenderOnce, SharedString,
        StyleRefinement, Styled, Window,
    };
}

/// Initializes Anthos Kit theme globals, focus traversal keybindings, text editing keymaps,
/// and the debug-mode `F12` runtime inspector.
pub fn init(cx: &mut gpui::App) {
    anthos_base::init(cx);
    anthos_ui::ensure_input_keybindings(cx);
    inspector::init_inspector(cx);
}

#[cfg(not(target_family = "wasm"))]
fn run_native_impl<S, M, V>(
    cfg: AppConfig,
    boot: impl FnOnce(&mut gpui::Window, &mut gpui::App) -> (S, Command<M>) + 'static,
    update: impl Fn(&mut S, M, &mut gpui::Window, &mut gpui::App) -> Command<M> + 'static,
    subscriptions: Option<Box<dyn Fn(&S) -> Subscription<M>>>,
    view: impl Fn(&S, &Scope<M>, &mut gpui::Window, &mut gpui::App) -> V + 'static,
) where
    S: 'static,
    M: 'static,
    V: gpui::IntoElement,
{
    #[cfg(all(
        not(target_family = "wasm"),
        any(target_os = "windows", target_os = "macos", target_os = "linux")
    ))]
    {
        use gpui::{div, prelude::*};

        let args: Vec<String> = std::env::args().skip(1).collect();
        gpui_platform::application()
            .with_assets(IconAssetSource)
            .run(move |cx: &mut gpui::App| {
                init(cx);
                let wrapped_view = move |state: &S, scope: &Scope<M>, win: &mut gpui::Window, app: &mut gpui::App| {
                    div()
                        .id("anthos-program-shell")
                        .size_full()
                        .min_w_0()
                        .overflow_hidden()
                        .flex()
                        .flex_col()
                        .child(view(state, scope, win, app))
                        .child(anthos_ui::Toaster::new())
                        .into_any_element()
                };
                let res = match subscriptions {
                    Some(sub_fn) => open_program_window_with_subscriptions(
                        cfg,
                        cx,
                        boot,
                        update,
                        sub_fn,
                        wrapped_view,
                    ),
                    None => open_program_window(cfg, cx, boot, update, wrapped_view),
                };
                let handle = res.expect("failed to open Anthos Kit application window");
                #[cfg(any(feature = "devtools", debug_assertions))]
                if args.iter().any(|a| a == "--inspector") {
                    let _ = handle.update(cx, |_, win, app| win.toggle_inspector(app));
                }
            });
    }

    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        let _ = (cfg, boot, update, subscriptions, view);
    }
}

/// Zero-ceremony launcher for standalone Anthos Kit desktop/mobile applications.
///
/// Automatically installs icons, themes, keybindings, an `R1`-isolated [`OverlayHost`],
/// global [`Toaster`], `F12` runtime inspector (debug builds), universal headless CLI flags
/// (`--screenshot`, `--contact-sheet`, `--audit-layout`, `--dump-a11y`), and responsive
/// `320x420` minimum sizing around a pure `State` + `Msg` + `update` + `view` loop.
#[cfg(not(target_family = "wasm"))]
pub fn run<S, M, V>(
    config: impl Into<AppConfig>,
    boot: impl FnOnce(&mut gpui::Window, &mut gpui::App) -> (S, Command<M>) + 'static,
    update: impl Fn(&mut S, M, &mut gpui::Window, &mut gpui::App) -> Command<M> + 'static,
    view: impl Fn(&S, &Scope<M>, &mut gpui::Window, &mut gpui::App) -> V + 'static,
) where
    S: 'static,
    M: 'static,
    V: gpui::IntoElement,
{
    run_native_impl(config.into(), boot, update, None, view);
}

/// Zero-ceremony launcher with declarative [`Subscription<M>`] stream reconciliation.
#[cfg(not(target_family = "wasm"))]
pub fn run_with_subscriptions<S, M, V>(
    config: impl Into<AppConfig>,
    boot: impl FnOnce(&mut gpui::Window, &mut gpui::App) -> (S, Command<M>) + 'static,
    update: impl Fn(&mut S, M, &mut gpui::Window, &mut gpui::App) -> Command<M> + 'static,
    subscriptions: impl Fn(&S) -> Subscription<M> + 'static,
    view: impl Fn(&S, &Scope<M>, &mut gpui::Window, &mut gpui::App) -> V + 'static,
) where
    S: 'static,
    M: 'static,
    V: gpui::IntoElement,
{
    run_native_impl(config.into(), boot, update, Some(Box::new(subscriptions)), view);
}

#[cfg(target_family = "wasm")]
fn run_web_impl<S, M, V>(
    fonts: Vec<std::borrow::Cow<'static, [u8]>>,
    options: gpui::WindowOptions,
    boot: impl FnOnce(&mut gpui::Window, &mut gpui::App) -> (S, Command<M>) + 'static,
    update: impl Fn(&mut S, M, &mut gpui::Window, &mut gpui::App) -> Command<M> + 'static,
    subscriptions: Option<Box<dyn Fn(&S) -> Subscription<M>>>,
    view: impl Fn(&S, &Scope<M>, &mut gpui::Window, &mut gpui::App) -> V + 'static,
) -> Result<(), wasm_bindgen::JsValue>
where
    S: 'static,
    M: 'static,
    V: gpui::IntoElement,
{
    #[cfg(any(
        target_family = "wasm",
        target_os = "windows",
        target_os = "macos",
        target_os = "linux"
    ))]
    use gpui::{div, prelude::*};
    use gpui_web::{CanvasFontFallback, WebBackendPreference, WebPlatform};
    use std::cell::RefCell;
    use std::rc::Rc;
    use std::sync::Arc;

    thread_local! {
        static WEB_APP: RefCell<Option<gpui::ApplicationHandle>> = const { RefCell::new(None) };
    }

    gpui_web::init_logging();
    let backend = web_sys::window()
        .and_then(|w| w.location().search().ok())
        .map(|s| {
            if s.contains("backend=webgpu") {
                WebBackendPreference::WebGpu
            } else if s.contains("backend=webgl") {
                WebBackendPreference::WebGl
            } else {
                WebBackendPreference::Auto
            }
        })
        .unwrap_or(WebBackendPreference::Auto);

    let platform = Rc::new(WebPlatform::new_with_backend_and_font_fallback(
        false,
        backend,
        CanvasFontFallback::EmojiAndCjk,
    ));
    let http = Arc::new(platform.fetch_http_client());
    let app = gpui::Application::with_platform(platform)
        .with_http_client(http)
        .with_assets(IconAssetSource);

    let handle = app.run_embedded(move |cx: &mut gpui::App| {
        init(cx);
        let mut all_fonts = anthos_core::bundled_fonts();
        all_fonts.extend(fonts);
        if !all_fonts.is_empty()
            && let Err(err) = cx.text_system().add_fonts(all_fonts)
        {
            web_sys::console::error_1(&format!("anthos-kit: font registration failed: {err:#}").into());
            return;
        }
        struct WebProgramShell<S: 'static, M: 'static> {
            inner: gpui::Entity<ComponentView<S, M>>,
        }
        impl<S: 'static, M: 'static> gpui::Render for WebProgramShell<S, M> {
            fn render(
                &mut self,
                _window: &mut gpui::Window,
                _cx: &mut gpui::Context<Self>,
            ) -> impl gpui::IntoElement {
                self.inner.clone()
            }
        }
        if let Err(err) = open_window(options, cx, |window, view_cx| {
            let wrapped_view = move |state: &S, scope: &Scope<M>, win: &mut gpui::Window, app: &mut gpui::App| {
                div()
                    .id("anthos-program-shell")
                    .size_full()
                    .min_w_0()
                    .overflow_hidden()
                    .flex()
                    .flex_col()
                    .child(view(state, scope, win, app))
                    .child(anthos_ui::Toaster::new())
                    .into_any_element()
            };
            let inner = match subscriptions {
                Some(sub_fn) => ComponentView::with_subscriptions(
                    boot,
                    update,
                    sub_fn,
                    wrapped_view,
                    window,
                    &mut *view_cx,
                ),
                None => ComponentView::new(boot, update, wrapped_view, window, &mut *view_cx),
            };
            WebProgramShell { inner }
        }) {
            web_sys::console::error_1(&format!("anthos-kit: web window open failed: {err:#}").into());
            return;
        }
        cx.activate(true);
        if let Some(win) = web_sys::window() {
            let info = js_sys::Object::new();
            let _ = js_sys::Reflect::set(&info, &"ready".into(), &wasm_bindgen::JsValue::TRUE);
            let _ = js_sys::Reflect::set(&info, &"framework".into(), &"anthos-kit".into());
            let _ = js_sys::Reflect::set(&win, &"__ANTHOS_TEST__".into(), &info);
        }
    });

    WEB_APP.with(|cell| *cell.borrow_mut() = Some(handle));
    Ok(())
}

/// Zero-ceremony browser launcher (`wasm32-unknown-unknown`) powered by `gpui_web`.
///
/// Honors `?backend=webgpu` / `?backend=webgl` (defaulting to [`gpui_web::WebBackendPreference::Auto`]),
/// installs [`IconAssetSource`], registers fonts, calls [`init`], and mounts an `R1`-isolated
/// [`Toaster`] alongside the application's [`ComponentView`].
#[cfg(target_family = "wasm")]
pub fn run_web<S, M, V>(
    fonts: Vec<std::borrow::Cow<'static, [u8]>>,
    options: gpui::WindowOptions,
    boot: impl FnOnce(&mut gpui::Window, &mut gpui::App) -> (S, Command<M>) + 'static,
    update: impl Fn(&mut S, M, &mut gpui::Window, &mut gpui::App) -> Command<M> + 'static,
    view: impl Fn(&S, &Scope<M>, &mut gpui::Window, &mut gpui::App) -> V + 'static,
) -> Result<(), wasm_bindgen::JsValue>
where
    S: 'static,
    M: 'static,
    V: gpui::IntoElement,
{
    run_web_impl(fonts, options, boot, update, None, view)
}

/// Browser launcher (`wasm32-unknown-unknown`) with declarative [`Subscription<M>`] stream reconciliation.
#[cfg(target_family = "wasm")]
pub fn run_web_with_subscriptions<S, M, V>(
    fonts: Vec<std::borrow::Cow<'static, [u8]>>,
    options: gpui::WindowOptions,
    boot: impl FnOnce(&mut gpui::Window, &mut gpui::App) -> (S, Command<M>) + 'static,
    update: impl Fn(&mut S, M, &mut gpui::Window, &mut gpui::App) -> Command<M> + 'static,
    subscriptions: impl Fn(&S) -> Subscription<M> + 'static,
    view: impl Fn(&S, &Scope<M>, &mut gpui::Window, &mut gpui::App) -> V + 'static,
) -> Result<(), wasm_bindgen::JsValue>
where
    S: 'static,
    M: 'static,
    V: gpui::IntoElement,
{
    run_web_impl(fonts, options, boot, update, Some(Box::new(subscriptions)), view)
}

#[cfg(test)]
mod tests {
    #[test]
    fn prelude_strict_exposes_complete_compound_and_form_surfaces() {
        use crate::prelude_strict::*;

        let _now = Instant::now();
        let _btn = Button::new("play", "Play")
            .variant(ButtonVariant::Default)
            .size(ControlSize::Sm);
        let _tabs = TabsList::new("tabs")
            .size(ControlSize::Sm)
            .trigger(TabTrigger::new("q", "queue", "Queue"));
        let _content = TabsContent::new(false);
        let _select = Select::new("rate", "1.0x")
            .size(ControlSize::Sm)
            .option("1.0", "1.0x");
        let _input = Input::new("url").size(ControlSize::Sm);
        let _seg = SegmentedControl::new("profile")
            .size(ControlSize::Xs)
            .item(SegmentItem::new("crisp", "Crisp"));
        let _stack = HStack::new().align(StackAlign::Center).justify(StackJustify::Between);
        let _slider = Slider::new("vol", 0.8).uncontrolled();
        let _num = NumberInput::new("delay", 25.0)
            .size(ControlSize::Sm)
            .uncontrolled();
        let _field = Field::new().child(FieldLabel::new("Media URL"));
        let crisp = popover_shadow(Theme::dark().ring, StyleProfile::Crisp.shadow_strength());
        let tactile = popover_shadow(Theme::dark().ring, StyleProfile::Tactile.shadow_strength());
        assert!(tactile[1].color.a > crisp[1].color.a);
        let _scroll_types = core::marker::PhantomData::<(MessageScroller, SmoothScrollState)>;
        let _wave2b_types = core::marker::PhantomData::<(
            FileDropArea,
            AsyncImage,
            SvgPicture,
            ImageFit,
            AudioOutputSink,
            MockMediaBackend,
            WebViewSurface,
            RecordingWebViewHost,
            DesktopNotification,
            NotificationUrgency,
            SystemTrayModel,
            TaskbarAttention,
            TrayMenuEntry,
        )>;
        let _wave3_types = core::marker::PhantomData::<(
            AvatarGroup,
            DomainMood,
            Pane,
            PaneTone,
            SplitPane,
            Scrim,
            ScrimDirection,
            FloatingHud,
            GlassBar,
            IconButton,
            BoundField,
            Toolbar,
            ToolbarGroup,
            ToolbarSeparator,
            ResizablePanelGroup,
            ResizablePanel,
            ResizableHandle,
            ResizableOrientation,
        )>;
        let _toast_fn = |cx: &mut App| {
            let _ = toast_info("ok", Option::<&str>::None, cx);
        };
    }
}
