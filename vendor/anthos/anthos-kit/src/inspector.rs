//! Built-in runtime DevTools Inspector overlay (`F12` / `Ctrl+Shift+I`) installed automatically
//! by [`crate::init`] in debug builds.

#[cfg(any(feature = "devtools", debug_assertions))]
mod enabled {
    use gpui::{
        div, prelude::*, px, AnyElement, App, ClipboardItem, Context, DivInspectorState,
        Inspector, InspectorElementId, KeyBinding, Window,
    };

    use crate::{
        resolve_viewport, ActiveTheme as _, Appearance, Badge, BadgeVariant, BaseColor, Button,
        ButtonSize, ButtonVariant, ControlSize, HeaderBar, HStack, Icon, Lucide, ScrollArea,
        SegmentItem, SegmentedControl, Separator, Sizable as _, Space, StackAlign, StackJustify,
        StyleProfile, Text, Theme, ToggleInspector, VStack,
    };

    /// Installs `F12` / `Ctrl+Shift+I` keybindings and registers the Anthos Inspector renderer.
    pub fn init_inspector(cx: &mut App) {
        cx.bind_keys([
            KeyBinding::new("f12", ToggleInspector, None),
            KeyBinding::new("ctrl-shift-i", ToggleInspector, None),
            #[cfg(target_os = "macos")]
            KeyBinding::new("cmd-alt-i", ToggleInspector, None),
        ]);

        cx.register_inspector_element::<DivInspectorState, _, _>(|_, _| {
            move |id: InspectorElementId, state: &DivInspectorState, _window: &mut Window, cx: &mut App| {
                let theme = cx.theme().clone();
                let bw = f32::from(state.bounds.size.width);
                let bh = f32::from(state.bounds.size.height);
                let bx = f32::from(state.bounds.origin.x);
                let by = f32::from(state.bounds.origin.y);
                let cw = f32::from(state.content_size.width);
                let ch = f32::from(state.content_size.height);
                let h_overflow = cw > bw + 1.5;
                let v_clip = ch > bh + 1.5;

                let loc = id.path.source_location;
                let loc_label = format!("{}:{}:{}", loc.file(), loc.line(), loc.column());

                VStack::new()
                    .gap(Space::Xs)
                    .child(
                        HStack::new()
                            .justify(StackJustify::Between)
                            .align(StackAlign::Center)
                            .child(Text::caption("Element Source").muted())
                            .child(
                                HStack::new()
                                    .gap(Space::Xs)
                                    .when(h_overflow, |row| {
                                        row.child(
                                            Badge::new("Horiz Overflow")
                                                .variant(BadgeVariant::Destructive)
                                                .size(ControlSize::Xs),
                                        )
                                    })
                                    .when(v_clip, |row| {
                                        row.child(
                                            Badge::new("Vert Clip")
                                                .variant(BadgeVariant::Warning)
                                                .size(ControlSize::Xs),
                                        )
                                    }),
                            ),
                    )
                    .child(
                        div()
                            .w_full()
                            .p(theme.space(Space::Xs))
                            .rounded(theme.radius_sm())
                            .bg(theme.surface_sunken())
                            .border_1()
                            .border_color(theme.border)
                            .child(Text::code(loc_label)),
                    )
                    .child(
                        HStack::new()
                            .justify(StackJustify::Between)
                            .child(Text::caption("Bounds").muted())
                            .child(Text::metric(format!("{bx:.0}, {by:.0} · {bw:.0}x{bh:.0}px"))),
                    )
                    .child(
                        HStack::new()
                            .justify(StackJustify::Between)
                            .child(Text::caption("Content Size").muted())
                            .child(Text::metric(format!("{cw:.0}x{ch:.0}px"))),
                    )
            }
        });

        cx.set_inspector_renderer(Box::new(render_inspector_panel));
    }

    fn render_inspector_panel(
        inspector: &mut Inspector,
        window: &mut Window,
        cx: &mut Context<Inspector>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        let is_dark = theme.is_dark;
        let is_picking = inspector.is_picking();
        let cur_profile_idx = StyleProfile::ALL
            .iter()
            .position(|&p| p == theme.profile)
            .unwrap_or(0);
        let cur_base_idx = BaseColor::ALL
            .iter()
            .position(|&b| b == theme.base)
            .unwrap_or(0);

        let inspector_entity = cx.entity();
        let pick_ent = inspector_entity.clone();
        let element_states = inspector.render_inspector_states(window, cx);
        let a11y_json = window.debug_a11y_tree_json();
        let vp = resolve_viewport(window, cx);
        let a11y_summary = summarize_a11y_json(a11y_json.as_deref());

        let header = HeaderBar::new("anthos-inspector-hdr")
            .height(40.0)
            .leading(Icon::new(Lucide::Search).size(px(14.0)).color(theme.primary))
            .leading(Text::label("Inspector"))
            .trailing(
                Button::new("insp-pick-btn", if is_picking { "Picking…" } else { "Pick" })
                    .variant(if is_picking {
                        ButtonVariant::Default
                    } else {
                        ButtonVariant::Outline
                    })
                    .size(ButtonSize::Xs)
                    .on_click(move |_, _, cx| {
                        pick_ent.update(cx, |insp, cx| {
                            insp.start_picking();
                            cx.notify();
                        });
                    }),
            )
            .trailing(
                Button::new("insp-close-btn", "Close")
                    .variant(ButtonVariant::Ghost)
                    .size(ButtonSize::Xs)
                    .icon(Lucide::X)
                    .on_click(|_, win, cx| {
                        win.toggle_inspector(cx);
                    }),
            );

        let mut profile_seg = SegmentedControl::new("insp-profile-seg")
            .with_control_size(ControlSize::Xs)
            .selected(cur_profile_idx)
            .on_select(|idx, _, cx| {
                if let Some(&profile) = StyleProfile::ALL.get(idx) {
                    let next = cx.theme().clone().with_profile(profile);
                    Theme::set(next, cx);
                }
            });
        for p in StyleProfile::ALL {
            profile_seg = profile_seg.item(SegmentItem::new(p.label(), p.label()));
        }

        let next_base = BaseColor::ALL[(cur_base_idx + 1) % BaseColor::ALL.len()];

        let body = VStack::new()
            .padding(Space::Md)
            .gap(Space::Md)
            .child(
                VStack::new()
                    .gap(Space::Xs)
                    .child(Text::label("Selected Element"))
                    .when(element_states.is_empty(), |col| {
                        col.child(
                            Text::caption("Click Pick (or hover in Pick mode) to inspect any element's bounds and source file.")
                                .muted(),
                        )
                    })
                    .children(element_states),
            )
            .child(Separator::horizontal())
            .child(
                VStack::new()
                    .gap(Space::Sm)
                    .child(Text::label("Theme & Style Profile Lab"))
                    .child(
                        HStack::new()
                            .justify(StackJustify::Between)
                            .align(StackAlign::Center)
                            .child(Text::caption("Appearance").muted())
                            .child(
                                Button::new(
                                    "insp-appearance-btn",
                                    if is_dark { "Dark -> Light" } else { "Light -> Dark" },
                                )
                                .variant(ButtonVariant::Outline)
                                .size(ButtonSize::Xs)
                                .on_click(move |_, _, cx| {
                                    let next = if is_dark {
                                        Appearance::Light
                                    } else {
                                        Appearance::Dark
                                    };
                                    Theme::set_appearance(next, cx);
                                }),
                            ),
                    )
                    .child(
                        HStack::new()
                            .justify(StackJustify::Between)
                            .align(StackAlign::Center)
                            .child(Text::caption("Palette").muted())
                            .child(
                                Button::new("insp-palette-btn", theme.base.name())
                                    .variant(ButtonVariant::Outline)
                                    .size(ButtonSize::Xs)
                                    .on_click(move |_, _, cx| {
                                        Theme::set_base(next_base, cx);
                                    }),
                            ),
                    )
                    .child(profile_seg),
            )
            .child(Separator::horizontal())
            .child(
                VStack::new()
                    .gap(Space::Xs)
                    .child(Text::label("Viewport & AccessKit Audit"))
                    .child(
                        HStack::new()
                            .justify(StackJustify::Between)
                            .child(Text::caption("Breakpoint").muted())
                            .child(Text::metric(format!(
                                "{} · {:.0}x{:.0}px",
                                vp.class.label(),
                                vp.width_px,
                                vp.height_px
                            ))),
                    )
                    .child(
                        HStack::new()
                            .justify(StackJustify::Between)
                            .child(Text::caption("Semantic Nodes").muted())
                            .child(Text::metric(a11y_summary.clone())),
                    )
                    .child(
                        HStack::new()
                            .justify(StackJustify::Between)
                            .align(StackAlign::Center)
                            .child(Text::caption("AccessKit Tree").muted())
                            .child(
                                Button::new("insp-copy-a11y", "Copy A11y JSON")
                                    .variant(ButtonVariant::Outline)
                                    .size(ButtonSize::Xs)
                                    .disabled(a11y_json.is_none())
                                    .on_click(move |_, _, cx| {
                                        if let Some(ref json) = a11y_json {
                                            cx.write_to_clipboard(ClipboardItem::new_string(json.clone()));
                                        }
                                    }),
                            ),
                    ),
            );

        div()
            .id("anthos-inspector-panel")
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.sidebar)
            .text_color(theme.foreground)
            .border_l_1()
            .border_color(theme.border)
            .child(header)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .child(ScrollArea::new("anthos-inspector-scroll").size_full().child(body)),
            )
            .into_any_element()
    }

    fn summarize_a11y_json(raw: Option<&str>) -> String {
        #[cfg(not(target_family = "wasm"))]
        if let Some(json) = raw {
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(json) {
                let nodes = val
                    .get("nodes")
                    .and_then(|v| v.as_array())
                    .map(|a| a.len())
                    .unwrap_or(0);
                return format!("{nodes} nodes");
            }
        }
        let _ = raw;
        "unavailable".to_string()
    }
}

#[cfg(not(any(feature = "devtools", debug_assertions)))]
mod enabled {
    pub fn init_inspector(_cx: &mut gpui::App) {}
}

pub use enabled::init_inspector;
