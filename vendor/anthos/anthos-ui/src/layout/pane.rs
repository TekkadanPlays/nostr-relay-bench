//! Edge-to-edge architectural workspace primitives (`Pane`, `SplitPane`) designed to eliminate
//! SaaS card-soup by joining regions seamlessly with hairline borders instead of outer card frames.

use std::sync::Arc;

use anthos_base::resolve_viewport;
use anthos_core::{refine_style, ActiveTheme, Space};
use anthos_primitives::slot_id;
use anthos_scroll::SmoothScrollState;
use gpui::{
    div, prelude::*, px, AnyElement, App, ElementId, Entity, FontWeight, IntoElement,
    ParentElement, RenderOnce, SharedString, StyleRefinement, Styled, Window,
};

use crate::resizable::{
    ResizableHandle, ResizableOrientation, ResizablePanel, ResizablePanelGroup,
};
use crate::scroll_area::ScrollArea;

/// Semantic backdrop tone for a flush workspace [`Pane`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PaneTone {
    #[default]
    Base,
    Sunken,
    Sidebar,
    Elevated,
}

/// Edge-to-edge full-bleed workspace region (`size_full()`, hairline dividers, zero outer rounding
/// or card margins) with optional flush header, scrollable body, and footer.
#[derive(IntoElement)]
pub struct Pane {
    id: ElementId,
    style: StyleRefinement,
    tone: PaneTone,
    border_left: bool,
    border_right: bool,
    border_top: bool,
    border_bottom: bool,
    body_padding: Space,
    body_gap: Space,
    header_title: Option<SharedString>,
    header_leading: Option<AnyElement>,
    header_trailing: Option<AnyElement>,
    footer: Option<AnyElement>,
    scroll_state: Option<Entity<SmoothScrollState>>,
    children: Vec<AnyElement>,
}

impl Pane {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            style: StyleRefinement::default(),
            tone: PaneTone::Base,
            border_left: false,
            border_right: false,
            border_top: false,
            border_bottom: false,
            body_padding: Space::None,
            body_gap: Space::None,
            header_title: None,
            header_leading: None,
            header_trailing: None,
            footer: None,
            scroll_state: None,
            children: Vec::new(),
        }
    }

    pub fn tone(mut self, tone: PaneTone) -> Self {
        self.tone = tone;
        self
    }

    pub fn border_left(mut self, enabled: bool) -> Self {
        self.border_left = enabled;
        self
    }

    pub fn border_right(mut self, enabled: bool) -> Self {
        self.border_right = enabled;
        self
    }

    pub fn border_top(mut self, enabled: bool) -> Self {
        self.border_top = enabled;
        self
    }

    pub fn border_bottom(mut self, enabled: bool) -> Self {
        self.border_bottom = enabled;
        self
    }

    pub fn body_padding(mut self, padding: Space) -> Self {
        self.body_padding = padding;
        self
    }

    pub fn body_gap(mut self, gap: Space) -> Self {
        self.body_gap = gap;
        self
    }

    pub fn header_title(mut self, title: impl Into<SharedString>) -> Self {
        self.header_title = Some(title.into());
        self
    }

    pub fn header_leading(mut self, leading: impl IntoElement) -> Self {
        self.header_leading = Some(leading.into_any_element());
        self
    }

    pub fn header_trailing(mut self, trailing: impl IntoElement) -> Self {
        self.header_trailing = Some(trailing.into_any_element());
        self
    }

    pub fn footer(mut self, footer: impl IntoElement) -> Self {
        self.footer = Some(footer.into_any_element());
        self
    }

    pub fn scroll_with(mut self, scroll_state: &Entity<SmoothScrollState>) -> Self {
        self.scroll_state = Some(scroll_state.clone());
        self
    }

    pub fn child(mut self, child: impl IntoElement) -> Self {
        self.children.push(child.into_any_element());
        self
    }
}

impl Styled for Pane {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl ParentElement for Pane {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for Pane {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme().clone();
        let border_col = theme.effective_border();
        let bg_col = match self.tone {
            PaneTone::Base => theme.background,
            PaneTone::Sunken => theme.surface_sunken(),
            PaneTone::Sidebar => theme.sidebar,
            PaneTone::Elevated => theme.card,
        };

        let mut root = div()
            .id(self.id.clone())
            .size_full()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .bg(bg_col)
            .when(self.border_left, |d| d.border_l_1().border_color(border_col))
            .when(self.border_right, |d| d.border_r_1().border_color(border_col))
            .when(self.border_top, |d| d.border_t_1().border_color(border_col))
            .when(self.border_bottom, |d| d.border_b_1().border_color(border_col));

        if self.header_title.is_some()
            || self.header_leading.is_some()
            || self.header_trailing.is_some()
        {
            let mut hdr = div()
                .id(slot_id(&self.id, "hdr"))
                .w_full()
                .min_w_0()
                .h(px(36.0))
                .flex_shrink_0()
                .px_3()
                .flex()
                .items_center()
                .justify_between()
                .gap(theme.space(Space::Sm))
                .border_b_1()
                .border_color(border_col);

            let mut left = div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .gap(theme.space(Space::Sm));
            if let Some(lead) = self.header_leading {
                left = left.child(div().flex_shrink_0().child(lead));
            }
            if let Some(title) = self.header_title {
                left = left.child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.foreground)
                        .child(title),
                );
            }
            hdr = hdr.child(left);
            if let Some(trail) = self.header_trailing {
                hdr = hdr.child(div().flex_shrink_0().flex().items_center().gap_1().child(trail));
            }
            root = root.child(hdr);
        }

        let pad_px = theme.space(self.body_padding);
        let gap_px = theme.space(self.body_gap);
        let body = if let Some(ref scroll_state) = self.scroll_state {
            ScrollArea::new(slot_id(&self.id, "scroll"))
                .chromeless(true)
                .scroll_state(scroll_state)
                .size_full()
                .child(
                    div()
                        .w_full()
                        .min_w_0()
                        .p(pad_px)
                        .flex()
                        .flex_col()
                        .gap(gap_px)
                        .children(self.children),
                )
                .into_any_element()
        } else {
            div()
                .flex_1()
                .min_w_0()
                .min_h_0()
                .w_full()
                .p(pad_px)
                .flex()
                .flex_col()
                .gap(gap_px)
                .children(self.children)
                .into_any_element()
        };
        root = root.child(div().flex_1().min_w_0().min_h_0().flex().flex_col().child(body));

        if let Some(footer) = self.footer {
            root = root.child(
                div()
                    .w_full()
                    .min_w_0()
                    .flex_shrink_0()
                    .border_t_1()
                    .border_color(border_col)
                    .child(footer),
            );
        }

        refine_style(root, &self.style)
    }
}

/// Ergonomic flush 2-pane resizable split layout (`SplitPane::horizontal` / `SplitPane::vertical`)
/// supporting collapsible secondary panes (`secondary_collapsed`).
#[derive(IntoElement)]
pub struct SplitPane {
    id: ElementId,
    style: StyleRefinement,
    orientation: ResizableOrientation,
    primary: AnyElement,
    secondary: AnyElement,
    ratio: f32,
    min_primary: f32,
    min_secondary: f32,
    with_handle: bool,
    secondary_collapsed: bool,
    responsive_stack: bool,
    on_resize: Option<Arc<dyn Fn(f32, &mut Window, &mut App) + 'static>>,
}

impl SplitPane {
    pub fn horizontal(
        id: impl Into<ElementId>,
        primary: impl IntoElement,
        secondary: impl IntoElement,
    ) -> Self {
        Self::new(id, ResizableOrientation::Horizontal, primary, secondary, true)
    }

    pub fn vertical(
        id: impl Into<ElementId>,
        primary: impl IntoElement,
        secondary: impl IntoElement,
    ) -> Self {
        Self::new(id, ResizableOrientation::Vertical, primary, secondary, false)
    }

    fn new(
        id: impl Into<ElementId>,
        orientation: ResizableOrientation,
        primary: impl IntoElement,
        secondary: impl IntoElement,
        responsive_stack: bool,
    ) -> Self {
        Self {
            id: id.into(),
            style: StyleRefinement::default(),
            orientation,
            primary: primary.into_any_element(),
            secondary: secondary.into_any_element(),
            ratio: 0.70,
            min_primary: 0.20,
            min_secondary: 0.15,
            with_handle: false,
            secondary_collapsed: false,
            responsive_stack,
            on_resize: None,
        }
    }

    pub fn responsive_stack(mut self, enabled: bool) -> Self {
        self.responsive_stack = enabled;
        self
    }

    pub fn ratio(mut self, ratio: f32) -> Self {
        self.ratio = ratio.clamp(0.15, 0.85);
        self
    }

    pub fn min_primary(mut self, min_primary: f32) -> Self {
        self.min_primary = min_primary.clamp(0.05, 0.45);
        self
    }

    pub fn min_secondary(mut self, min_secondary: f32) -> Self {
        self.min_secondary = min_secondary.clamp(0.05, 0.45);
        self
    }

    pub fn with_handle(mut self, with_handle: bool) -> Self {
        self.with_handle = with_handle;
        self
    }

    pub fn secondary_collapsed(mut self, collapsed: bool) -> Self {
        self.secondary_collapsed = collapsed;
        self
    }

    pub fn on_resize(
        mut self,
        handler: impl Fn(f32, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_resize = Some(Arc::new(handler));
        self
    }
}

impl Styled for SplitPane {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for SplitPane {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        if self.secondary_collapsed {
            let solo = div()
                .id(self.id)
                .size_full()
                .min_w_0()
                .min_h_0()
                .flex()
                .flex_col()
                .child(self.primary);
            return refine_style(solo, &self.style).into_any_element();
        }

        let effective_orientation = if self.responsive_stack
            && self.orientation == ResizableOrientation::Horizontal
            && resolve_viewport(window, cx).class.is_compact()
        {
            ResizableOrientation::Vertical
        } else {
            self.orientation
        };

        let primary_id = slot_id(&self.id, "primary");
        let secondary_id = slot_id(&self.id, "secondary");
        let handle_id = slot_id(&self.id, "handle");
        let secondary_pct = (1.0 - self.ratio).clamp(0.15, 0.85);

        let mut handle = ResizableHandle::new(handle_id)
            .with_handle(self.with_handle)
            .orientation(effective_orientation);
        if let Some(cb) = self.on_resize {
            handle = handle.on_drag(move |r, win, app| cb(r, win, app));
        }

        let mut group = ResizablePanelGroup::new(self.id)
            .frameless(true)
            .orientation(effective_orientation)
            .size_full()
            .child(
                ResizablePanel::new(primary_id)
                    .default_size(self.ratio)
                    .min_size(self.min_primary)
                    .child(self.primary),
            )
            .child(handle)
            .child(
                ResizablePanel::new(secondary_id)
                    .default_size(secondary_pct)
                    .min_size(self.min_secondary)
                    .child(self.secondary),
            );
        *group.style() = self.style;
        group.into_any_element()
    }
}
