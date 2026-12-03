//! Command palette dialog matching `shadcn/ui` v4 (`registry/new-york-v4/ui/command.tsx`).

use std::sync::Arc;

use anthos_core::{refine_style, ActiveTheme, ControlSize, StyledExt as _};
use anthos_icons::{Icon, Lucide};
use anthos_primitives::roving::{move_index, nav_key, NavKey, Orientation};
use anthos_primitives::{child_id, slot_id, Controllable, ModalLayout, ModalPortal};
use anthos_text::Input;
use gpui::{
    div, prelude::*, px, AnyElement, App, ElementId, IntoElement, KeyDownEvent, RenderOnce,
    SharedString, StyleRefinement, Styled, Window,
};

use crate::kbd::Kbd;

pub struct CommandAction {
    pub icon: Option<Lucide>,
    pub label: SharedString,
    pub shortcut: Option<SharedString>,
}

#[derive(IntoElement)]
pub struct CommandDialog {
    id: ElementId,
    style: StyleRefinement,
    open: Option<bool>,
    default_open: bool,
    trigger: Option<AnyElement>,
    actions: Vec<CommandAction>,
    on_close: Option<Arc<dyn Fn(&mut Window, &mut App) + 'static>>,
    on_open_change: Option<Arc<dyn Fn(bool, &mut Window, &mut App) + 'static>>,
    on_select: Option<Arc<dyn Fn(usize, &mut Window, &mut App) + 'static>>,
}

impl CommandDialog {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            style: StyleRefinement::default(),
            open: None,
            default_open: false,
            trigger: None,
            actions: Vec::new(),
            on_close: None,
            on_open_change: None,
            on_select: None,
        }
    }

    pub fn open(mut self, open: bool) -> Self {
        self.open = Some(open);
        self
    }

    pub fn default_open(mut self, default_open: bool) -> Self {
        self.default_open = default_open;
        self
    }

    pub fn trigger(mut self, trigger: impl IntoElement) -> Self {
        self.trigger = Some(trigger.into_any_element());
        self
    }

    pub fn action(
        mut self,
        icon: Lucide,
        label: impl Into<SharedString>,
        shortcut: Option<&str>,
    ) -> Self {
        self.actions.push(CommandAction {
            icon: Some(icon),
            label: label.into(),
            shortcut: shortcut.map(|s| s.into()),
        });
        self
    }

    pub fn action_simple(
        mut self,
        label: impl Into<SharedString>,
        shortcut: Option<&str>,
    ) -> Self {
        self.actions.push(CommandAction {
            icon: None,
            label: label.into(),
            shortcut: shortcut.map(|s| s.into()),
        });
        self
    }

    pub fn on_close(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_close = Some(Arc::new(handler));
        self
    }

    pub fn on_open_change(
        mut self,
        handler: impl Fn(bool, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_open_change = Some(Arc::new(handler));
        self
    }

    pub fn on_select(mut self, handler: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Arc::new(handler));
        self
    }
}

impl Styled for CommandDialog {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for CommandDialog {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme().clone();
        let state = Controllable::new(
            slot_id(&self.id, "open"),
            self.open,
            self.default_open,
            window,
            cx,
        );
        let is_open = state.get();
        let setter = state.setter();

        let on_close = self.on_close;
        let on_open_ext = self.on_open_change;
        let emit_open: Arc<dyn Fn(bool, &mut Window, &mut App) + 'static> = Arc::new(
            move |next: bool, win: &mut Window, app: &mut App| {
                setter(next, app);
                if !next {
                    if let Some(ref close) = on_close {
                        close(win, app);
                    }
                }
                if let Some(ref cb) = on_open_ext {
                    cb(next, win, app);
                }
            },
        );
        let emit_trig = emit_open.clone();

        let search_state = window.use_keyed_state(
            slot_id(&self.id, "search_query"),
            cx,
            |_, _| String::new(),
        );
        let query = search_state.read(cx).clone();

        let hi_state = window.use_keyed_state(slot_id(&self.id, "hi_idx"), cx, |_, _| 0usize);
        let focus = window
            .use_keyed_state(slot_id(&self.id, "focus"), cx, |_, cx| cx.focus_handle())
            .read(cx)
            .clone();

        let cmd_outer_id = self.id.clone();
        let cmd_id = self.id.clone();
        let style = self.style;
        let actions = self.actions;
        let on_select = self.on_select;
        let close_fn = emit_open.clone();

        let portal = ModalPortal::new(self.id)
            .open(is_open)
            .layout(ModalLayout::Centered)
            .priority(100)
            .on_open_change_arc(Some(emit_open))
            .content(move |_win, app| {
                let q_lower = query.trim().to_lowercase();
                let filtered: Vec<(usize, CommandAction)> = actions
                    .into_iter()
                    .enumerate()
                    .filter(|(_, act)| {
                        q_lower.is_empty() || act.label.to_lowercase().contains(&q_lower)
                    })
                    .collect();

                let count = filtered.len();
                let hi = (*hi_state.read(app)).min(count.saturating_sub(1));
                let active_orig_idx = filtered.get(hi).map(|(orig, _)| *orig);
                let has_query = !query.is_empty();
                let s_state = search_state.clone();
                let s_clear = search_state.clone();
                let hi_reset = hi_state.clone();
                let hi_clear = hi_state.clone();
                let hi_key = hi_state.clone();
                let close_btn_fn = close_fn.clone();
                let close_key_fn = close_fn.clone();
                let select_key_fn = on_select.clone();

                let panel = div()
                    .id(slot_id(&cmd_id, "panel"))
                    .track_focus(&focus)
                    .on_key_down(move |ev: &KeyDownEvent, win, cx| {
                        let key = ev.keystroke.key.as_str();
                        if key == "escape" {
                            cx.stop_propagation();
                            close_key_fn(false, win, cx);
                            return;
                        }
                        if let Some(intent) = nav_key(&ev.keystroke.key, Orientation::Vertical) {
                            match intent {
                                NavKey::Next | NavKey::Prev | NavKey::First | NavKey::Last => {
                                    if let Some(next_i) =
                                        move_index(Some(hi), count, intent, true, |_| false)
                                    {
                                        cx.stop_propagation();
                                        hi_key.update(cx, |v, app| {
                                            *v = next_i;
                                            app.notify();
                                        });
                                    }
                                }
                                NavKey::Activate => {
                                    if let Some(orig_idx) = active_orig_idx {
                                        cx.stop_propagation();
                                        if let Some(ref cb) = select_key_fn {
                                            cb(orig_idx, win, cx);
                                        }
                                        close_key_fn(false, win, cx);
                                    }
                                }
                            }
                        }
                    })
                    .flex()
                    .flex_col()
                    .w(px(520.0))
                    .max_w_full()
                    .rounded(theme.radius_lg())
                    .border_1()
                    .border_color(theme.border)
                    .bg(theme.popover)
                    .text_color(theme.popover_foreground)
                    .elevation_lg()
                    .overflow_hidden()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_3()
                            .px_4()
                            .py_2()
                            .border_b_1()
                            .border_color(theme.border)
                            .child(
                                Icon::new(Lucide::Search)
                                    .size(px(16.0))
                                    .color(theme.muted_foreground),
                            )
                            .child(
                                div().flex_1().child(
                                    Input::new(slot_id(&cmd_id, "search_input"))
                                        .value(query)
                                        .size(ControlSize::Sm)
                                        .chromeless(true)
                                        .text_size(px(13.5))
                                        .placeholder("Type a command or search...")
                                        .on_change(move |new_val, _w, cx| {
                                            hi_reset.update(cx, |v, _| *v = 0);
                                            s_state.update(cx, |q, cx| {
                                                *q = new_val;
                                                cx.notify();
                                            });
                                        }),
                                ),
                            )
                            .when(has_query, |d| {
                                d.child(
                                    div()
                                        .id(slot_id(&cmd_id, "clear_btn"))
                                        .size(px(22.0))
                                        .rounded(theme.radius_full())
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .hover(|s| s.bg(theme.accent))
                                        .on_click(move |_ev, _w, cx| {
                                            hi_clear.update(cx, |v, _| *v = 0);
                                            s_clear.update(cx, |q, cx| {
                                                q.clear();
                                                cx.notify();
                                            });
                                        })
                                        .child(
                                            Icon::new(Lucide::X)
                                                .size(px(13.0))
                                                .color(theme.muted_foreground),
                                        ),
                                )
                            })
                            .child(
                                div()
                                    .id(slot_id(&cmd_id, "esc_btn"))
                                    .px_2()
                                    .py_0p5()
                                    .rounded(theme.radius_xs())
                                    .text_xs()
                                    .text_color(theme.muted_foreground)
                                    .hover(|s| s.text_color(theme.foreground))
                                    .on_click(move |_ev, w, app| close_btn_fn(false, w, app))
                                    .child(Kbd::new("ESC")),
                            ),
                    )
                    .child(
                        div()
                            .id(slot_id(&cmd_id, "results"))
                            .role(gpui::Role::ListBox)
                            .flex()
                            .flex_col()
                            .max_h(px(320.0))
                            .overflow_y_scroll()
                            .on_scroll(|_, _, cx| cx.stop_propagation())
                            .p_1p5()
                            .gap_0p5()
                            .when(filtered.is_empty(), |this| {
                                this.child(
                                    div()
                                        .py_8()
                                        .text_center()
                                        .text_sm()
                                        .text_color(theme.muted_foreground)
                                        .child("No results found."),
                                )
                            })
                            .children(filtered.into_iter().enumerate().map(|(vis_idx, (orig_idx, act))| {
                                let select_fn = on_select.clone();
                                let close_pick = close_fn.clone();
                                let shortcut = act.shortcut;
                                let is_hi = vis_idx == hi;

                                let item_label = act.label.clone();

                                div()
                                    .id(child_id(&cmd_id, "cmd_item", orig_idx))
                                    .role(gpui::Role::ListBoxOption)
                                    .aria_label(item_label)
                                    .aria_selected(is_hi)
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .px_3()
                                    .py_2()
                                    .rounded(theme.radius_sm())
                                    .when(is_hi, |d| d.bg(theme.accent).text_color(theme.accent_foreground))
                                    .hover(|s| {
                                        s.bg(theme.accent).text_color(theme.accent_foreground)
                                    })
                                    .on_click(move |_ev, window, app| {
                                        if let Some(ref cb) = select_fn {
                                            cb(orig_idx, window, app);
                                        }
                                        close_pick(false, window, app);
                                    })
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap_3()
                                            .children(act.icon.map(|icon| {
                                                Icon::new(icon)
                                                    .size(px(16.0))
                                                    .color(theme.muted_foreground)
                                            }))
                                            .child(
                                                div()
                                                    .text_sm()
                                                    .font_weight(gpui::FontWeight::MEDIUM)
                                                    .text_color(theme.popover_foreground)
                                                    .child(act.label),
                                            ),
                                    )
                                    .children(shortcut.map(Kbd::new))
                            })),
                    );
                refine_style(panel, &style)
            });

        if let Some(trig) = self.trigger {
            div()
                .id(slot_id(&cmd_outer_id, "host"))
                .child(
                    div()
                        .id(slot_id(&cmd_outer_id, "trigger"))
                        .on_click(move |_, w, app| emit_trig(true, w, app))
                        .child(trig),
                )
                .child(portal)
                .into_any_element()
        } else {
            portal.into_any_element()
        }
    }
}
