//! Hardware Oklab gradient scrims (`Scrim`) and translucent studio overlay bars (`FloatingHud` / `GlassBar`).

use anthos_core::{popover_shadow, refine_style, ActiveTheme, Space};
use gpui::{
    div, linear_color_stop, linear_gradient, prelude::*, transparent_black, AnyElement, App,
    ColorSpace, ElementId, IntoElement, ParentElement, RenderOnce, StyleRefinement, Styled, Window,
};

/// Orientation of a smooth Oklab directional [`Scrim`] gradient.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ScrimDirection {
    /// Opaque at the bottom edge fading cleanly to transparent upward (angle `0.0`).
    #[default]
    BottomUp,
    /// Opaque at the top edge fading cleanly to transparent downward (angle `180.0`).
    TopDown,
    /// Opaque at the left edge fading cleanly rightward (angle `90.0`).
    LeftRight,
    /// Opaque at the right edge fading cleanly leftward (angle `270.0`).
    RightLeft,
}

impl ScrimDirection {
    const fn angle(self) -> f32 {
        match self {
            Self::BottomUp => 0.0,
            Self::TopDown => 180.0,
            Self::LeftRight => 90.0,
            Self::RightLeft => 270.0,
        }
    }
}

/// Hardware-rendered Oklab gradient scrim keeping foreground text legible over video,
/// 3D canvases, and hero imagery without flat boxy panels.
#[derive(IntoElement)]
pub struct Scrim {
    id: ElementId,
    style: StyleRefinement,
    direction: ScrimDirection,
    strength: f32,
    padding: Space,
    gap: Space,
    children: Vec<AnyElement>,
}

impl Scrim {
    pub fn new(id: impl Into<ElementId>, direction: ScrimDirection) -> Self {
        Self {
            id: id.into(),
            style: StyleRefinement::default(),
            direction,
            strength: 0.78,
            padding: Space::Md,
            gap: Space::Sm,
            children: Vec::new(),
        }
    }

    pub fn bottom(id: impl Into<ElementId>) -> Self {
        Self::new(id, ScrimDirection::BottomUp)
    }

    pub fn top(id: impl Into<ElementId>) -> Self {
        Self::new(id, ScrimDirection::TopDown)
    }

    /// Peak opacity (`0.0..=1.0`, default `0.78`) at the anchoring edge of the scrim.
    pub fn strength(mut self, strength: f32) -> Self {
        self.strength = strength.clamp(0.0, 1.0);
        self
    }

    pub fn padding(mut self, padding: Space) -> Self {
        self.padding = padding;
        self
    }

    pub fn gap(mut self, gap: Space) -> Self {
        self.gap = gap;
        self
    }

    pub fn child(mut self, child: impl IntoElement) -> Self {
        self.children.push(child.into_any_element());
        self
    }
}

impl Styled for Scrim {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl ParentElement for Scrim {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for Scrim {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme().clone();
        let pad_px = theme.space(self.padding);
        let gap_px = theme.space(self.gap);
        let bg = linear_gradient(
            self.direction.angle(),
            linear_color_stop(theme.stage_scrim(self.strength), 0.0),
            linear_color_stop(transparent_black(), 1.0),
        )
        .color_space(ColorSpace::Oklab);

        let root = div()
            .id(self.id)
            .w_full()
            .min_w_0()
            .flex()
            .flex_col()
            .p(pad_px)
            .gap(gap_px)
            .bg(bg)
            .text_color(theme.stage_scrim_foreground())
            .children(self.children);

        refine_style(root, &self.style)
    }
}

/// Translucent floating overlay control bar (e.g. canvas zoom HUD or media transport pill).
#[derive(IntoElement)]
pub struct FloatingHud {
    id: ElementId,
    style: StyleRefinement,
    pill: bool,
    padding: Space,
    gap: Space,
    visible: bool,
    children: Vec<AnyElement>,
}

/// Convenient alias for [`FloatingHud`].
pub type GlassBar = FloatingHud;

impl FloatingHud {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            style: StyleRefinement::default(),
            pill: false,
            padding: Space::Sm,
            gap: Space::Xs,
            visible: true,
            children: Vec::new(),
        }
    }

    pub fn pill(mut self, pill: bool) -> Self {
        self.pill = pill;
        self
    }

    pub fn padding(mut self, padding: Space) -> Self {
        self.padding = padding;
        self
    }

    pub fn gap(mut self, gap: Space) -> Self {
        self.gap = gap;
        self
    }

    pub fn visible(mut self, visible: bool) -> Self {
        self.visible = visible;
        self
    }

    pub fn child(mut self, child: impl IntoElement) -> Self {
        self.children.push(child.into_any_element());
        self
    }
}

impl Styled for FloatingHud {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl ParentElement for FloatingHud {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for FloatingHud {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        if !self.visible {
            return div().id(self.id).size_0().into_any_element();
        }
        let theme = cx.theme().clone();
        let pad_px = theme.space(self.padding);
        let gap_px = theme.space(self.gap);
        let radius = if self.pill {
            theme.radius_full()
        } else {
            theme.control_radius(theme.radius_xl())
        };
        let bg = theme.popover.opacity(if theme.is_dark { 0.86 } else { 0.94 });
        let root = div()
            .id(self.id)
            .flex()
            .flex_row()
            .items_center()
            .p(pad_px)
            .gap(gap_px)
            .rounded(radius)
            .bg(bg)
            .text_color(theme.popover_foreground)
            .border_1()
            .border_color(theme.effective_border())
            .shadow(popover_shadow(
                theme.ring,
                theme.profile.shadow_strength().max(0.45),
            ))
            .children(self.children);

        refine_style(root, &self.style).into_any_element()
    }
}
