use std::time::Duration;

use anthos_kit::prelude_strict::*;
use anthos_kit::raw::{
    div, linear_color_stop, linear_gradient, rgb, ColorSpace, Hsla,
};

use crate::model::{
    compute_executive_overview, format_opt, format_rate, sort_relays, ComputedRelay,
    ExecutiveLeader, SortCol, WeightClass,
};

enum TierVisual {
    FullStack,
    CrashSafe,
    Spec,
    Open,
}

fn relay_tier_visual(r: &ComputedRelay) -> TierVisual {
    if r.qualifies_homeserver {
        TierVisual::FullStack
    } else if r.qualifies_crash_safe {
        TierVisual::CrashSafe
    } else if r.qualifies_spec {
        TierVisual::Spec
    } else {
        TierVisual::Open
    }
}

fn tier_gradient_colors(v: TierVisual, theme: &Theme) -> (Hsla, Hsla, Hsla) {
    match v {
        TierVisual::FullStack => (rgb(0x0ea5e9).into(), rgb(0x38bdf8).into(), rgb(0x38bdf8).into()),
        TierVisual::CrashSafe => (rgb(0x10b981).into(), rgb(0x34d399).into(), rgb(0x34d399).into()),
        TierVisual::Spec => (rgb(0x3b82f6).into(), rgb(0x60a5fa).into(), rgb(0x60a5fa).into()),
        TierVisual::Open => (
            theme.muted_foreground.opacity(0.65),
            theme.muted_foreground.opacity(0.45),
            theme.muted_foreground,
        ),
    }
}

fn render_summary_tile(
    id: &'static str,
    title: &'static str,
    accent: Hsla,
    leader: Option<ExecutiveLeader>,
    fallback: &'static str,
    compact: bool,
    theme: &Theme,
    on_open_dossier: impl Fn(String, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let wash = linear_gradient(
        180.0,
        linear_color_stop(accent.opacity(0.11), 0.0),
        linear_color_stop(accent.opacity(0.0), 0.55),
    )
    .color_space(ColorSpace::Oklab);

    match leader {
        Some(item) => {
            let rid = item.relay_id.clone();
            Pressable::new(id)
                .flex_1()
                .min_w_0()
                .rounded(theme.radius_md())
                .border_1()
                .border_color(theme.effective_border())
                .bg(theme.card)
                .bg(wash)
                .on_click(move |_, w, cx| on_open_dossier(rid.clone(), w, cx))
                .child(
                    VStack::new()
                        .padding(if compact { Space::Sm } else { Space::Md })
                        .gap(Space::Xxs)
                        .child(
                            HStack::new()
                                .fill_width(true)
                                .align(StackAlign::Center)
                                .justify(StackJustify::Between)
                                .gap(Space::Xs)
                                .child(
                                    HStack::new()
                                        .min_w_0()
                                        .align(StackAlign::Center)
                                        .gap(Space::Xs)
                                        .child(
                                            div()
                                                .size(px(6.0))
                                                .flex_shrink_0()
                                                .rounded(px(3.0))
                                                .bg(accent),
                                        )
                                        .child(Text::caption(title).muted().truncate()),
                                )
                                .child(
                                    Badge::new(item.delta_label)
                                        .variant(if item.trend {
                                            BadgeVariant::Secondary
                                        } else {
                                            BadgeVariant::Warning
                                        })
                                        .size(ControlSize::Xs),
                                ),
                        )
                        .child(Heading::h4(item.primary_value).truncate())
                        .child(Text::caption(item.note).muted().truncate()),
                )
                .into_any_element()
        }
        None => Surface::card()
            .flex_1()
            .min_w_0()
            .padding(if compact { Space::Sm } else { Space::Md })
            .gap(Space::Xxs)
            .child(Text::caption(title).muted())
            .child(Heading::h4("—"))
            .child(Text::caption(fallback).muted())
            .into_any_element(),
    }
}

fn render_animated_cap_bar(
    id: &str,
    cap: Option<f64>,
    tier: TierVisual,
    theme: &Theme,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let target = (cap.unwrap_or(0.0) / 100.0).clamp(0.0, 1.0) as f32;
    let width_pct = transition(
        SharedString::from(format!("sb-cap-{id}")),
        target,
        Duration::from_millis(280),
        window,
        cx,
    )
    .clamp(0.0, 1.0);

    let (c0, c1, _) = tier_gradient_colors(tier, theme);
    let grad = linear_gradient(
        90.0,
        linear_color_stop(c0, 0.0),
        linear_color_stop(c1, 1.0),
    )
    .color_space(ColorSpace::Oklab);

    div()
        .w_full()
        .h(px(6.0))
        .rounded(px(3.0))
        .bg(theme.muted.opacity(0.75))
        .overflow_hidden()
        .child(
            div()
                .h_full()
                .w(gpui::relative(width_pct))
                .rounded(px(3.0))
                .bg(grad),
        )
        .into_any_element()
}

fn format_integrity(r: &ComputedRelay) -> (String, BadgeVariant) {
    if r.perf_skipped || r.error.is_some() {
        return ("skipped".to_owned(), BadgeVariant::Outline);
    }
    let spec = if r.required_total > 0 {
        format!("{}/{}", r.required_pass, r.required_total)
    } else {
        "—".to_owned()
    };
    if r.qualifies_crash_safe {
        let sig = if r.validates_dup_sig == Some(false) {
            "dup-OK"
        } else {
            "OK-sig"
        };
        (format!("{spec} · {sig}"), BadgeVariant::Success)
    } else if r.qualifies_spec {
        (format!("{spec} · no SIGKILL"), BadgeVariant::Warning)
    } else {
        (format!("{spec} · spec gap"), BadgeVariant::Destructive)
    }
}

fn render_desktop_row(
    rank_label: String,
    r: &ComputedRelay,
    is_selected: bool,
    dimmed: bool,
    gate_reason: Option<String>,
    theme: &Theme,
    on_open_dossier: impl Fn(String, &mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let tier = relay_tier_visual(r);
    let (_, _, dot_col) = tier_gradient_colors(tier, theme);
    let stack = if r.db == "—" {
        r.language.clone()
    } else {
        format!("{} · {}", r.language, r.db)
    };
    let cap_bar = render_animated_cap_bar(&r.id, r.capability, relay_tier_visual(r), theme, window, cx);
    let cap_txt = format_opt(r.capability, 1);

    let write_txt = format_rate(r.write_evs, "ev/s");
    let read_val = r.qps_200k.or(r.qps_50k);
    let read_txt = format_rate(read_val, "q/s");
    let read_sub = r.scale_retention_pct.map(|p| format!("{p:.0}% @200k"));
    let p99_txt = format_rate(r.fanout_p99_ms, "ms");
    let rss_val = r.rss_200k.or(r.rss_50k);
    let rss_txt = rss_val
        .map(|m| format!("{m:.0} MB"))
        .unwrap_or_else(|| "—".to_owned());
    let kb_sub = r.kb_per_event.map(|k| format!("{k:.2} KB/ev"));

    let (integ_txt, integ_var) = if let Some(reason) = gate_reason {
        (reason, BadgeVariant::Outline)
    } else {
        format_integrity(r)
    };

    let rid = r.id.clone();
    let tier_tag = r.highest_class().map(|c| match c {
        WeightClass::FullStackHomeserver => "Full-Stack",
        WeightClass::CrashSafe => "Crash-Safe",
        WeightClass::SpecCompliant => "Spec",
        WeightClass::OpenWire => "Open Wire",
    });

    Pressable::new(SharedString::from(format!("sb-row-{}", r.id)))
        .w_full()
        .min_w_0()
        .selected(is_selected)
        .px_3()
        .py_2()
        .on_click(move |_, w, cx| on_open_dossier(rid.clone(), w, cx))
        .child(
            HStack::new()
                .fill_width(true)
                .align(StackAlign::Center)
                .gap(Space::Md)
                // Col 1: Rank + Name + Stack
                .child(
                    HStack::new()
                        .flex_1()
                        .min_w(px(190.0))
                        .align(StackAlign::Center)
                        .gap(Space::Sm)
                        .child(
                            div()
                                .w(px(26.0))
                                .text_xs()
                                .text_color(theme.muted_foreground)
                                .child(rank_label),
                        )
                        .child(
                            div()
                                .size(px(8.0))
                                .flex_shrink_0()
                                .rounded(px(4.0))
                                .bg(dot_col),
                        )
                        .child(
                            VStack::new()
                                .gap(Space::None)
                                .child(
                                    HStack::new()
                                        .align(StackAlign::Center)
                                        .gap(Space::Xs)
                                        .child(
                                            Text::label(r.name.clone())
                                                .when(dimmed, |t| t.muted())
                                                .truncate(),
                                        )
                                        .when_some(tier_tag, |h, tag| {
                                            h.child(
                                                Badge::new(tag)
                                                    .variant(if r.qualifies_homeserver {
                                                        BadgeVariant::Default
                                                    } else if r.qualifies_crash_safe {
                                                        BadgeVariant::Secondary
                                                    } else {
                                                        BadgeVariant::Outline
                                                    })
                                                    .size(ControlSize::Xs),
                                            )
                                        }),
                                )
                                .child(Text::caption(stack).muted().truncate()),
                        ),
                )
                // Col 2: Capability meter
                .child(
                    HStack::new()
                        .w(px(150.0))
                        .flex_shrink_0()
                        .align(StackAlign::Center)
                        .gap(Space::Sm)
                        .child(div().flex_1().min_w_0().child(cap_bar))
                        .child(
                            div()
                                .w(px(36.0))
                                .text_right()
                                .text_sm()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(if dimmed {
                                    theme.muted_foreground
                                } else {
                                    theme.foreground
                                })
                                .child(cap_txt),
                        ),
                )
                // Col 3: Write
                .child(
                    div()
                        .w(px(92.0))
                        .flex_shrink_0()
                        .text_right()
                        .text_sm()
                        .text_color(if dimmed {
                            theme.muted_foreground
                        } else {
                            theme.foreground
                        })
                        .child(write_txt),
                )
                // Col 4: 200k Read
                .child(
                    VStack::new()
                        .w(px(94.0))
                        .flex_shrink_0()
                        .align(StackAlign::End)
                        .gap(Space::None)
                        .child(
                            Text::body_sm(read_txt)
                                .when(dimmed, |t| t.muted()),
                        )
                        .when_some(read_sub, |v, s| v.child(Text::caption(s).muted())),
                )
                // Col 5: Live p99
                .child(
                    div()
                        .w(px(74.0))
                        .flex_shrink_0()
                        .text_right()
                        .text_sm()
                        .text_color(if dimmed {
                            theme.muted_foreground
                        } else {
                            theme.foreground
                        })
                        .child(p99_txt),
                )
                // Col 6: 200k RAM
                .child(
                    VStack::new()
                        .w(px(86.0))
                        .flex_shrink_0()
                        .align(StackAlign::End)
                        .gap(Space::None)
                        .child(
                            Text::body_sm(rss_txt)
                                .when(dimmed, |t| t.muted()),
                        )
                        .when_some(kb_sub, |v, s| v.child(Text::caption(s).muted())),
                )
                // Col 7: Integrity + chevron
                .child(
                    HStack::new()
                        .w(px(142.0))
                        .flex_shrink_0()
                        .align(StackAlign::Center)
                        .justify(StackJustify::End)
                        .gap(Space::Xs)
                        .child(Badge::new(integ_txt).variant(integ_var).size(ControlSize::Xs))
                        .child(
                            Icon::new(Lucide::ChevronRight)
                                .size(px(14.0))
                                .color(theme.muted_foreground),
                        ),
                ),
        )
        .into_any_element()
}

fn render_mobile_card(
    rank_label: String,
    r: &ComputedRelay,
    dimmed: bool,
    gate_reason: Option<String>,
    theme: &Theme,
    on_open_dossier: impl Fn(String, &mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let stack = if r.db == "—" {
        r.language.clone()
    } else {
        format!("{} · {}", r.language, r.db)
    };
    let cap_bar = render_animated_cap_bar(&r.id, r.capability, relay_tier_visual(r), theme, window, cx);
    let cap_txt = format_opt(r.capability, 1);
    let write_txt = format_rate(r.write_evs, "ev/s");
    let read_txt = format_rate(r.qps_200k.or(r.qps_50k), "q/s");
    let p99_txt = format_rate(r.fanout_p99_ms, "ms");
    let rss_txt = r
        .rss_200k
        .or(r.rss_50k)
        .map(|m| format!("{m:.0} MB"))
        .unwrap_or_else(|| "—".to_owned());
    let (integ_txt, integ_var) = if let Some(reason) = gate_reason {
        (reason, BadgeVariant::Outline)
    } else {
        format_integrity(r)
    };
    let rid = r.id.clone();

    Pressable::new(SharedString::from(format!("sb-mob-{}", r.id)))
        .w_full()
        .min_w_0()
        .rounded(theme.radius_md())
        .border_1()
        .border_color(theme.effective_border())
        .bg(theme.card.opacity(if dimmed { 0.55 } else { 1.0 }))
        .padding(Space::Sm)
        .on_click(move |_, w, cx| on_open_dossier(rid.clone(), w, cx))
        .child(
            VStack::new()
                .gap(Space::Xs)
                .child(
                    HStack::new()
                        .fill_width(true)
                        .align(StackAlign::Center)
                        .justify(StackJustify::Between)
                        .gap(Space::Xs)
                        .child(
                            HStack::new()
                                .flex_1()
                                .min_w_0()
                                .align(StackAlign::Center)
                                .gap(Space::Xs)
                                .child(Text::caption(rank_label).muted())
                                .child(
                                    Text::label(r.name.clone())
                                        .when(dimmed, |t| t.muted())
                                        .truncate(),
                                )
                                .child(Badge::new(integ_txt).variant(integ_var).size(ControlSize::Xs)),
                        )
                        .child(
                            HStack::new()
                                .flex_shrink_0()
                                .align(StackAlign::Center)
                                .gap(Space::Xxs)
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(theme.foreground)
                                        .child(cap_txt),
                                )
                                .child(
                                    Icon::new(Lucide::ChevronRight)
                                        .size(px(14.0))
                                        .color(theme.muted_foreground),
                                ),
                        ),
                )
                .child(Text::caption(stack).muted().truncate())
                .child(cap_bar)
                .child(
                    HStack::new()
                        .fill_width(true)
                        .gap(Space::Xs)
                        .child(
                            VStack::new()
                                .flex_1()
                                .min_w_0()
                                .gap(Space::None)
                                .child(Text::caption("Write").muted())
                                .child(Text::caption(write_txt).truncate()),
                        )
                        .child(
                            VStack::new()
                                .flex_1()
                                .min_w_0()
                                .gap(Space::None)
                                .child(Text::caption("200k Read").muted())
                                .child(Text::caption(read_txt).truncate()),
                        )
                        .child(
                            VStack::new()
                                .flex_1()
                                .min_w_0()
                                .gap(Space::None)
                                .child(Text::caption("Live p99").muted())
                                .child(Text::caption(p99_txt).truncate()),
                        )
                        .child(
                            VStack::new()
                                .flex_1()
                                .min_w_0()
                                .gap(Space::None)
                                .child(Text::caption("200k RAM").muted())
                                .child(Text::caption(rss_txt).truncate()),
                        ),
                ),
        )
        .into_any_element()
}

#[allow(clippy::too_many_arguments)]
pub fn render_scoreboard_page(
    relays: &[ComputedRelay],
    active_class: WeightClass,
    sort_col: SortCol,
    sort_desc: bool,
    search_q: &str,
    selected_relay: Option<&str>,
    main_scroll: &Entity<SmoothScrollState>,
    on_pick_sort: impl Fn(usize, &mut Window, &mut App) + 'static + Clone,
    on_search_changed: impl Fn(String, &mut Window, &mut App) + 'static,
    on_search_clear: impl Fn(&mut Window, &mut App) + 'static,
    on_open_dossier: impl Fn(String, &mut Window, &mut App) + 'static + Clone,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let vp = resolve_viewport(window, cx).class;
    let compact = vp.is_compact();
    let theme = cx.theme().clone();

    let ov = compute_executive_overview(relays);

    let tile_1 = render_summary_tile(
        "sum-crash",
        "Crash-Safe Leader",
        rgb(0x10b981).into(),
        ov.top_crash_safe,
        "No Crash-Safe qualifiers",
        compact,
        &theme,
        on_open_dossier.clone(),
    );
    let tile_2 = render_summary_tile(
        "sum-full",
        "Full-Stack Homeserver",
        rgb(0x38bdf8).into(),
        ov.top_homeserver,
        "No 9-area qualifier yet",
        compact,
        &theme,
        on_open_dossier.clone(),
    );
    let tile_3 = render_summary_tile(
        "sum-lean",
        "Leanest Crash-Safe",
        rgb(0x3b82f6).into(),
        ov.leanest_crash_safe,
        "No RSS measurement",
        compact,
        &theme,
        on_open_dossier.clone(),
    );
    let tile_4 = render_summary_tile(
        "sum-raw",
        "Fastest Open Wire",
        rgb(0xf59e0b).into(),
        ov.fastest_open_wire,
        "No perf runs",
        compact,
        &theme,
        on_open_dossier.clone(),
    );

    let summary_strip = if compact {
        VStack::new()
            .gap(Space::Xs)
            .child(
                HStack::new()
                    .fill_width(true)
                    .gap(Space::Xs)
                    .child(tile_1)
                    .child(tile_2),
            )
            .child(
                HStack::new()
                    .fill_width(true)
                    .gap(Space::Xs)
                    .child(tile_3)
                    .child(tile_4),
            )
            .into_any_element()
    } else {
        ResponsiveGrid::new("sb-summary-grid")
            .cols(1, 2, 4)
            .gap(Space::Md)
            .child(tile_1)
            .child(tile_2)
            .child(tile_3)
            .child(tile_4)
            .into_any_element()
    };

    let q_low = search_q.trim().to_ascii_lowercase();
    let matches_q = |r: &&ComputedRelay| -> bool {
        q_low.is_empty()
            || r.name.to_ascii_lowercase().contains(&q_low)
            || r.language.to_ascii_lowercase().contains(&q_low)
            || r.db.to_ascii_lowercase().contains(&q_low)
    };

    let mut qualifying: Vec<&ComputedRelay> = relays
        .iter()
        .filter(|r| r.qualifies(active_class))
        .filter(matches_q)
        .collect();
    sort_relays(&mut qualifying, sort_col, sort_desc);

    let mut outside: Vec<&ComputedRelay> = relays
        .iter()
        .filter(|r| !r.qualifies(active_class))
        .filter(matches_q)
        .collect();
    sort_relays(&mut outside, sort_col, sort_desc);

    let search_ctrl = SearchInput::new("sb-search")
        .value(search_q.to_owned())
        .placeholder(if compact {
            "Filter relays..."
        } else {
            "Filter relays or storage..."
        })
        .size(ControlSize::Sm)
        .clearable(!search_q.is_empty())
        .on_change(on_search_changed)
        .on_clear(on_search_clear);

    let sort_sel = compact.then(|| {
        let idx = SortCol::ALL.iter().position(|c| *c == sort_col);
        let cb = on_pick_sort.clone();
        let mut sel = Select::new("sb-mob-sort", "Sort by")
            .size(ControlSize::Sm)
            .selected(idx)
            .on_select(move |i, w, cx| cb(i, w, cx));
        for c in SortCol::ALL {
            sel = sel.option(c.label(), format!("Sort: {}", c.label()));
        }
        sel
    });

    let toolbar = HStack::new()
        .fill_width(true)
        .wrap(true)
        .align(StackAlign::Center)
        .justify(StackJustify::Between)
        .gap(Space::Sm)
        .child(
            VStack::new()
                .flex_1()
                .min_w(px(220.0))
                .gap(Space::None)
                .child(Heading::h4(format!(
                    "{} Leaderboard ({} qualifying)",
                    active_class.label(),
                    qualifying.len()
                )))
                .child(Text::caption(active_class.gate_description()).muted()),
        )
        .child(
            if compact {
                HStack::new()
                    .fill_width(true)
                    .align(StackAlign::Center)
                    .gap(Space::Xs)
                    .when_some(sort_sel, |h, s| {
                        h.child(div().w(px(154.0)).flex_shrink_0().child(s))
                    })
                    .child(div().flex_1().min_w_0().child(search_ctrl))
            } else {
                HStack::new()
                    .align(StackAlign::Center)
                    .gap(Space::Xs)
                    .when_some(sort_sel, |h, s| h.child(s))
                    .child(div().w(px(230.0)).child(search_ctrl))
            },
        );

    let leaderboard_el: AnyElement = if qualifying.is_empty() && outside.is_empty() {
        EmptyState::new("No matching relays")
            .description("Clear the filter box to inspect all 17 benchmarked relays.")
            .into_any_element()
    } else if compact {
        let mut list = VStack::new().gap(Space::Xs);
        for (i, r) in qualifying.iter().enumerate() {
            list = list.child(render_mobile_card(
                format!("#{}", i + 1),
                r,
                false,
                None,
                &theme,
                on_open_dossier.clone(),
                window,
                cx,
            ));
        }
        if !outside.is_empty() {
            list = list
                .child(
                    HStack::new()
                        .fill_width(true)
                        .pt_2()
                        .child(
                            Text::caption(format!(
                                "Outside {} gate ({})",
                                active_class.label(),
                                outside.len()
                            ))
                            .muted(),
                        ),
                );
            for (i, r) in outside.iter().enumerate() {
                list = list.child(render_mobile_card(
                    format!("#{}", qualifying.len() + i + 1),
                    r,
                    true,
                    Some(r.exclusion_reason(active_class)),
                    &theme,
                    on_open_dossier.clone(),
                    window,
                    cx,
                ));
            }
        }
        list.into_any_element()
    } else {
        let col_hdr = |label: &'static str, col: SortCol, width: f32| {
            let active = sort_col == col;
            let idx = SortCol::ALL.iter().position(|c| *c == col).unwrap_or(0);
            let cb = on_pick_sort.clone();
            Pressable::new(SharedString::from(format!("sb-hdr-{label}")))
                .w(px(width))
                .flex_shrink_0()
                .on_click(move |_, w, cx| cb(idx, w, cx))
                .child(
                    HStack::new()
                        .fill_width(true)
                        .justify(StackJustify::End)
                        .align(StackAlign::Center)
                        .gap(Space::Xxs)
                        .child(Text::caption(label).when(!active, |t| t.muted()))
                        .when(active, |h| {
                            h.child(
                                Icon::new(if sort_desc {
                                    Lucide::ArrowDown
                                } else {
                                    Lucide::ArrowUp
                                })
                                .size(px(12.0))
                                .color(theme.primary),
                            )
                        }),
                )
        };

        let table_header = HStack::new()
            .fill_width(true)
            .align(StackAlign::Center)
            .gap(Space::Md)
            .px_3()
            .py_2()
            .bg(theme.muted.opacity(0.38))
            .child(
                HStack::new()
                    .flex_1()
                    .min_w(px(190.0))
                    .child(Text::caption("Relay · Language · Storage").muted()),
            )
            .child(col_hdr("Capability", SortCol::Capability, 150.0))
            .child(col_hdr("Write", SortCol::WriteIngest, 92.0))
            .child(col_hdr("200k Read", SortCol::Read200k, 94.0))
            .child(col_hdr("Live p99", SortCol::FanoutP99, 74.0))
            .child(col_hdr("200k RAM", SortCol::Rss200k, 86.0))
            .child(col_hdr("Integrity", SortCol::Integrity, 142.0));

        let mut rows_col = VStack::new().gap(Space::None).child(table_header);
        for (i, r) in qualifying.iter().enumerate() {
            rows_col = rows_col.child(Separator::horizontal()).child(render_desktop_row(
                format!("#{}", i + 1),
                r,
                selected_relay == Some(r.id.as_str()),
                false,
                None,
                &theme,
                on_open_dossier.clone(),
                window,
                cx,
            ));
        }

        if !outside.is_empty() {
            rows_col = rows_col
                .child(Separator::horizontal())
                .child(
                    HStack::new()
                        .fill_width(true)
                        .align(StackAlign::Center)
                        .justify(StackJustify::Between)
                        .px_3()
                        .py_1p5()
                        .bg(theme.muted.opacity(0.24))
                        .child(
                            Text::caption(format!(
                                "Outside {} gate ({}) — click any row to inspect why",
                                active_class.label(),
                                outside.len()
                            ))
                            .muted(),
                        ),
                );
            for (i, r) in outside.iter().enumerate() {
                rows_col = rows_col
                    .child(Separator::horizontal())
                    .child(render_desktop_row(
                        format!("#{}", qualifying.len() + i + 1),
                        r,
                        selected_relay == Some(r.id.as_str()),
                        true,
                        Some(r.exclusion_reason(active_class)),
                        &theme,
                        on_open_dossier.clone(),
                        window,
                        cx,
                    ));
            }
        }

        Surface::card()
            .padding(Space::None)
            .overflow_hidden()
            .child(rows_col)
            .into_any_element()
    };

    Page::new("scoreboard-page")
        .max_width(Some(px(1280.0)))
        .gap(Space::Lg)
        .scroll(main_scroll)
        .child(summary_strip)
        .child(toolbar)
        .child(leaderboard_el)
        .into_any_element()
}
