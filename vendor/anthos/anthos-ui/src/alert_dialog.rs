//! AlertDialog matching `shadcn/ui` v4 (`registry/new-york-v4/ui/alert-dialog.tsx`),
//! composed cleanly over [`ModalShell`].

use std::sync::Arc;

use anthos_core::{ActiveTheme, Space};
use anthos_primitives::{slot_id, Controllable, ModalLayout};
use gpui::{
    div, prelude::*, px, AnyElement, App, ClickEvent, ElementId, IntoElement, RenderOnce,
    SharedString, StyleRefinement, Styled, Window,
};

use crate::button::{Button, ButtonVariant};
use crate::modal_shell::ModalShell;

#[derive(IntoElement)]
pub struct AlertDialog {
    id: ElementId,
    style: StyleRefinement,
    title: SharedString,
    description: Option<SharedString>,
    content: Option<AnyElement>,
    trigger: Option<AnyElement>,
    confirm_label: SharedString,
    cancel_label: SharedString,
    is_destructive: bool,
    dismiss_on_backdrop: bool,
    open: Option<bool>,
    default_open: Option<bool>,
    on_confirm: Option<Arc<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>>,
    on_cancel: Option<Arc<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>>,
    on_open_change: Option<Arc<dyn Fn(bool, &mut Window, &mut App) + 'static>>,
}

impl AlertDialog {
    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            style: StyleRefinement::default(),
            title: title.into(),
            description: None,
            content: None,
            trigger: None,
            confirm_label: "Continue".into(),
            cancel_label: "Cancel".into(),
            is_destructive: true,
            dismiss_on_backdrop: true,
            open: None,
            default_open: None,
            on_confirm: None,
            on_cancel: None,
            on_open_change: None,
        }
    }

    pub fn description(mut self, desc: impl Into<SharedString>) -> Self {
        self.description = Some(desc.into());
        self
    }

    pub fn child(mut self, child: impl IntoElement) -> Self {
        self.content = Some(child.into_any_element());
        self
    }

    pub fn trigger(mut self, trigger: impl IntoElement) -> Self {
        self.trigger = Some(trigger.into_any_element());
        self
    }

    pub fn default_open(mut self, default_open: bool) -> Self {
        self.default_open = Some(default_open);
        self
    }

    pub fn confirm_label(mut self, label: impl Into<SharedString>) -> Self {
        self.confirm_label = label.into();
        self
    }

    pub fn cancel_label(mut self, label: impl Into<SharedString>) -> Self {
        self.cancel_label = label.into();
        self
    }

    pub fn destructive(mut self, destructive: bool) -> Self {
        self.is_destructive = destructive;
        self
    }

    pub fn dismiss_on_backdrop(mut self, dismiss: bool) -> Self {
        self.dismiss_on_backdrop = dismiss;
        self
    }

    pub fn open(mut self, open: bool) -> Self {
        self.open = Some(open);
        self
    }

    pub fn on_confirm(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_confirm = Some(Arc::new(handler));
        self
    }

    pub fn on_cancel(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_cancel = Some(Arc::new(handler));
        self
    }

    pub fn on_open_change(
        mut self,
        handler: impl Fn(bool, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_open_change = Some(Arc::new(handler));
        self
    }
}

impl Styled for AlertDialog {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for AlertDialog {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let default_open = self.default_open.unwrap_or(self.trigger.is_none());
        let state = Controllable::new(
            slot_id(&self.id, "open"),
            self.open,
            default_open,
            window,
            cx,
        );
        let is_open = state.get();
        let setter = state.setter();
        let setter_confirm = setter.clone();

        let on_cancel_ext = self.on_cancel;
        let on_open_ext = self.on_open_change;
        let on_open_confirm = on_open_ext.clone();
        let emit_open: Arc<dyn Fn(bool, &mut Window, &mut App) + 'static> = Arc::new(
            move |next: bool, win: &mut Window, app: &mut App| {
                setter(next, app);
                if !next {
                    if let Some(ref cancel) = on_cancel_ext {
                        cancel(&ClickEvent::default(), win, app);
                    }
                }
                if let Some(ref cb) = on_open_ext {
                    cb(next, win, app);
                }
            },
        );
        let emit_trig = emit_open.clone();

        let close_cancel = emit_open.clone();
        let cancel_btn = Button::new(slot_id(&self.id, "cancel"), self.cancel_label)
            .variant(ButtonVariant::Outline)
            .on_click(move |_ev, w, app| close_cancel(false, w, app));

        let on_confirm = self.on_confirm;
        let confirm_btn = Button::new(slot_id(&self.id, "confirm"), self.confirm_label)
            .variant(if self.is_destructive {
                ButtonVariant::Destructive
            } else {
                ButtonVariant::Default
            })
            .on_click(move |ev, w, app| {
                if let Some(ref cb) = on_confirm {
                    cb(ev, w, app);
                }
                setter_confirm(false, app);
                if let Some(ref open_cb) = on_open_confirm {
                    open_cb(false, w, app);
                }
            });

        let dlg_id = self.id.clone();
        let mut shell = ModalShell::new(self.id)
            .open(is_open)
            .layout(ModalLayout::Centered)
            .dismiss_on_backdrop(self.dismiss_on_backdrop)
            .show_close_button(false)
            .priority(95)
            .width(px(500.0))
            .title(self.title)
            .on_open_change_arc(Some(emit_open))
            .footer(
                div()
                    .flex()
                    .items_center()
                    .justify_end()
                    .gap(cx.theme().space(Space::Sm))
                    .child(cancel_btn)
                    .child(confirm_btn),
            );

        if let Some(desc) = self.description {
            shell = shell.description(desc);
        }
        if let Some(body) = self.content {
            shell = shell.child(body);
        }
        *shell.style() = self.style;
        if let Some(trig) = self.trigger {
            div()
                .id(slot_id(&dlg_id, "host"))
                .child(
                    div()
                        .id(slot_id(&dlg_id, "trigger"))
                        .on_click(move |_, w, app| emit_trig(true, w, app))
                        .child(trig),
                )
                .child(shell)
                .into_any_element()
        } else {
            shell.into_any_element()
        }
    }
}
