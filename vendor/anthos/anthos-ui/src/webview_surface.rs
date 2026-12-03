//! Hybrid native/DOM embedded browser stage slot (`WebViewSurface`) with automatic screen-bounds
//! tracking and `OverlayHost` bleed-through suppression.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use anthos_base::{extract_url_host, normalize_embed_url, Root, WebViewBounds, WebViewHost};
use anthos_core::{refine_style, ActiveTheme};
use anthos_icons::{Icon, Lucide};
use anthos_primitives::slot_id;
use gpui::{
    canvas, div, prelude::*, px, App, Bounds, ElementId, FontWeight, IntoElement, Pixels,
    RenderOnce, Role, SharedString, StyleRefinement, Styled, Window,
};

use crate::aspect_ratio::AspectRatio;
use crate::badge::{Badge, BadgeVariant};

/// Framed hybrid web-stage slot synchronizing GPUI bounds and overlay occlusion state into a [`WebViewHost`].
#[derive(IntoElement)]
pub struct WebViewSurface {
    id: ElementId,
    style: StyleRefinement,
    url: SharedString,
    title: Option<SharedString>,
    visible: bool,
    muted: bool,
    aspect_ratio: Option<f32>,
    host: Option<Rc<RefCell<dyn WebViewHost>>>,
    on_sync: Option<Arc<dyn Fn(WebViewBounds, bool, &mut Window, &mut App) + 'static>>,
}

impl WebViewSurface {
    pub fn new(id: impl Into<ElementId>, url: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            style: StyleRefinement::default(),
            url: url.into(),
            title: None,
            visible: true,
            muted: false,
            aspect_ratio: None,
            host: None,
            on_sync: None,
        }
    }

    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = Some(title.into());
        self
    }

    pub fn visible(mut self, visible: bool) -> Self {
        self.visible = visible;
        self
    }

    pub fn muted(mut self, muted: bool) -> Self {
        self.muted = muted;
        self
    }

    pub fn aspect_ratio(mut self, ratio: Option<f32>) -> Self {
        self.aspect_ratio = ratio.map(|r| r.clamp(0.25, 4.0));
        self
    }

    pub fn host(mut self, host: Rc<RefCell<dyn WebViewHost>>) -> Self {
        self.host = Some(host);
        self
    }

    /// Invoked after layout prepaint with `(bounds, effective_visible)` where `effective_visible`
    /// is automatically `false` whenever any modal/sheet/popover is open in `OverlayHost`.
    pub fn on_sync(
        mut self,
        cb: impl Fn(WebViewBounds, bool, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_sync = Some(Arc::new(cb));
        self
    }
}

impl Styled for WebViewSurface {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for WebViewSurface {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme().clone();
        let normalized_url = normalize_embed_url(&self.url);
        let domain_host = extract_url_host(&self.url).unwrap_or_else(|| "Embedded Web".into());
        let display_title = self
            .title
            .unwrap_or_else(|| SharedString::from(domain_host.clone()));

        let host_handle = self.host;
        let sync_cb = self.on_sync;
        let visible_prop = self.visible;
        let muted_prop = self.muted;
        let target_url = normalized_url.clone();

        let tracker = canvas(
            move |bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App| {
                let overlay_open = Root::has_active_overlays(window, cx);
                let effective_visible = visible_prop
                    && !overlay_open
                    && f32::from(bounds.size.width) > 1.0
                    && f32::from(bounds.size.height) > 1.0;
                let wv_bounds = WebViewBounds {
                    x: f32::from(bounds.origin.x),
                    y: f32::from(bounds.origin.y),
                    width: f32::from(bounds.size.width),
                    height: f32::from(bounds.size.height),
                    scale_factor: window.scale_factor(),
                };
                if let Some(ref host) = host_handle
                    && let Ok(mut guard) = host.try_borrow_mut()
                {
                    guard.sync_surface(&target_url, wv_bounds, effective_visible, muted_prop);
                }
                if let Some(ref cb) = sync_cb {
                    cb(wv_bounds, effective_visible, window, cx);
                }
            },
            |_, (), _, _| {},
        )
        .absolute()
        .inset_0()
        .size_full();

        let status_label = if !self.visible {
            "Hidden"
        } else {
            "Web Stage"
        };

        let backdrop = div()
            .id(slot_id(&self.id, "backdrop"))
            .relative()
            .size_full()
            .min_w_0()
            .min_h(px(120.0))
            .overflow_hidden()
            .rounded(theme.radius_lg())
            .bg(theme.card)
            .border_1()
            .border_color(theme.border)
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_2()
            .p_6()
            .role(Role::Group)
            .aria_label(display_title.clone())
            .child(tracker)
            .child(
                div()
                    .size(px(40.0))
                    .rounded(theme.radius_full())
                    .bg(theme.muted)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(Icon::new(Lucide::Globe).size(px(18.0)).color(theme.primary)),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.foreground)
                            .child(display_title),
                    )
                    .child(Badge::new(status_label).variant(BadgeVariant::Outline)),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .max_w_full()
                    .truncate()
                    .child(self.url),
            );

        let wrapped = if let Some(ratio) = self.aspect_ratio {
            div()
                .id(self.id)
                .w_full()
                .min_w_0()
                .child(AspectRatio::new(ratio).child(backdrop))
        } else {
            div().id(self.id).size_full().min_w_0().child(backdrop)
        };

        refine_style(wrapped, &self.style)
    }
}
