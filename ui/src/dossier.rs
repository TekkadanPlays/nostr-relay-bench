use std::collections::HashMap;

use anthos_kit::charts::{ChartContainer, ChartSeries, CurveType, LineChart};
use anthos_kit::prelude_strict::*;
use anthos_kit::raw::{div, linear_color_stop, linear_gradient, rgb, ColorSpace, Hsla};
use anthos_kit::{DescriptionList, HoverCard};

use crate::model::{
    compute_workload_bullets, format_opt, format_rate, AreaId, ComputedRelay, RunData,
    WorkloadBaseline,
};

fn bullet_bar(
    primary_pos: f32,
    rival_pos: Option<f32>,
    median_pos: f32,
    primary_ok: bool,
    primary_wins: Option<bool>,
    theme: &Theme,
) -> AnyElement {
    let p_pct = (primary_pos.clamp(0.0, 1.0) * 100.0).round() as u32;
    let m_left = (median_pos.clamp(0.02, 0.98) * 100.0).round() as u32;
    let fill_col: Hsla = if !primary_ok {
        theme.destructive.opacity(0.65)
    } else if primary_wins == Some(true) {
        rgb(0x10b981).into()
    } else {
        rgb(0x38bdf8).into()
    };

    div()
        .relative()
        .w_full()
        .h(px(7.0))
        .rounded(px(3.0))
        .bg(theme.muted.opacity(0.75))
        .overflow_hidden()
        .child(
            div()
                .h_full()
                .w(gpui::relative((p_pct as f32) / 100.0))
                .rounded(px(3.0))
                .bg(fill_col),
        )
        .child(
            div()
                .absolute()
                .top(px(0.0))
                .bottom(px(0.0))
                .left(gpui::relative((m_left as f32) / 100.0))
                .w(px(1.5))
                .bg(theme.muted_foreground.opacity(0.85)),
        )
        .when_some(rival_pos, |d, rpos| {
            let r_left = (rpos.clamp(0.02, 0.97) * 100.0).round() as u32;
            d.child(
                div()
                    .absolute()
                    .top(px(0.0))
                    .bottom(px(0.0))
                    .left(gpui::relative((r_left as f32) / 100.0))
                    .w(px(3.0))
                    .rounded(px(1.5))
                    .bg(rgb(0xf59e0b)),
            )
        })
        .into_any_element()
}

#[allow(clippy::too_many_arguments)]
pub fn render_dossier_sheet(
    open: bool,
    run: Option<&RunData>,
    relays: &[ComputedRelay],
    baselines: &HashMap<&'static str, WorkloadBaseline>,
    primary: Option<&ComputedRelay>,
    rival: Option<&ComputedRelay>,
    area_filter: Option<AreaId>,
    on_open_change: impl Fn(bool, &mut Window, &mut App) + 'static,
    on_select_rival: impl Fn(Option<String>, &mut Window, &mut App) + 'static + Clone,
    on_select_area: impl Fn(usize, &mut Window, &mut App) + 'static + Clone,
    on_open_relay: impl Fn(String, &mut Window, &mut App) + 'static + Clone,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let vp = resolve_viewport(window, cx);
    let compact = vp.class.is_compact();
    let vp_size = window.viewport_size();
    let theme = cx.theme().clone();

    let Some(pri) = primary else {
        return ModalShell::new("bench-dossier-sheet")
            .open(false)
            .on_open_change(on_open_change)
            .into_any_element();
    };

    let stack = if pri.db == "—" {
        pri.language.clone()
    } else {
        format!("{} · {}", pri.language, pri.db)
    };
    let title = format!(
        "{}  —  Capability {}",
        pri.name,
        format_opt(pri.capability, 1)
    );
    let desc = format!("{} · {} · Perf Index {}", pri.version, stack, format_opt(pri.perf_index, 0));

    // Peer selector options for optional side-by-side comparison inside the sheet
    let mut peers: Vec<&ComputedRelay> = relays
        .iter()
        .filter(|r| !r.perf_skipped && r.perf_index.is_some() && r.id != pri.id)
        .collect();
    peers.sort_by(|a, b| {
        b.capability
            .unwrap_or(0.0)
            .total_cmp(&a.capability.unwrap_or(0.0))
            .then_with(|| a.name.cmp(&b.name))
    });
    let peer_ids: Vec<Option<String>> = std::iter::once(None)
        .chain(peers.iter().map(|r| Some(r.id.clone())))
        .collect();
    let selected_idx = rival
        .and_then(|riv| peer_ids.iter().position(|o| o.as_deref() == Some(riv.id.as_str())))
        .unwrap_or(0);

    let cb_riv = on_select_rival.clone();
    let mut compare_sel = Select::new("dos-compare-sel", "Compare against")
        .size(ControlSize::Sm)
        .selected(Some(selected_idx))
        .on_select(move |idx, w, cx| {
            let next = peer_ids.get(idx).cloned().flatten();
            cb_riv(next, w, cx);
        });
    compare_sel = compare_sel.option("none", "vs Field Median (100)");
    for p in &peers {
        compare_sel = compare_sel.option(
            p.id.clone(),
            format!("vs {} ({})", p.name, format_opt(p.capability, 1)),
        );
    }

    let spec_txt = if pri.required_total > 0 {
        format!("{}/{} NIP-01", pri.required_pass, pri.required_total)
    } else {
        "No tester".to_owned()
    };
    let sig_txt = match pri.validates_dup_sig {
        Some(true) => "OK-sig verified",
        Some(false) => "dup-OK fast path",
        None => "dup-sig N/A",
    };
    let crash_txt = if pri.crash_status.as_deref() == Some("ok") {
        pri.crash_recovery_ms
            .map(|m| format!("SIGKILL 32/32 ({m:.0}ms)"))
            .unwrap_or_else(|| "SIGKILL 32/32".to_owned())
    } else {
        format!("SIGKILL {}", pri.crash_status.as_deref().unwrap_or("—"))
    };

    let repo_btn = pri.repo.as_ref().map(|url| {
        let u = url.clone();
        Button::new("dos-repo-btn", "Repository")
            .size(ButtonSize::Xs)
            .variant(ButtonVariant::Link)
            .icon(Lucide::ExternalLink)
            .on_click(move |_, _, cx| cx.open_url(&u))
    });

    let top_meta = VStack::new()
        .gap(Space::Sm)
        .child(
            HStack::new()
                .fill_width(true)
                .wrap(true)
                .align(StackAlign::Center)
                .justify(StackJustify::Between)
                .gap(Space::Xs)
                .child(
                    HStack::new()
                        .wrap(true)
                        .gap(Space::Xxs)
                        .child(
                            Badge::new(spec_txt)
                                .variant(if pri.qualifies_spec {
                                    BadgeVariant::Success
                                } else {
                                    BadgeVariant::Destructive
                                })
                                .size(ControlSize::Xs),
                        )
                        .child(
                            Badge::new(sig_txt)
                                .variant(if pri.validates_dup_sig == Some(true) {
                                    BadgeVariant::Secondary
                                } else {
                                    BadgeVariant::Outline
                                })
                                .size(ControlSize::Xs),
                        )
                        .child(
                            Badge::new(crash_txt)
                                .variant(if pri.qualifies_crash_safe {
                                    BadgeVariant::Success
                                } else {
                                    BadgeVariant::Outline
                                })
                                .size(ControlSize::Xs),
                        )
                        .when_some(repo_btn, |h, b| h.child(b)),
                )
                .child(div().w(px(210.0)).max_w_full().child(compare_sel)),
        );

    // Cumulative Headline Metrics Strip inside sheet
    let read_val = pri.qps_200k.or(pri.qps_50k);
    let rss_val = pri.rss_200k.or(pri.rss_50k);
    let kpis = ResponsiveGrid::new("dos-kpi-grid")
        .cols(2, 4, 4)
        .gap(Space::Xs)
        .child(
            Surface::muted()
                .padding(Space::Sm)
                .gap(Space::None)
                .child(Text::caption("Public Write").muted())
                .child(Text::label(format_rate(pri.write_evs, "ev/s"))),
        )
        .child(
            Surface::muted()
                .padding(Space::Sm)
                .gap(Space::None)
                .child(Text::caption("200k Read").muted())
                .child(Text::label(format_rate(read_val, "q/s"))),
        )
        .child(
            Surface::muted()
                .padding(Space::Sm)
                .gap(Space::None)
                .child(Text::caption("Fan-out p99").muted())
                .child(Text::label(format_rate(pri.fanout_p99_ms, "ms"))),
        )
        .child(
            Surface::muted()
                .padding(Space::Sm)
                .gap(Space::None)
                .child(Text::caption("200k RAM").muted())
                .child(Text::label(
                    rss_val
                        .map(|m| format!("{m:.0} MB"))
                        .unwrap_or_else(|| "—".to_owned()),
                )),
        );

    // 9-Area Horizontal Profile
    let mut max_area = 200.0_f64;
    for a in AreaId::ALL {
        if let Some(Some(v)) = pri.area_scores.get(&a) {
            max_area = max_area.max(*v);
        }
        if let Some(riv) = rival
            && let Some(Some(v)) = riv.area_scores.get(&a)
        {
            max_area = max_area.max(*v);
        }
    }
    let median_pct = (100.0 / max_area).clamp(0.05, 0.95) as f32;
    let oklab_primary = linear_gradient(
        90.0,
        linear_color_stop(rgb(0x0ea5e9), 0.0),
        linear_color_stop(rgb(0x38bdf8), 1.0),
    )
    .color_space(ColorSpace::Oklab);

    let mut areas_col = VStack::new().gap(Space::Xs);
    for area in AreaId::ALL {
        let p_sc = pri.area_scores.get(&area).and_then(|o| *o);
        let r_sc = rival.and_then(|r| r.area_scores.get(&area).and_then(|o| *o));
        let pw = p_sc
            .map(|v| (v / max_area).clamp(0.02, 1.0) as f32)
            .unwrap_or(0.0);
        let rw = r_sc.map(|v| (v / max_area).clamp(0.02, 1.0) as f32);
        areas_col = areas_col.child(
            HStack::new()
                .fill_width(true)
                .align(StackAlign::Center)
                .gap(Space::Sm)
                .child(
                    div()
                        .w(px(122.0))
                        .flex_shrink_0()
                        .child(Text::caption(area.label()).truncate()),
                )
                .child(
                    VStack::new()
                        .flex_1()
                        .min_w_0()
                        .gap(Space::Xxs)
                        .child(
                            div()
                                .relative()
                                .w_full()
                                .h(px(7.0))
                                .rounded(px(3.0))
                                .bg(theme.muted.opacity(0.65))
                                .overflow_hidden()
                                .child(div().h_full().w(gpui::relative(pw)).bg(oklab_primary))
                                .child(
                                    div()
                                        .absolute()
                                        .top(px(0.0))
                                        .bottom(px(0.0))
                                        .left(gpui::relative(median_pct))
                                        .w(px(1.5))
                                        .bg(theme.muted_foreground.opacity(0.85)),
                                ),
                        )
                        .when_some(rw, |v, r_w| {
                            v.child(
                                div()
                                    .relative()
                                    .w_full()
                                    .h(px(5.0))
                                    .rounded(px(3.0))
                                    .bg(theme.muted.opacity(0.45))
                                    .overflow_hidden()
                                    .child(div().h_full().w(gpui::relative(r_w)).bg(rgb(0xf59e0b))),
                            )
                        }),
                )
                .child(
                    div()
                        .w(px(84.0))
                        .flex_shrink_0()
                        .text_right()
                        .text_xs()
                        .text_color(theme.foreground)
                        .child(match r_sc {
                            Some(rv) => format!("{} vs {rv:.0}", format_opt(p_sc, 0)),
                            None => format_opt(p_sc, 0),
                        }),
                ),
        );
    }

    // Scaling curves: Primary + optional Rival (or runner-up Crash-Safe peer if none selected)
    let mut chart_cohort: Vec<&ComputedRelay> = Vec::with_capacity(2);
    if !pri.perf_skipped {
        chart_cohort.push(pri);
    }
    if let Some(riv) = rival
        && !riv.perf_skipped
    {
        chart_cohort.push(riv);
    } else if let Some(top_peer) = peers.first()
        && chart_cohort.len() < 2
    {
        chart_cohort.push(*top_peer);
    }

    let qps_series: Vec<ChartSeries> = chart_cohort
        .iter()
        .enumerate()
        .filter_map(|(i, r)| {
            let v10 = r.qps_10k? as f32;
            let v50 = r.qps_50k.unwrap_or(v10 as f64) as f32;
            let v200 = r.qps_200k.unwrap_or(v50 as f64) as f32;
            Some(ChartSeries::new(r.name.clone(), vec![v10, v50, v200], i))
        })
        .collect();
    let rss_series: Vec<ChartSeries> = chart_cohort
        .iter()
        .enumerate()
        .filter_map(|(i, r)| {
            let r10 = r.rss_10k.or(r.rss_50k)? as f32;
            let r50 = r.rss_50k.unwrap_or(r10 as f64) as f32;
            let r200 = r.rss_200k.unwrap_or(r50 as f64) as f32;
            Some(ChartSeries::new(r.name.clone(), vec![r10, r50, r200], i))
        })
        .collect();

    let scale_charts = ResponsiveGrid::new("dos-scale-grid")
        .cols(1, 2, 2)
        .gap(Space::Sm)
        .child(
            ChartContainer::new("dos-qps-card", "Read QPS Scaling")
                .child(if qps_series.is_empty() {
                    EmptyState::new("No QPS curve").into_any_element()
                } else {
                    LineChart::new("dos-qps-line", vec!["10k", "50k", "200k"], qps_series)
                        .curve(CurveType::Monotone)
                        .show_dots(true)
                        .show_y_axis(true)
                        .show_legend(true)
                        .height(164.0)
                        .into_any_element()
                }),
        )
        .child(
            ChartContainer::new("dos-rss-card", "RSS Memory (MB)")
                .child(if rss_series.is_empty() {
                    EmptyState::new("No RSS curve").into_any_element()
                } else {
                    LineChart::new("dos-rss-line", vec!["10k", "50k", "200k"], rss_series)
                        .curve(CurveType::Monotone)
                        .show_dots(true)
                        .show_y_axis(true)
                        .show_legend(true)
                        .height(164.0)
                        .into_any_element()
                }),
        );

    // Spec, Dup-Sig & Crash Forensics
    let forged_m = run
        .and_then(|rn| rn.relays.get(&pri.id))
        .and_then(|r| r.metrics.get("forged_dup"));
    let crash_m = run
        .and_then(|rn| rn.relays.get(&pri.id))
        .and_then(|r| r.metrics.get("crash_probe"));
    let sig_detail = match pri.validates_dup_sig {
        Some(true) => "Verified before OK",
        Some(false) => "dup-OK fast path (still discards forged payload)",
        None => "—",
    };
    let forged_detail = forged_m
        .map(|m| {
            format!(
                "{} · stored {} · leaked {} · unverified_dup {}",
                m.status.as_deref().unwrap_or("—"),
                m.corrupted_stored.unwrap_or(0),
                m.forged_live_leaked.unwrap_or(0),
                m.unverified_dup_ok_true.unwrap_or(0)
            )
        })
        .unwrap_or_else(|| "—".to_owned());
    let crash_detail = crash_m
        .map(|m| {
            format!(
                "{} · survived {}/{} · recovery {}",
                m.status.as_deref().unwrap_or("—"),
                m.survived.unwrap_or(0),
                m.sent.unwrap_or(0),
                pri.crash_recovery_ms
                    .map(|ms| format!("{ms:.0} ms"))
                    .unwrap_or_else(|| "—".to_owned())
            )
        })
        .unwrap_or_else(|| "—".to_owned());
    let failed_txt = if pri.failed_checks.is_empty() {
        "None (all required checks passed)".to_owned()
    } else {
        pri.failed_checks.join(", ")
    };

    let mut audit_dl = DescriptionList::horizontal()
        .columns(if compact { 1 } else { 2 })
        .with_control_size(ControlSize::Sm)
        .item("Duplicate-Sig Gate", sig_detail, 1)
        .item("forged_dup Audit", forged_detail, 1)
        .item("SIGKILL Probe", crash_detail, 1)
        .item("Failed Tester Checks", failed_txt, 1);
    if let Some(ref notes) = pri.notes {
        audit_dl = audit_dl.item("Notes", notes.clone(), if compact { 1 } else { 2 });
    }

    // Granular Workloads
    let sel_area_idx = area_filter
        .map(|a| AreaId::ALL.iter().position(|x| *x == a).unwrap_or(0) + 1)
        .unwrap_or(0);
    let mut area_pills = HStack::new().wrap(true).gap(Space::Xxs);
    let cb0 = on_select_area.clone();
    area_pills = area_pills.child(
        Button::new("dos-area-0", "All 9")
            .size(ButtonSize::Xs)
            .variant(if sel_area_idx == 0 {
                ButtonVariant::Secondary
            } else {
                ButtonVariant::Outline
            })
            .on_click(move |_, w, cx| cb0(0, w, cx)),
    );
    for (i, a) in AreaId::ALL.iter().enumerate() {
        let idx = i + 1;
        let active = sel_area_idx == idx;
        let cb = on_select_area.clone();
        area_pills = area_pills.child(
            Button::new(SharedString::from(format!("dos-area-{idx}")), a.short())
                .size(ButtonSize::Xs)
                .variant(if active {
                    ButtonVariant::Secondary
                } else {
                    ButtonVariant::Outline
                })
                .on_click(move |_, w, cx| cb(idx, w, cx)),
        );
    }

    let mut workload_list = VStack::new().gap(Space::Xxs);
    if let Some(rn) = run {
        let bullets = compute_workload_bullets(rn, relays, baselines, pri, rival, area_filter, "");
        for (idx, row) in bullets.iter().enumerate() {
            let ok = row.primary_status == "ok";
            let readout = match &row.primary_p99 {
                Some(p99) if ok => format!("{} ({p99})", row.primary_display),
                _ => row.primary_display.clone(),
            };
            let best_btn = match (&row.leader_id, &row.leader_name) {
                (Some(lid), Some(lname)) => {
                    let target = lid.clone();
                    let cb = on_open_relay.clone();
                    Button::new(
                        SharedString::from(format!("dos-ldr-{idx}-{}", row.id)),
                        format!("{lname} {}", row.leader_display),
                    )
                    .size(ButtonSize::Xs)
                    .variant(ButtonVariant::Ghost)
                    .on_click(move |_, w, cx| cb(target.clone(), w, cx))
                    .into_any_element()
                }
                _ => Text::caption("—").muted().into_any_element(),
            };
            let label_el = HoverCard::new(SharedString::from(format!("dos-hc-{}", row.id)))
                .width(px(260.0))
                .trigger(Text::caption(row.label).truncate())
                .content(
                    VStack::new()
                        .gap(Space::Xxs)
                        .child(Text::label(row.label))
                        .child(Text::caption(row.description).muted())
                        .child(Text::caption(format!("Field Median: {}", row.median_display))),
                );

            workload_list = workload_list.child(
                HStack::new()
                    .fill_width(true)
                    .align(StackAlign::Center)
                    .gap(Space::Xs)
                    .child(div().w(px(145.0)).min_w_0().child(label_el))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(70.0))
                            .child(bullet_bar(
                                row.primary_pos,
                                row.rival_pos,
                                row.median_pos,
                                ok,
                                row.primary_wins,
                                &theme,
                            )),
                    )
                    .child(
                        div()
                            .w(px(110.0))
                            .text_right()
                            .child(Text::caption(readout).when(!ok, |t| t.muted())),
                    )
                    .when(!compact, |h| {
                        h.child(div().w(px(115.0)).flex().justify_end().child(best_btn))
                    }),
            );
        }
    }

    let modal_w = if compact {
        vp_size.width
    } else {
        px(680.0)
    };
    let max_body_h = (vp_size.height - px(120.0)).max(px(280.0));

    let shell = ModalShell::new("bench-dossier-sheet")
        .open(open)
        .priority(70)
        .layout(ModalLayout::Edge(Side::Right))
        .width(modal_w)
        .h_full()
        .max_body_height(max_body_h)
        .title(title)
        .description(desc)
        .on_open_change(on_open_change);

    shell
        .child(
            VStack::new()
                .gap(Space::Md)
                .child(top_meta)
                .child(kpis)
                .child(Separator::horizontal())
                .child(Text::label("9-Area Capability Profile (Median = 100)"))
                .child(areas_col)
                .child(Separator::horizontal())
                .child(scale_charts)
                .child(Separator::horizontal())
                .child(Text::label("Spec, Dup-Sig & Crash Forensics"))
                .child(audit_dl)
                .child(Separator::horizontal())
                .child(Text::label("Workload Breakdown (41 Tests)"))
                .child(area_pills)
                .child(workload_list),
        )
        .into_any_element()
}
