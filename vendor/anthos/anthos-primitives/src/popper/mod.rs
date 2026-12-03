//! Floating-content placement and portal primitive (Radix `Popper` + Floating UI):
//! measures actual rendered trigger & floating surface bounds every frame, flips
//! across collision edges, clamps to viewport margins, animates enter/exit via
//! [`Presence`], and manages Escape / outside-click dismissal via [`Layer`].

mod elements;
mod placement;

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use anthos_core::{motion, ActiveTheme};
use gpui::{
    div, prelude::*, px, AnyElement, App, Bounds, ElementId, IntoElement, KeyDownEvent,
    MouseButton, MouseDownEvent, Pixels, RenderOnce, Window,
};

use crate::id::slot_id;
use crate::layer::{is_primary, Layer, LayerStack};
use crate::presence::Presence;

pub(crate) use elements::PopperSurfaceElement;
use elements::PopperRootElement;
pub use placement::{place, Align, Side, WINDOW_MARGIN};

/// High-level headless floating portal (Radix `<Popper>` + `<Presence>` + `<DismissableLayer>`).
#[derive(IntoElement)]
pub struct Popper {
    id: ElementId,
    open: bool,
    full_width: bool,
    side: Side,
    align: Align,
    side_offset: Pixels,
    margin: Pixels,
    priority: usize,
    interactive: bool,
    dismiss_on_outside: bool,
    mobile_sheet: bool,
    trigger: Option<AnyElement>,
    content: Option<Box<dyn FnOnce(&mut Window, &mut App) -> AnyElement>>,
    on_open_change: Option<Arc<dyn Fn(bool, &mut Window, &mut App) + 'static>>,
}

impl Popper {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            open: false,
            full_width: false,
            side: Side::Bottom,
            align: Align::Center,
            side_offset: px(4.0),
            margin: WINDOW_MARGIN,
            priority: 60,
            interactive: true,
            dismiss_on_outside: true,
            mobile_sheet: false,
            trigger: None,
            content: None,
            on_open_change: None,
        }
    }

    pub fn open(mut self, open: bool) -> Self {
        self.open = open;
        self
    }

    /// Stretch the trigger wrapper to `100%` width while keeping `min-width: 0` so narrow
    /// containers truncate cleanly instead of overflowing.
    pub fn full_width(mut self, full_width: bool) -> Self {
        self.full_width = full_width;
        self
    }

    pub fn side(mut self, side: Side) -> Self {
        self.side = side;
        self
    }

    pub fn align(mut self, align: Align) -> Self {
        self.align = align;
        self
    }

    pub fn side_offset(mut self, side_offset: Pixels) -> Self {
        self.side_offset = side_offset;
        self
    }

    pub fn margin(mut self, margin: Pixels) -> Self {
        self.margin = margin;
        self
    }

    pub fn priority(mut self, priority: usize) -> Self {
        self.priority = priority;
        self
    }

    /// Set `false` for non-focus-stealing passive overlays such as `Tooltip`.
    pub fn interactive(mut self, interactive: bool) -> Self {
        self.interactive = interactive;
        self
    }

    pub fn dismiss_on_outside(mut self, dismiss: bool) -> Self {
        self.dismiss_on_outside = dismiss;
        self
    }

    /// When `true` on compact touch viewports, renders interactive popper content inside a
    /// docked bottom sheet (`ModalPortal` + slide transition + handle pill + scrim).
    pub fn mobile_sheet(mut self, mobile_sheet: bool) -> Self {
        self.mobile_sheet = mobile_sheet;
        self
    }

    pub fn trigger(mut self, trigger: impl IntoElement) -> Self {
        self.trigger = Some(trigger.into_any_element());
        self
    }

    /// Lazily build floating content only while mounted (open or exit-animating).
    pub fn content<E: IntoElement>(
        mut self,
        builder: impl FnOnce(&mut Window, &mut App) -> E + 'static,
    ) -> Self {
        self.content = Some(Box::new(move |w, cx| builder(w, cx).into_any_element()));
        self
    }

    /// Provide pre-built floating content element.
    pub fn content_element(mut self, element: impl IntoElement + 'static) -> Self {
        self.content = Some(Box::new(move |_, _| element.into_any_element()));
        self
    }

    pub fn on_open_change(
        mut self,
        handler: impl Fn(bool, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_open_change = Some(Arc::new(handler));
        self
    }

    pub fn on_open_change_arc(
        mut self,
        handler: Option<Arc<dyn Fn(bool, &mut Window, &mut App) + 'static>>,
    ) -> Self {
        self.on_open_change = handler;
        self
    }
}

impl RenderOnce for Popper {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        if self.mobile_sheet && self.interactive {
            let sheet_id = slot_id(&self.id, "mobile_sheet");
            let surf_id = slot_id(&self.id, "mobile_sheet_surface");
            let trigger = self
                .trigger
                .unwrap_or_else(|| div().into_any_element());
            let theme = cx.theme().clone();
            let max_sheet_h = (f32::from(window.viewport_size().height) * 0.78).max(240.0);
            let modal = crate::ModalPortal::new(sheet_id)
                .open(self.open)
                .layout(crate::ModalLayout::Edge(Side::Bottom))
                .priority(self.priority.max(85))
                .on_open_change_arc(self.on_open_change)
                .content(move |win, app| {
                    let inner = match self.content {
                        Some(build) => build(win, app),
                        None => div().into_any_element(),
                    };
                    div()
                        .id(surf_id)
                        .occlude()
                        .w_full()
                        .max_h(px(max_sheet_h))
                        .overflow_hidden()
                        .rounded_tl(px(20.0))
                        .rounded_tr(px(20.0))
                        .bg(theme.popover)
                        .border_t_1()
                        .border_color(theme.border)
                        .pb_4()
                        .flex()
                        .flex_col()
                        .on_mouse_down(MouseButton::Left, |_, _, cx| {
                            cx.stop_propagation();
                        })
                        .child(
                            div()
                                .w_full()
                                .pt_2p5()
                                .pb_1p5()
                                .flex()
                                .justify_center()
                                .child(
                                    div()
                                        .w(px(36.0))
                                        .h(px(4.0))
                                        .rounded_full()
                                        .bg(theme.muted_foreground.opacity(0.35)),
                                ),
                        )
                        .child(
                            div()
                                .w_full()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .px_2()
                                .child(inner),
                        )
                });
            return div()
                .id(self.id)
                .flex()
                .min_w_0()
                .max_w_full()
                .when(self.full_width, |d| d.w_full())
                .child(trigger)
                .child(modal)
                .into_any_element();
        }

        let presence = Presence::new(
            format!("{}::popper", self.id),
            self.open,
            motion::normal(),
            window,
            cx,
        );
        let layer = if self.interactive {
            Some(Layer::new(format!("popper:{}", self.id), self.open, window, cx))
        } else {
            None
        };

        let trigger = self
            .trigger
            .unwrap_or_else(|| div().into_any_element());

        if !presence.is_mounted() {
            return div()
                .id(self.id)
                .flex()
                .min_w_0()
                .max_w_full()
                .when(self.full_width, |d| d.w_full())
                .child(trigger)
                .into_any_element();
        }

        let Some(build_content) = self.content else {
            return div()
                .id(self.id)
                .flex()
                .min_w_0()
                .max_w_full()
                .when(self.full_width, |d| d.w_full())
                .child(trigger)
                .into_any_element();
        };

        let anchor_bounds = Rc::new(Cell::new(Bounds::default()));
        let progress = Rc::new(Cell::new(if self.open { 1.0 } else { 0.0 }));

        let inner_content = build_content(window, cx);
        let mut surface_wrap = div()
            .id(slot_id(&self.id, "popper_surface"))
            .flex()
            .child(inner_content);

        if self.interactive {
            surface_wrap = surface_wrap.occlude();
            if let Some(layer) = layer {
                let on_esc = self.on_open_change.clone();
                let is_open = self.open;
                surface_wrap = surface_wrap
                    .track_focus(&layer.focus)
                    .on_key_down(move |ev: &KeyDownEvent, win, app| {
                        if is_open && ev.keystroke.key == "escape" {
                            app.stop_propagation();
                            if let Some(cb) = on_esc.as_ref() {
                                cb(false, win, app);
                            }
                        }
                    });

                if self.open && self.dismiss_on_outside {
                    let layer_name = layer.name.clone();
                    let anchor_check = anchor_bounds.clone();
                    let on_outside = self.on_open_change.clone();
                    surface_wrap =
                        surface_wrap.on_mouse_down_out(move |ev: &MouseDownEvent, win, app| {
                            if !is_primary(ev) {
                                return;
                            }
                            // Ignore clicks inside the trigger hitbox so the trigger's own
                            // toggle listener cleanly closes without a close-then-reopen race.
                            if anchor_check.get().contains(&ev.position) {
                                return;
                            }
                            if LayerStack::is_topmost(&layer_name, app) {
                                if let Some(cb) = on_outside.as_ref() {
                                    cb(false, win, app);
                                }
                            }
                        });
                }
            }
        }

        let progress_anim = progress.clone();
        let animated_surface = presence.animate(
            surface_wrap,
            motion::ease_out_cubic,
            move |el, t| {
                progress_anim.set(t);
                el.opacity(t)
            },
        );

        let deferred_surface = crate::raise(
            self.priority,
            PopperSurfaceElement {
                anchor_bounds: anchor_bounds.clone(),
                progress,
                side: self.side,
                align: self.align,
                side_offset: self.side_offset,
                margin: self.margin,
                child: animated_surface,
            },
        )
        .into_any_element();

        PopperRootElement {
            id: self.id,
            full_width: self.full_width,
            anchor_bounds,
            trigger,
            deferred_surface,
        }
        .into_any_element()
    }
}
