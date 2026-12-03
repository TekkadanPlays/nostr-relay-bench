//! Rich conversational & document [`Composer`] with auto-grow multiline editing,
//! `Enter` submit vs `Shift+Enter` newline, removable [`ComposerAttachment`] chips,
//! and collision-aware `@mention` / `/slash` trigger completions.

use std::sync::Arc;

use anthos_core::{
    is_focus_visible, refine_style, ActiveTheme, ControlSize, Disableable, Sizable,
    StyledExt as _,
};
use anthos_icons::{Icon, Lucide};
use anthos_primitives::{child_id, slot_id, Align, Popper, Side};
use anthos_text::{input_actions, InputState};
use gpui::{
    div, prelude::*, px, AnyElement, App, Context, ElementId, Entity, EntityInputHandler,
    FocusHandle, FontWeight, IntoElement, KeyDownEvent, MouseButton, RenderOnce, Role,
    SharedString, StyleRefinement, Styled, Window,
};

use crate::attachment::{Attachment, AttachmentSize};
use crate::button::{Button, ButtonSize, ButtonVariant};
use crate::icon_button::IconButton;
use crate::typography::Text;

/// Kind of inline trigger token detected immediately behind the composer cursor.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ComposerTriggerKind {
    Mention,
    Command,
}

impl ComposerTriggerKind {
    pub const fn prefix_char(self) -> char {
        match self {
            Self::Mention => '@',
            Self::Command => '/',
        }
    }
}

/// Active trigger span (`@query` or `/query`) in UTF-8 byte offsets of the buffer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ComposerTrigger {
    pub kind: ComposerTriggerKind,
    pub query: String,
    pub start_byte: usize,
    pub end_byte: usize,
}

/// Suggestion entry displayed inside the [`Composer`] autocomplete [`Popper`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ComposerSuggestion {
    pub id: SharedString,
    pub kind: ComposerTriggerKind,
    pub label: SharedString,
    pub description: Option<SharedString>,
    pub insert_text: SharedString,
    pub icon: Option<Lucide>,
}

impl ComposerSuggestion {
    pub fn mention(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        let lbl: SharedString = label.into();
        let insert = format!("@{} ", lbl.trim_start_matches('@'));
        Self {
            id: id.into(),
            kind: ComposerTriggerKind::Mention,
            label: lbl,
            description: None,
            insert_text: insert.into(),
            icon: Some(Lucide::AtSign),
        }
    }

    pub fn command(
        id: impl Into<SharedString>,
        label: impl Into<SharedString>,
        description: impl Into<SharedString>,
    ) -> Self {
        let lbl: SharedString = label.into();
        let insert = format!("/{} ", lbl.trim_start_matches('/'));
        Self {
            id: id.into(),
            kind: ComposerTriggerKind::Command,
            label: lbl,
            description: Some(description.into()),
            insert_text: insert.into(),
            icon: Some(Lucide::Terminal),
        }
    }

    pub fn description(mut self, desc: impl Into<SharedString>) -> Self {
        self.description = Some(desc.into());
        self
    }

    pub fn insert_text(mut self, text: impl Into<SharedString>) -> Self {
        self.insert_text = text.into();
        self
    }

    pub fn icon(mut self, icon: Lucide) -> Self {
        self.icon = Some(icon);
        self
    }
}

/// Attached file or context chip queued in [`ComposerState`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ComposerAttachment {
    pub id: SharedString,
    pub name: SharedString,
    pub meta: Option<SharedString>,
    pub icon: Lucide,
}

impl ComposerAttachment {
    pub fn new(id: impl Into<SharedString>, name: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            meta: None,
            icon: Lucide::Paperclip,
        }
    }

    pub fn meta(mut self, meta: impl Into<SharedString>) -> Self {
        self.meta = Some(meta.into());
        self
    }

    pub fn icon(mut self, icon: Lucide) -> Self {
        self.icon = icon;
        self
    }
}

/// Payload emitted by [`Composer::on_submit`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ComposerSubmission {
    pub text: String,
    pub attachments: Vec<ComposerAttachment>,
}

/// Detects an active `@mention` or `/slash` token ending at `cursor_byte`.
pub fn detect_composer_trigger(text: &str, cursor_byte: usize) -> Option<ComposerTrigger> {
    let cursor = cursor_byte.min(text.len());
    if !text.is_char_boundary(cursor) {
        return None;
    }
    let prefix = &text[..cursor];
    let token_start = prefix
        .char_indices()
        .rev()
        .take_while(|&(_, ch)| !ch.is_whitespace())
        .last()
        .map(|(idx, _)| idx)?;
    let token = &prefix[token_start..];
    let mut chars = token.chars();
    let kind = match chars.next()? {
        '@' => ComposerTriggerKind::Mention,
        '/' => ComposerTriggerKind::Command,
        _ => return None,
    };
    let query = chars.as_str().to_string();
    Some(ComposerTrigger {
        kind,
        query,
        start_byte: token_start,
        end_byte: cursor,
    })
}

/// Splices `replacement` across `trigger.start_byte..trigger.end_byte`, returning the new text and caret byte.
pub fn apply_composer_suggestion(
    text: &str,
    trigger: &ComposerTrigger,
    replacement: &str,
) -> (String, usize) {
    let start = trigger.start_byte.min(text.len());
    let end = trigger.end_byte.min(text.len()).max(start);
    let mut out = String::with_capacity(text.len() - (end - start) + replacement.len());
    out.push_str(&text[..start]);
    out.push_str(replacement);
    let next_caret = out.len();
    out.push_str(&text[end..]);
    (out, next_caret)
}

/// Persistent state entity for a [`Composer`], managing its underlying [`InputState`],
/// queued attachments, and active `@mention` / `/slash` completion state.
pub struct ComposerState {
    pub focus_handle: FocusHandle,
    pub input: Entity<InputState>,
    pub attachments: Vec<ComposerAttachment>,
    pub dismissed_trigger_start: Option<usize>,
    pub highlighted_idx: usize,
}

impl ComposerState {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let focus_handle = cx.focus_handle();
        let input = cx.new(|cx| {
            let mut s = InputState::new(cx);
            s.multiline = true;
            s.min_rows = 1;
            s
        });
        Self {
            focus_handle,
            input,
            attachments: Vec::new(),
            dismissed_trigger_start: None,
            highlighted_idx: 0,
        }
    }

    pub fn with_placeholder(self, placeholder: impl Into<SharedString>, cx: &mut App) -> Self {
        let ph = placeholder.into();
        self.input.update(cx, |s, cx| s.set_placeholder(ph, cx));
        self
    }

    pub fn text(&self, cx: &App) -> SharedString {
        self.input.read(cx).content.clone()
    }

    pub fn active_trigger(&self, cx: &App) -> Option<ComposerTrigger> {
        let inp = self.input.read(cx);
        let trig = detect_composer_trigger(&inp.content, inp.cursor_offset())?;
        if self.dismissed_trigger_start == Some(trig.start_byte) {
            None
        } else {
            Some(trig)
        }
    }

    pub fn add_attachment(&mut self, attachment: ComposerAttachment, cx: &mut Context<Self>) {
        if !self.attachments.iter().any(|a| a.id == attachment.id) {
            self.attachments.push(attachment);
            cx.notify();
        }
    }

    pub fn remove_attachment(&mut self, id: &str, cx: &mut Context<Self>) {
        let before = self.attachments.len();
        self.attachments.retain(|a| a.id.as_ref() != id);
        if self.attachments.len() != before {
            cx.notify();
        }
    }

    pub fn clear(&mut self, cx: &mut Context<Self>) {
        self.input.update(cx, |s, cx| s.set_content("", cx));
        self.attachments.clear();
        self.dismissed_trigger_start = None;
        self.highlighted_idx = 0;
        cx.notify();
    }

    pub fn accept_suggestion(
        &mut self,
        suggestion: &ComposerSuggestion,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(trigger) = self.active_trigger(cx) else {
            return;
        };
        let insert = suggestion.insert_text.to_string();
        self.input.update(cx, |s, cx| {
            let (next, caret) = apply_composer_suggestion(&s.content, &trigger, &insert);
            s.push_history();
            s.content = next.into();
            s.selected_range = caret..caret;
            s.selection_reversed = false;
            s.pause_blinking(cx);
            cx.notify();
            if let Some(cb) = s.on_change.clone() {
                let val = s.content.to_string();
                window.defer(cx, move |w, app| cb(val, w, app));
            }
        });
        self.dismissed_trigger_start = None;
        self.highlighted_idx = 0;
        cx.notify();
    }
}

/// Rich multiline message/command composer with `@mention` & `/slash` Popper menus,
/// removable attachment chips, `Enter` submit / `Shift+Enter` newline, and streaming stop state.
#[derive(IntoElement)]
pub struct Composer {
    id: ElementId,
    state: Option<Entity<ComposerState>>,
    style: StyleRefinement,
    value: Option<SharedString>,
    placeholder: SharedString,
    suggestions: Vec<ComposerSuggestion>,
    min_rows: u32,
    max_rows: u32,
    disabled: bool,
    streaming: bool,
    preserve_on_submit: bool,
    submit_label: SharedString,
    stop_label: SharedString,
    leading_tools: Vec<AnyElement>,
    on_change: Option<Arc<dyn Fn(SharedString, &mut Window, &mut App) + 'static>>,
    on_submit: Option<Arc<dyn Fn(ComposerSubmission, &mut Window, &mut App) + 'static>>,
    on_stop: Option<Arc<dyn Fn(&mut Window, &mut App) + 'static>>,
    on_attach: Option<Arc<dyn Fn(&mut Window, &mut App) + 'static>>,
}

impl Composer {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            state: None,
            style: StyleRefinement::default(),
            value: None,
            placeholder: SharedString::new_static("Message or type / for commands, @ to mention..."),
            suggestions: Vec::new(),
            min_rows: 1,
            max_rows: 6,
            disabled: false,
            streaming: false,
            preserve_on_submit: false,
            submit_label: SharedString::new_static("Send"),
            stop_label: SharedString::new_static("Stop"),
            leading_tools: Vec::new(),
            on_change: None,
            on_submit: None,
            on_stop: None,
            on_attach: None,
        }
    }

    /// Sets/syncs initial or controlled text content without manually managing a `ComposerState` entity.
    pub fn value(mut self, value: impl Into<SharedString>) -> Self {
        self.value = Some(value.into());
        self
    }

    pub fn state(mut self, state: &Entity<ComposerState>) -> Self {
        self.state = Some(state.clone());
        self
    }

    pub fn placeholder(mut self, placeholder: impl Into<SharedString>) -> Self {
        self.placeholder = placeholder.into();
        self
    }

    pub fn suggestions(
        mut self,
        suggestions: impl IntoIterator<Item = ComposerSuggestion>,
    ) -> Self {
        self.suggestions = suggestions.into_iter().collect();
        self
    }

    pub fn rows(mut self, min_rows: u32, max_rows: u32) -> Self {
        self.min_rows = min_rows.max(1);
        self.max_rows = max_rows.max(self.min_rows);
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn streaming(mut self, streaming: bool) -> Self {
        self.streaming = streaming;
        self
    }

    pub fn preserve_on_submit(mut self, preserve: bool) -> Self {
        self.preserve_on_submit = preserve;
        self
    }

    pub fn submit_label(mut self, label: impl Into<SharedString>) -> Self {
        self.submit_label = label.into();
        self
    }

    pub fn stop_label(mut self, label: impl Into<SharedString>) -> Self {
        self.stop_label = label.into();
        self
    }

    pub fn tool(mut self, tool: impl IntoElement) -> Self {
        self.leading_tools.push(tool.into_any_element());
        self
    }

    pub fn on_change(
        mut self,
        handler: impl Fn(SharedString, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_change = Some(Arc::new(handler));
        self
    }

    pub fn on_submit(
        mut self,
        handler: impl Fn(ComposerSubmission, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_submit = Some(Arc::new(handler));
        self
    }

    pub fn on_stop(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_stop = Some(Arc::new(handler));
        self
    }

    pub fn on_attach(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_attach = Some(Arc::new(handler));
        self
    }
}

impl Styled for Composer {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl Disableable for Composer {
    fn with_disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

impl RenderOnce for Composer {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme().clone();
        let composer_id = self.id;
        let state_entity = self.state.unwrap_or_else(|| {
            window.use_keyed_state(slot_id(&composer_id, "state"), cx, |_, cx| {
                ComposerState::new(cx)
            })
        });

        let input_entity = state_entity.read(cx).input.clone();
        let min_rows = self.min_rows;
        let max_rows = self.max_rows;
        let disabled = self.disabled;
        let placeholder = self.placeholder;

        if let Some(ref prop_val) = self.value {
            let prop_sync =
                window.use_keyed_state(slot_id(&composer_id, "prop_val"), cx, |_, _| None::<SharedString>);
            let changed = prop_sync.read(cx).as_ref() != Some(prop_val);
            if changed {
                let pv = prop_val.clone();
                prop_sync.update(cx, |s, _| *s = Some(pv.clone()));
                input_entity.update(cx, |inp, cx| inp.set_content(pv, cx));
            }
        }

        let on_change_cb = self.on_change;
        input_entity.update(cx, |inp, _| {
            inp.multiline = true;
            inp.min_rows = min_rows;
            inp.disabled = disabled;
            inp.placeholder = placeholder.clone();
            if let Some(ref cb) = on_change_cb {
                let cb = cb.clone();
                inp.on_change = Some(Arc::new(move |raw: String, win, app| {
                    cb(SharedString::from(raw), win, app);
                }));
            }
        });

        let (text_val, visual_rows, is_focused, focus_visible) = {
            let inp = input_entity.read(cx);
            (
                inp.content.clone(),
                inp.visual_row_count.max(inp.content.split('\n').count()),
                inp.focus_handle.is_focused(window),
                is_focus_visible(&inp.focus_handle, window),
            )
        };

        let trigger = {
            let inp = input_entity.read(cx);
            let raw = detect_composer_trigger(&inp.content, inp.cursor_offset());
            if let Some(ref t) = raw {
                if state_entity.read(cx).dismissed_trigger_start != Some(t.start_byte) {
                    Some(t.clone())
                } else {
                    None
                }
            } else {
                None
            }
        };

        if trigger.is_none() && state_entity.read(cx).dismissed_trigger_start.is_some() {
            state_entity.update(cx, |st, _| st.dismissed_trigger_start = None);
        }

        let matched_suggestions: Vec<ComposerSuggestion> = if let Some(ref trig) = trigger {
            let q = trig.query.to_ascii_lowercase();
            self.suggestions
                .into_iter()
                .filter(|s| {
                    s.kind == trig.kind
                        && (q.is_empty()
                            || s.label.to_ascii_lowercase().contains(&q)
                            || s.description
                                .as_deref()
                                .is_some_and(|d| d.to_ascii_lowercase().contains(&q)))
                })
                .take(8)
                .collect()
        } else {
            Vec::new()
        };

        let attachments = state_entity.read(cx).attachments.clone();
        let can_send = !disabled && (!text_val.trim().is_empty() || !attachments.is_empty());
        let menu_open = !disabled && !matched_suggestions.is_empty();
        let hi_idx = state_entity
            .read(cx)
            .highlighted_idx
            .min(matched_suggestions.len().saturating_sub(1));

        let rows_clamped = visual_rows.clamp(min_rows as usize, max_rows as usize);
        let editor_min_h = px((rows_clamped as f32 * 21.0 + 4.0).max(26.0));
        let editor_max_h = px((max_rows as f32 * 21.0 + 6.0).max(48.0));

        let border_col = if is_focused {
            theme.input_focus_border()
        } else {
            theme.input_border()
        };

        let key_state = state_entity.clone();
        let key_inp = input_entity.clone();
        let key_suggestions = matched_suggestions.clone();
        let key_on_submit = self.on_submit.clone();
        let key_preserve = self.preserve_on_submit;

        let enter_state = state_entity.clone();
        let enter_suggestions = matched_suggestions.clone();
        let enter_on_submit = self.on_submit.clone();
        let enter_preserve = self.preserve_on_submit;

        let up_state = state_entity.clone();
        let up_sug_len = matched_suggestions.len();
        let down_state = state_entity.clone();
        let down_sug_len = matched_suggestions.len();

        let submit_state = state_entity.clone();
        let submit_on_submit = self.on_submit;
        let submit_preserve = self.preserve_on_submit;

        let stop_cb = self.on_stop;
        let attach_cb = self.on_attach;
        let focus_inp = input_entity.clone();

        let attachments_row = (!attachments.is_empty()).then(|| {
            let st_rem = state_entity.clone();
            div()
                .w_full()
                .flex()
                .flex_wrap()
                .gap_1p5()
                .pb_1p5()
                .children(attachments.iter().enumerate().map(|(idx, att)| {
                    let rem_id = att.id.clone();
                    let st_c = st_rem.clone();
                    let mut chip = Attachment::new(child_id(&composer_id, "att", idx), att.name.clone())
                        .icon(att.icon)
                        .size(AttachmentSize::Sm)
                        .on_remove(move |_, cx| {
                            st_c.update(cx, |st, cx| st.remove_attachment(&rem_id, cx));
                        });
                    if let Some(ref m) = att.meta {
                        chip = chip.meta(m.clone());
                    }
                    chip
                }))
        });

        let send_or_stop = if self.streaming {
            Button::new(slot_id(&composer_id, "stop"), self.stop_label)
                .size(ButtonSize::Sm)
                .variant(ButtonVariant::Secondary)
                .icon(Lucide::Square)
                .on_click(move |_, win, app| {
                    if let Some(ref cb) = stop_cb {
                        cb(win, app);
                    }
                })
                .into_any_element()
        } else {
            Button::new(slot_id(&composer_id, "send"), self.submit_label)
                .size(ButtonSize::Sm)
                .variant(ButtonVariant::Default)
                .icon(Lucide::Send)
                .disabled(!can_send)
                .on_click(move |_, win, app| {
                    if !can_send {
                        return;
                    }
                    let (txt, atts) = {
                        let st = submit_state.read(app);
                        (st.text(app).to_string(), st.attachments.clone())
                    };
                    if let Some(ref cb) = submit_on_submit {
                        cb(
                            ComposerSubmission {
                                text: txt,
                                attachments: atts,
                            },
                            win,
                            app,
                        );
                    }
                    if !submit_preserve {
                        submit_state.update(app, |st, cx| st.clear(cx));
                    }
                })
                .into_any_element()
        };

        let composer_focus = state_entity.read(cx).focus_handle.clone();
        let box_surface = div()
            .id(slot_id(&composer_id, "box"))
            .track_focus(&composer_focus)
            .w_full()
            .min_w_0()
            .rounded(theme.radius_lg())
            .border_1()
            .border_color(border_col)
            .bg(theme.card_surface_bg())
            .px_3()
            .py_2p5()
            .flex()
            .flex_col()
            .gap_1p5()
            .elevation_xs()
            .focus_ring(&theme, focus_visible)
            .when(!disabled && !is_focused, |d| {
                d.hover(|s| s.border_color(theme.input_border_hover()))
            })
            .when(!disabled, |d| {
                d.on_mouse_down(MouseButton::Left, move |_, win, cx| {
                    if !win.default_prevented() {
                        win.prevent_default();
                        cx.stop_propagation();
                        focus_inp.update(cx, |s, cx| win.focus(&s.focus_handle, cx));
                    }
                })
            })
            .capture_action::<input_actions::Enter>(move |_, win, cx| {
                if disabled {
                    return;
                }
                if !enter_suggestions.is_empty()
                    && let Some(chosen) = enter_suggestions.get(hi_idx).cloned()
                {
                    cx.stop_propagation();
                    enter_state.update(cx, |st, cx| st.accept_suggestion(&chosen, win, cx));
                    return;
                }
                cx.stop_propagation();
                let (txt, atts) = {
                    let st = enter_state.read(cx);
                    (st.text(cx).to_string(), st.attachments.clone())
                };
                if !txt.trim().is_empty() || !atts.is_empty() {
                    if let Some(ref cb) = enter_on_submit {
                        cb(
                            ComposerSubmission {
                                text: txt,
                                attachments: atts,
                            },
                            win,
                            cx,
                        );
                    }
                    if !enter_preserve {
                        enter_state.update(cx, |st, cx| st.clear(cx));
                    }
                }
            })
            .capture_action::<input_actions::Down>(move |_, _, cx| {
                if !disabled && down_sug_len > 0 {
                    cx.stop_propagation();
                    down_state.update(cx, |st, cx| {
                        st.highlighted_idx = (st.highlighted_idx + 1) % down_sug_len;
                        cx.notify();
                    });
                }
            })
            .capture_action::<input_actions::Up>(move |_, _, cx| {
                if !disabled && up_sug_len > 0 {
                    cx.stop_propagation();
                    up_state.update(cx, |st, cx| {
                        st.highlighted_idx = if st.highlighted_idx == 0 {
                            up_sug_len - 1
                        } else {
                            st.highlighted_idx - 1
                        };
                        cx.notify();
                    });
                }
            })
            .capture_key_down(move |ev: &KeyDownEvent, win, cx| {
                if disabled {
                    return;
                }
                let ks = &ev.keystroke;
                if !key_suggestions.is_empty() {
                    if ks.key == "down" {
                        cx.stop_propagation();
                        let len = key_suggestions.len();
                        key_state.update(cx, |st, cx| {
                            st.highlighted_idx = (st.highlighted_idx + 1) % len;
                            cx.notify();
                        });
                        return;
                    }
                    if ks.key == "up" {
                        cx.stop_propagation();
                        let len = key_suggestions.len();
                        key_state.update(cx, |st, cx| {
                            st.highlighted_idx = if st.highlighted_idx == 0 {
                                len - 1
                            } else {
                                st.highlighted_idx - 1
                            };
                            cx.notify();
                        });
                        return;
                    }
                    if ks.key == "escape" {
                        cx.stop_propagation();
                        key_state.update(cx, |st, cx| {
                            if let Some(t) = st.active_trigger(cx) {
                                st.dismissed_trigger_start = Some(t.start_byte);
                                st.highlighted_idx = 0;
                                cx.notify();
                            }
                        });
                        return;
                    }
                    if (ks.key == "tab" || (ks.key == "enter" && !ks.modifiers.shift))
                        && let Some(chosen) = key_suggestions.get(hi_idx).cloned()
                    {
                        cx.stop_propagation();
                        key_state.update(cx, |st, cx| st.accept_suggestion(&chosen, win, cx));
                        return;
                    }
                }

                if ks.key == "enter" {
                    if ks.modifiers.shift {
                        cx.stop_propagation();
                        key_inp.update(cx, |s, cx| {
                            if !s.read_only && !s.disabled {
                                s.replace_text_in_range(None, "\n", win, cx);
                            }
                        });
                    } else {
                        cx.stop_propagation();
                        let (txt, atts) = {
                            let st = key_state.read(cx);
                            (st.text(cx).to_string(), st.attachments.clone())
                        };
                        if !txt.trim().is_empty() || !atts.is_empty() {
                            if let Some(ref cb) = key_on_submit {
                                cb(
                                    ComposerSubmission {
                                        text: txt,
                                        attachments: atts,
                                    },
                                    win,
                                    cx,
                                );
                            }
                            if !key_preserve {
                                key_state.update(cx, |st, cx| st.clear(cx));
                            }
                        }
                    }
                }
            })
            .children(attachments_row)
            .child(
                div()
                    .id(slot_id(&composer_id, "editor"))
                    .role(Role::TextInput)
                    .aria_label(placeholder.clone())
                    .aria_placeholder(placeholder.clone())
                    .when(!text_val.is_empty(), |d| d.aria_value(text_val.clone()))
                    .w_full()
                    .min_w_0()
                    .min_h(editor_min_h)
                    .max_h(editor_max_h)
                    .overflow_hidden()
                    .text_size(px(ControlSize::Md.font_px()))
                    .child(input_entity),
            )
            .child(
                div()
                    .w_full()
                    .pt_1()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .when_some(attach_cb, |d, cb| {
                                d.child(
                                    IconButton::new(
                                        slot_id(&composer_id, "attach"),
                                        Lucide::Paperclip,
                                        "Attach file",
                                    )
                                    .with_control_size(ControlSize::Xs)
                                    .on_click(move |_, win, app| cb(win, app)),
                                )
                            })
                            .children(self.leading_tools)
                            .child(
                                div()
                                    .pl_1()
                                    .text_xs()
                                    .text_color(theme.muted_foreground)
                                    .child("Enter send · Shift+Enter newline · @ /"),
                            ),
                    )
                    .child(send_or_stop),
            );

        let menu_list = matched_suggestions;
        let menu_state = state_entity.clone();
        let menu_id = composer_id.clone();

        let wrapped = Popper::new(slot_id(&composer_id, "popper"))
            .open(menu_open)
            .interactive(false)
            .side(Side::Top)
            .align(Align::Start)
            .side_offset(px(6.0))
            .full_width(true)
            .trigger(box_surface)
            .content(move |_, cx| {
                let theme = cx.theme().clone();
                div()
                    .id(slot_id(&menu_id, "suggestions"))
                    .occlude()
                    .w(px(320.0))
                    .max_h(px(240.0))
                    .overflow_y_scroll()
                    .p_1()
                    .rounded(theme.radius_lg())
                    .border_1()
                    .border_color(theme.border)
                    .bg(theme.popover)
                    .text_color(theme.popover_foreground)
                    .elevation_md(&theme)
                    .flex()
                    .flex_col()
                    .gap_0p5()
                    .children(menu_list.into_iter().enumerate().map(|(idx, sug)| {
                        let is_hi = idx == hi_idx;
                        let st_click = menu_state.clone();
                        let sug_click = sug.clone();
                        div()
                            .id(child_id(&menu_id, "sug", idx))
                            .w_full()
                            .px_2p5()
                            .py_1p5()
                            .rounded(theme.radius_sm())
                            .when(is_hi, |d| d.bg(theme.accent).text_color(theme.accent_foreground))
                            .hover(|s| s.bg(theme.accent).text_color(theme.accent_foreground))
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .on_mouse_down(MouseButton::Left, |_, win, cx| {
                                win.prevent_default();
                                cx.stop_propagation();
                            })
                            .on_click(move |_, win, app| {
                                st_click.update(app, |st, cx| {
                                    st.accept_suggestion(&sug_click, win, cx);
                                });
                            })
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .min_w_0()
                                    .children(sug.icon.map(|ic| {
                                        Icon::new(ic).size(px(14.0)).color(theme.primary)
                                    }))
                                    .child(
                                        Text::body_sm(sug.label)
                                            .color(theme.popover_foreground)
                                            .weight(FontWeight::MEDIUM),
                                    ),
                            )
                            .children(sug.description.map(|desc| {
                                Text::caption(desc).muted().truncate()
                            }))
                    }))
            });

        refine_style(div().id(composer_id).w_full().min_w_0().child(wrapped), &self.style)
    }
}

#[cfg(test)]
mod tests {
    use super::{
        apply_composer_suggestion, detect_composer_trigger, ComposerTriggerKind,
    };

    #[test]
    fn detects_and_splices_mentions_and_slash_commands() {
        let src = "Ping @al";
        let trig = detect_composer_trigger(src, src.len()).expect("detect @mention");
        assert_eq!(trig.kind, ComposerTriggerKind::Mention);
        assert_eq!(trig.query, "al");
        assert_eq!(trig.start_byte, 5);
        assert_eq!(trig.end_byte, 8);
        let (next, caret) = apply_composer_suggestion(src, &trig, "@alice ");
        assert_eq!(next, "Ping @alice ");
        assert_eq!(caret, next.len());

        let slash = "/sum please";
        let trig2 = detect_composer_trigger(slash, 4).expect("detect /command mid-string");
        assert_eq!(trig2.kind, ComposerTriggerKind::Command);
        assert_eq!(trig2.query, "sum");
        let (next2, caret2) = apply_composer_suggestion(slash, &trig2, "/summarize");
        assert_eq!(next2, "/summarize please");
        assert_eq!(caret2, 10);
    }
}
