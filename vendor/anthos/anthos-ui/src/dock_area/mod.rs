//! Interactive GPUI dock workspace backed by [`anthos_base::PaneTree`].

mod split_render;

use std::sync::Arc;

use anthos_base::{open_root_window, AppConfig, PaneTree, PanelId};
use anthos_core::{refine_style, ActiveTheme};
use anthos_icons::Lucide;
use gpui::{
    div, prelude::*, px, AnyElement, App, ElementId, Entity, FontWeight, IntoElement, RenderOnce,
    SharedString, StyleRefinement, Styled, Window,
};

use crate::button::{Button, ButtonSize, ButtonVariant};

#[derive(Clone, Debug)]
pub struct DockPanelInfo {
    pub title: SharedString,
    pub icon: Option<anthos_icons::Lucide>,
    pub closable: bool,
    pub modified: bool,
}

impl DockPanelInfo {
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            icon: None,
            closable: false,
            modified: false,
        }
    }

    pub fn icon(mut self, icon: anthos_icons::Lucide) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn closable(mut self, closable: bool) -> Self {
        self.closable = closable;
        self
    }

    pub fn modified(mut self, modified: bool) -> Self {
        self.modified = modified;
        self
    }
}

pub type DockPanelInfoFn = Arc<dyn Fn(&PanelId) -> DockPanelInfo + 'static>;
pub type DockRenderPanelFn = Arc<dyn Fn(&PanelId, &mut Window, &mut App) -> AnyElement + 'static>;
pub type DockTearOffFn = Arc<dyn Fn(PanelId, &mut Window, &mut App) + 'static>;

/// Opens a secondary OS window hosting a torn-off [`PanelId`] with a one-click `"Re-dock"` button
/// that restores the panel into `parent_tree` and closes the detached window cleanly.
pub fn open_detached_dock_window(
    parent_tree: Entity<PaneTree>,
    panel: PanelId,
    panel_info: DockPanelInfoFn,
    render_panel: DockRenderPanelFn,
    cx: &mut App,
) {
    let info = panel_info(&panel);
    let title = format!("{} — Detached", info.title);
    let opts = AppConfig::from(title)
        .size(px(640.0), px(460.0))
        .min_size(px(360.0), px(280.0))
        .into_window_options(cx);
    let _ = open_root_window(opts, cx, move |_win, _cx| DetachedDockView {
        panel: panel.clone(),
        title: info.title.clone(),
        parent_tree: parent_tree.clone(),
        render_panel: render_panel.clone(),
    });
}

struct DetachedDockView {
    panel: PanelId,
    title: SharedString,
    parent_tree: Entity<PaneTree>,
    render_panel: DockRenderPanelFn,
}

impl gpui::Render for DetachedDockView {
    fn render(&mut self, window: &mut Window, cx: &mut gpui::Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let tree_redock = self.parent_tree.clone();
        let pid_redock = self.panel.clone();
        div()
            .size_full()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .bg(theme.background)
            .child(
                div()
                    .w_full()
                    .h(px(36.0))
                    .px_3()
                    .border_b_1()
                    .border_color(theme.border)
                    .bg(theme.sidebar.opacity(0.6))
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.foreground)
                            .child(self.title.clone()),
                    )
                    .child(
                        Button::new("redock-detached-panel", "Re-dock")
                            .size(ButtonSize::Xs)
                            .variant(ButtonVariant::Outline)
                            .icon(Lucide::ArrowLeft)
                            .on_click(move |_, win, app| {
                                let p = pid_redock.clone();
                                tree_redock.update(app, |t, cx| {
                                    t.ensure_panel(p);
                                    cx.notify();
                                });
                                win.remove_window();
                            }),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .overflow_hidden()
                    .child((self.render_panel)(&self.panel, window, cx)),
            )
    }
}

/// Interactive split/tab docking container backed by [`Entity<PaneTree>`].
#[derive(IntoElement)]
pub struct DockArea {
    pub(super) id: ElementId,
    pub(super) style: StyleRefinement,
    pub(super) tree: Entity<PaneTree>,
    pub(super) panel_info: DockPanelInfoFn,
    pub(super) render_panel: DockRenderPanelFn,
    pub(super) always_show_tabs: bool,
    pub(super) allow_split_controls: bool,
    pub(super) allow_close: bool,
    pub(super) allow_drag_docking: bool,
    pub(super) allow_tear_off: bool,
    pub(super) on_tear_off: Option<DockTearOffFn>,
    pub(super) empty_label: SharedString,
}

impl DockArea {
    pub fn new(
        id: impl Into<ElementId>,
        tree: Entity<PaneTree>,
        panel_info: impl Fn(&PanelId) -> DockPanelInfo + 'static,
        render_panel: impl Fn(&PanelId, &mut Window, &mut App) -> AnyElement + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            style: StyleRefinement::default(),
            tree,
            panel_info: Arc::new(panel_info),
            render_panel: Arc::new(render_panel),
            always_show_tabs: true,
            allow_split_controls: true,
            allow_close: false,
            allow_drag_docking: true,
            allow_tear_off: false,
            on_tear_off: None,
            empty_label: SharedString::new_static("No docked panels open."),
        }
    }

    pub fn always_show_tabs(mut self, show: bool) -> Self {
        self.always_show_tabs = show;
        self
    }

    pub fn allow_split_controls(mut self, allow: bool) -> Self {
        self.allow_split_controls = allow;
        self
    }

    pub fn allow_close(mut self, allow: bool) -> Self {
        self.allow_close = allow;
        self
    }

    pub fn allow_drag_docking(mut self, allow: bool) -> Self {
        self.allow_drag_docking = allow;
        self
    }

    pub fn allow_tear_off(mut self, allow: bool) -> Self {
        self.allow_tear_off = allow;
        self
    }

    pub fn on_tear_off(
        mut self,
        handler: impl Fn(PanelId, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.allow_tear_off = true;
        self.on_tear_off = Some(Arc::new(handler));
        self
    }

    pub fn empty_label(mut self, label: impl Into<SharedString>) -> Self {
        self.empty_label = label.into();
        self
    }
}

impl Styled for DockArea {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for DockArea {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let style = std::mem::take(&mut self.style);
        let root = div()
            .size_full()
            .min_w_0()
            .min_h_0()
            .child(split_render::render_dock_root(self, window, cx));
        refine_style(root, &style)
    }
}
