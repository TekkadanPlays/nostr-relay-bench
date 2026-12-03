//! Panewide OS external file-drop wrapper (`FileDropArea`) accepting desktop file drags
//! without imposing upload-card chrome when idle.

use std::path::PathBuf;
use std::sync::Arc;

use anthos_core::{refine_style, ActiveTheme, StyledExt};
use gpui::{
    div, prelude::*, AnyElement, App, ElementId, ExternalPaths, IntoElement, ParentElement,
    RenderOnce, SharedString, StyleRefinement, Styled, Window,
};

/// Edge-to-edge drop target wrapper around any pane, stage, or workspace view.
#[derive(IntoElement)]
pub struct FileDropArea {
    id: ElementId,
    style: StyleRefinement,
    children: Vec<AnyElement>,
    overlay_label: SharedString,
    disabled: bool,
    on_drop: Option<Arc<dyn Fn(Vec<PathBuf>, &mut Window, &mut App) + 'static>>,
}

impl FileDropArea {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            style: StyleRefinement::default(),
            children: Vec::new(),
            overlay_label: "Drop files here".into(),
            disabled: false,
            on_drop: None,
        }
    }

    pub fn overlay_label(mut self, label: impl Into<SharedString>) -> Self {
        self.overlay_label = label.into();
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn on_drop(
        mut self,
        handler: impl Fn(Vec<PathBuf>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_drop = Some(Arc::new(handler));
        self
    }
}

impl Styled for FileDropArea {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl ParentElement for FileDropArea {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for FileDropArea {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme().clone();
        let disabled = self.disabled;
        let on_drop_cb = self.on_drop;
        let primary = theme.primary;
        let radius = theme.radius_lg();
        let _label = &self.overlay_label;

        let root = div()
            .id(self.id)
            .relative()
            .size_full()
            .min_w_0()
            .flex()
            .flex_col()
            .disabled_style(disabled)
            .when(!disabled, |d| {
                d.drag_over::<ExternalPaths>(move |s, _, _, _| {
                    s.border_1()
                        .border_dashed()
                        .border_color(primary)
                        .rounded(radius)
                        .bg(primary.opacity(0.06))
                })
                .when_some(on_drop_cb, |el, cb| {
                    el.on_drop::<ExternalPaths>(move |paths, win, app| {
                        cb(paths.paths().to_vec(), win, app);
                    })
                })
            })
            .children(self.children);

        refine_style(root, &self.style)
    }
}
