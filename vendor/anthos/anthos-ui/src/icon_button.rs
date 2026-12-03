//! Accessible square icon-only button (`IconButton`) requiring an AccessKit label and
//! pairing hover tooltip + keyboard shortcut hints automatically.

use std::sync::Arc;

use anthos_core::{
    is_focus_visible, refine_style, shadow_xs, ActiveTheme, ControlSize, Disableable,
    InteractionState, Selectable, Sizable, StyledExt as _, WidgetStatus,
};
use anthos_icons::{Icon, IconSource};
use anthos_primitives::slot_id;
use gpui::{
    div, prelude::*, px, App, ClickEvent, ElementId, FocusHandle, IntoElement, KeyDownEvent,
    RenderOnce, Role, SharedString, StyleRefinement, Styled, Window,
};

use crate::button::ButtonVariant;
use crate::tooltip::Tooltip;

/// Accessible square icon action button whose `label` is mandatory for screen readers
/// (`Role::Button` + `.aria_label(...)`), `HeadlessApp::click_button`, and hover tooltips.
#[derive(IntoElement)]
pub struct IconButton {
    id: ElementId,
    style: StyleRefinement,
    icon: IconSource,
    label: SharedString,
    variant: ButtonVariant,
    size: ControlSize,
    active: bool,
    disabled: bool,
    show_tooltip: bool,
    shortcut: Option<SharedString>,
    focus_handle: Option<FocusHandle>,
    on_click: Option<Arc<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>>,
}

impl IconButton {
    pub fn new(
        id: impl Into<ElementId>,
        icon: impl Into<IconSource>,
        label: impl Into<SharedString>,
    ) -> Self {
        Self {
            id: id.into(),
            style: StyleRefinement::default(),
            icon: icon.into(),
            label: label.into(),
            variant: ButtonVariant::Ghost,
            size: ControlSize::Md,
            active: false,
            disabled: false,
            show_tooltip: true,
            shortcut: None,
            focus_handle: None,
            on_click: None,
        }
    }

    pub fn variant(mut self, variant: ButtonVariant) -> Self {
        self.variant = variant;
        self
    }

    pub fn active(mut self, active: bool) -> Self {
        self.active = active;
        self
    }

    pub fn tooltip(mut self, enabled: bool) -> Self {
        self.show_tooltip = enabled;
        self
    }

    pub fn shortcut(mut self, hint: impl Into<SharedString>) -> Self {
        self.shortcut = Some(hint.into());
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn track_focus(mut self, handle: &FocusHandle) -> Self {
        self.focus_handle = Some(handle.clone());
        self
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Arc::new(handler));
        self
    }
}

impl Styled for IconButton {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl Sizable for IconButton {
    fn with_control_size(mut self, size: ControlSize) -> Self {
        self.size = size;
        self
    }
}

impl Disableable for IconButton {
    fn with_disabled(self, disabled: bool) -> Self {
        self.disabled(disabled)
    }
}

impl Selectable for IconButton {
    fn with_selected(self, selected: bool) -> Self {
        self.active(selected)
    }
}

impl RenderOnce for IconButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme().clone();
        let (box_px, icon_px) = match self.size {
            ControlSize::Xs => (px(24.0), px(13.0)),
            ControlSize::Sm => (px(28.0), px(14.5)),
            ControlSize::Md => (px(32.0), px(16.0)),
            ControlSize::Lg => (px(36.0), px(18.0)),
        };

        let focus = self.focus_handle.unwrap_or_else(|| {
            window
                .use_keyed_state(slot_id(&self.id, "focus"), cx, |_, cx| cx.focus_handle())
                .read(cx)
                .clone()
        });
        let is_focused = !self.disabled && is_focus_visible(&focus, window);

        let effective_variant = if self.active && self.variant == ButtonVariant::Ghost {
            ButtonVariant::Secondary
        } else {
            self.variant
        };

        let (bg, fg, border_col, hover_bg, has_border, has_shadow) = match effective_variant {
            ButtonVariant::Default => (
                theme.primary,
                theme.primary_foreground,
                theme.primary,
                theme.primary.opacity(0.90),
                false,
                true,
            ),
            ButtonVariant::Secondary => (
                theme.secondary,
                theme.secondary_foreground,
                theme.border,
                theme.secondary.opacity(0.80),
                false,
                false,
            ),
            ButtonVariant::Outline => (
                theme.input_surface(),
                theme.foreground,
                theme.effective_border(),
                theme.input_surface_hover(),
                true,
                true,
            ),
            ButtonVariant::Ghost => (
                gpui::transparent_black(),
                theme.foreground,
                theme.border,
                theme.ghost_hover(),
                false,
                false,
            ),
            ButtonVariant::Destructive => {
                let surface = theme.destructive_surface();
                (
                    surface,
                    theme.destructive_foreground,
                    surface,
                    surface.opacity(0.90),
                    false,
                    true,
                )
            }
            ButtonVariant::Link => (
                gpui::transparent_black(),
                theme.primary,
                theme.border,
                theme.ghost_hover(),
                false,
                false,
            ),
        };

        let status = WidgetStatus::idle()
            .with_interaction(if self.disabled {
                InteractionState::Disabled
            } else {
                InteractionState::Idle
            })
            .selected(self.active)
            .focused(is_focused);

        let mut btn = div()
            .id(self.id.clone())
            .role(Role::Button)
            .aria_label(self.label.clone())
            .aria_selected(self.active)
            .w(box_px)
            .h(box_px)
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .rounded(theme.control_radius(theme.radius_md()))
            .bg(bg)
            .text_color(fg)
            .when(has_border, |d| d.border_1().border_color(border_col))
            .when(has_shadow && theme.profile.shadow_strength() > 0.0, |d| {
                d.shadow(shadow_xs())
            })
            .disabled_style(status.is_disabled())
            .focus_ring(&theme, is_focused)
            .child(Icon::new(self.icon).size(icon_px).color(fg));

        if self.disabled {
            btn = btn.cursor_not_allowed();
        } else {
            let on_click = self.on_click.clone();
            let on_key = self.on_click;
            btn = btn
                .track_focus(&focus)
                .hover(move |s| s.bg(hover_bg))
                .active(|s| s.opacity(0.90))
                .when_some(on_click, |d, handler| {
                    d.on_click(move |ev, win, app| handler(ev, win, app))
                })
                .when_some(on_key, |d, handler| {
                    d.on_key_down(move |ev: &KeyDownEvent, win, app| {
                        let k = ev.keystroke.key.as_str();
                        if k == "enter" || k == "space" {
                            app.stop_propagation();
                            handler(&ClickEvent::default(), win, app);
                        }
                    })
                });
        }

        let styled_btn = refine_style(btn, &self.style);
        if self.show_tooltip && !self.disabled {
            let tip_text = match &self.shortcut {
                Some(sc) => SharedString::from(format!("{} ({})", self.label, sc)),
                None => self.label,
            };
            let tip_id = slot_id(&self.id, "tip");
            Tooltip::new(tip_id, tip_text)
                .trigger(styled_btn)
                .into_any_element()
        } else {
            styled_btn.into_any_element()
        }
    }
}
