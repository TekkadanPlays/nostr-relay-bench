use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use anthos_base::{
    resolve_pane_drop_zone, NodeId, PaneDropZone, PaneNode, PaneTree, PanelId, SplitAxis,
};
use anthos_core::{ActiveTheme, StyledExt as _};
use anthos_icons::Lucide;
use anthos_primitives::{child_id, slot_id, ControlSize, DragAxis, DragFrame, PointerDrag, Sizable};
use gpui::{
    canvas, div, prelude::*, px, size, AnyElement, App, Bounds, DispatchPhase, ElementId, Entity,
    IntoElement, MouseButton, MouseMoveEvent, MouseUpEvent, Pixels, Point, SharedString, Size,
    Window,
};

use super::{open_detached_dock_window, DockArea, DockPanelInfoFn, DockRenderPanelFn, DockTearOffFn};
use crate::icon_button::IconButton;
use crate::shell::{TabStrip, TabStripItem};

#[derive(Clone, Default)]
struct DockDragSession {
    dragging_panel: Option<PanelId>,
    drag_title: SharedString,
    start_pos: Point<Pixels>,
    current_pos: Point<Pixels>,
    active: bool,
    hovered_target: Option<(NodeId, PaneDropZone)>,
}

struct DockCtx<'a> {
    root_id: &'a ElementId,
    tree_ent: &'a Entity<PaneTree>,
    panel_info: &'a DockPanelInfoFn,
    render_panel: &'a DockRenderPanelFn,
    always_show_tabs: bool,
    allow_split_controls: bool,
    allow_close: bool,
    allow_drag_docking: bool,
    allow_tear_off: bool,
    on_tear_off: Option<&'a DockTearOffFn>,
    drag_session: &'a Entity<DockDragSession>,
    leaf_bounds: &'a Rc<RefCell<HashMap<NodeId, Bounds<Pixels>>>>,
}

pub(super) fn render_dock_root(
    area: DockArea,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let theme = cx.theme().clone();
    let root_opt = area.tree.read(cx).root.clone();
    let Some(root_node) = root_opt else {
        return div()
            .id(area.id)
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .text_xs()
            .text_color(theme.muted_foreground)
            .child(area.empty_label)
            .into_any_element();
    };

    let drag_session =
        window.use_keyed_state(slot_id(&area.id, "drag_session"), cx, |_, _| {
            DockDragSession::default()
        });
    let leaf_bounds_holder = window.use_keyed_state(
        slot_id(&area.id, "leaf_bounds"),
        cx,
        |_, _| Rc::new(RefCell::new(HashMap::<NodeId, Bounds<Pixels>>::new())),
    );
    let leaf_bounds = leaf_bounds_holder.read(cx).clone();
    leaf_bounds.borrow_mut().clear();

    let session_snap = drag_session.read(cx).clone();
    if session_snap.dragging_panel.is_some() {
        let sess_move = drag_session.clone();
        let bounds_move = leaf_bounds.clone();
        window.on_mouse_event(move |ev: &MouseMoveEvent, phase, _, cx| {
            if phase != DispatchPhase::Capture {
                return;
            }
            let pos = ev.position;
            let hit = bounds_move.borrow().iter().find_map(|(&lid, b)| {
                if b.contains(&pos) {
                    let rx = f32::from(pos.x - b.origin.x);
                    let ry = f32::from(pos.y - b.origin.y);
                    let zone = resolve_pane_drop_zone(
                        rx,
                        ry,
                        f32::from(b.size.width),
                        f32::from(b.size.height),
                    );
                    Some((lid, zone))
                } else {
                    None
                }
            });
            sess_move.update(cx, |s, cx| {
                if s.dragging_panel.is_none() {
                    return;
                }
                let dx = f32::from(pos.x - s.start_pos.x).abs();
                let dy = f32::from(pos.y - s.start_pos.y).abs();
                if dx > 6.0 || dy > 6.0 {
                    s.active = true;
                }
                s.current_pos = pos;
                if s.active {
                    s.hovered_target = hit;
                }
                cx.notify();
            });
        });

        let sess_up = drag_session.clone();
        let tree_up = area.tree.clone();
        window.on_mouse_event(move |ev: &MouseUpEvent, phase, _, cx| {
            if phase != DispatchPhase::Bubble || ev.button != MouseButton::Left {
                return;
            }
            let finished = sess_up.update(cx, |s, cx| {
                let prev = std::mem::take(s);
                cx.notify();
                prev
            });
            if finished.active
                && let Some(pid) = finished.dragging_panel
                && let Some((target_leaf, zone)) = finished.hovered_target
            {
                tree_up.update(cx, |t, cx| {
                    t.move_panel(pid, target_leaf, zone);
                    cx.notify();
                });
            }
        });
    }

    let ctx = DockCtx {
        root_id: &area.id,
        tree_ent: &area.tree,
        panel_info: &area.panel_info,
        render_panel: &area.render_panel,
        always_show_tabs: area.always_show_tabs,
        allow_split_controls: area.allow_split_controls,
        allow_close: area.allow_close,
        allow_drag_docking: area.allow_drag_docking,
        allow_tear_off: area.allow_tear_off,
        on_tear_off: area.on_tear_off.as_ref(),
        drag_session: &drag_session,
        leaf_bounds: &leaf_bounds,
    };
    let single_leaf = matches!(root_node, PaneNode::Tabs { .. });
    let ghost = (session_snap.active && session_snap.dragging_panel.is_some()).then(|| {
        div()
            .absolute()
            .left(session_snap.current_pos.x + px(8.0))
            .top(session_snap.current_pos.y + px(8.0))
            .px_2p5()
            .py_1()
            .rounded(theme.radius_md())
            .border_1()
            .border_color(theme.primary)
            .bg(theme.popover)
            .text_xs()
            .text_color(theme.popover_foreground)
            .elevation_md(&theme)
            .child(session_snap.drag_title.clone())
    });

    div()
        .id(area.id.clone())
        .relative()
        .size_full()
        .min_w_0()
        .min_h_0()
        .overflow_hidden()
        .child(render_node(&root_node, single_leaf, &ctx, window, cx))
        .children(ghost)
        .into_any_element()
}

fn render_node(
    node: &PaneNode,
    single_leaf: bool,
    ctx: &DockCtx<'_>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    match node {
        PaneNode::Tabs { id, panels, active } => render_leaf(*id, panels, *active, single_leaf, ctx, window, cx),
        PaneNode::Split {
            id,
            axis,
            ratios,
            children,
        } => render_split(*id, *axis, ratios, children, ctx, window, cx),
    }
}

fn render_leaf(
    leaf_id: NodeId,
    panels: &[PanelId],
    active: usize,
    single_leaf: bool,
    ctx: &DockCtx<'_>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let theme = cx.theme().clone();
    let act_idx = active.min(panels.len().saturating_sub(1));
    let active_panel = panels.get(act_idx).cloned();
    let show_header = ctx.always_show_tabs || !single_leaf || panels.len() > 1;
    let sess_snap = ctx.drag_session.read(cx).clone();
    let hovered_zone = (sess_snap.active)
        .then_some(sess_snap.hovered_target)
        .flatten()
        .and_then(|(nid, z)| (nid == leaf_id).then_some(z));

    let header = show_header.then(|| {
        let strip_id = child_id(ctx.root_id, "leaf", leaf_id.0 as usize);
        let tab_items: Vec<TabStripItem> = panels
            .iter()
            .enumerate()
            .map(|(t_idx, pid)| {
                let info = (ctx.panel_info)(pid);
                let title_drag = info.title.clone();
                let tr_sel = ctx.tree_ent.clone();
                let mut item = TabStripItem::new(
                    SharedString::from(format!("dock-tab-{}-{}", leaf_id.0, pid.0)),
                    info.title,
                )
                .active(t_idx == act_idx)
                .modified(info.modified)
                .on_select(move |_, _, app| {
                    tr_sel.update(app, |t, cx| {
                        t.set_active_tab(leaf_id, t_idx);
                        cx.notify();
                    });
                });
                if let Some(ic) = info.icon {
                    item = item.icon(ic);
                }
                if ctx.allow_drag_docking {
                    let sess_drag = ctx.drag_session.clone();
                    let pid_drag = pid.clone();
                    item = item.on_drag_start(move |pos, _, app| {
                        sess_drag.update(app, |s, cx| {
                            s.dragging_panel = Some(pid_drag.clone());
                            s.drag_title = title_drag.clone();
                            s.start_pos = pos;
                            s.current_pos = pos;
                            s.active = false;
                            s.hovered_target = None;
                            cx.notify();
                        });
                    });
                }
                if ctx.allow_close && info.closable {
                    let tr_cls = ctx.tree_ent.clone();
                    let pid_cls = pid.0.clone();
                    item = item.on_close(move |_, _, app| {
                        tr_cls.update(app, |t, cx| {
                            t.close_panel(&pid_cls);
                            cx.notify();
                        });
                    });
                }
                item
            })
            .collect();

        let split_trailing = ((ctx.allow_split_controls && panels.len() >= 2)
            || (ctx.allow_tear_off && active_panel.is_some()))
        .then(|| {
            let pid_h = active_panel.as_ref().map(|p| p.0.clone()).unwrap_or_default();
            let pid_v = pid_h.clone();
            let tr_h = ctx.tree_ent.clone();
            let tr_v = ctx.tree_ent.clone();
            let can_split = ctx.allow_split_controls && panels.len() >= 2;
            let tear_panel = active_panel.clone();
            let tree_tear = ctx.tree_ent.clone();
            let custom_tear = ctx.on_tear_off.cloned();
            let pinfo_tear = ctx.panel_info.clone();
            let prend_tear = ctx.render_panel.clone();

            div()
                .flex()
                .items_center()
                .gap_0p5()
                .when(can_split, |d| {
                    d.child(
                        IconButton::new(
                            SharedString::from(format!("dock-sh-{}", leaf_id.0)),
                            Lucide::Columns,
                            "Split Right",
                        )
                        .with_control_size(ControlSize::Xs)
                        .on_click(move |_, _, app| {
                            let p = pid_h.clone();
                            tr_h.update(app, |t, cx| {
                                split_out_active_tab(t, leaf_id, &p, SplitAxis::Horizontal);
                                cx.notify();
                            });
                        }),
                    )
                    .child(
                        IconButton::new(
                            SharedString::from(format!("dock-sv-{}", leaf_id.0)),
                            Lucide::Rows2,
                            "Split Down",
                        )
                        .with_control_size(ControlSize::Xs)
                        .on_click(move |_, _, app| {
                            let p = pid_v.clone();
                            tr_v.update(app, |t, cx| {
                                split_out_active_tab(t, leaf_id, &p, SplitAxis::Vertical);
                                cx.notify();
                            });
                        }),
                    )
                })
                .when_some(ctx.allow_tear_off.then_some(tear_panel).flatten(), |d, pid_pop| {
                    d.child(
                        IconButton::new(
                            SharedString::from(format!("dock-pop-{}", leaf_id.0)),
                            Lucide::ExternalLink,
                            "Pop Out Panel",
                        )
                        .with_control_size(ControlSize::Xs)
                        .on_click(move |_, win, app| {
                            let panel_id = pid_pop.clone();
                            let tree_for_win = tree_tear.clone();
                            tree_tear.update(app, |t, cx| {
                                t.tear_off_panel(&panel_id.0);
                                cx.notify();
                            });
                            if let Some(ref cb) = custom_tear {
                                cb(panel_id, win, app);
                            } else {
                                open_detached_dock_window(
                                    tree_for_win,
                                    panel_id,
                                    pinfo_tear.clone(),
                                    prend_tear.clone(),
                                    app,
                                );
                            }
                        }),
                    )
                })
        });

        let mut strip = TabStrip::new(strip_id)
            .with_control_size(ControlSize::Sm)
            .tabs(tab_items);
        if let Some(tr) = split_trailing {
            strip = strip.trailing(tr);
        }
        strip
    });

    let body = match active_panel {
        Some(ref pid) => (ctx.render_panel)(pid, window, cx),
        None => div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .text_xs()
            .text_color(theme.muted_foreground)
            .child("Empty pane")
            .into_any_element(),
    };

    let bounds_map = ctx.leaf_bounds.clone();
    let leaf_tracker = canvas(
        move |bounds, _, _| {
            bounds_map.borrow_mut().insert(leaf_id, bounds);
        },
        |_, _, _, _| {},
    )
    .absolute()
    .inset_0()
    .size_full();

    let drop_overlay = hovered_zone.map(|zone| {
        let mut indicator = div()
            .absolute()
            .rounded(theme.radius_sm())
            .border_2()
            .border_color(theme.primary)
            .bg(theme.primary.opacity(0.18));
        indicator = match zone {
            PaneDropZone::Center => indicator.inset_2(),
            PaneDropZone::Left => indicator.top_1().bottom_1().left_1().w(gpui::relative(0.48)),
            PaneDropZone::Right => indicator.top_1().bottom_1().right_1().w(gpui::relative(0.48)),
            PaneDropZone::Top => indicator.left_1().right_1().top_1().h(gpui::relative(0.48)),
            PaneDropZone::Bottom => indicator.left_1().right_1().bottom_1().h(gpui::relative(0.48)),
        };
        indicator
    });

    div()
        .id(child_id(ctx.root_id, "pane", leaf_id.0 as usize))
        .relative()
        .size_full()
        .min_w_0()
        .min_h_0()
        .overflow_hidden()
        .flex()
        .flex_col()
        .bg(theme.background)
        .child(leaf_tracker)
        .children(header)
        .child(
            div()
                .flex_1()
                .w_full()
                .min_w_0()
                .min_h_0()
                .overflow_hidden()
                .flex()
                .flex_col()
                .child(body),
        )
        .children(drop_overlay)
        .into_any_element()
}

fn split_out_active_tab(tree: &mut PaneTree, leaf_id: NodeId, panel_id: &str, axis: SplitAxis) {
    if panel_id.is_empty() {
        return;
    }
    if tree.close_panel(panel_id) {
        let new_leaf = tree.split_pane(leaf_id, axis, panel_id, false, 0.5);
        if new_leaf.is_none() {
            tree.ensure_panel(panel_id);
        }
    }
}

fn render_split(
    split_id: NodeId,
    axis: SplitAxis,
    ratios: &[f32],
    children: &[PaneNode],
    ctx: &DockCtx<'_>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let theme = cx.theme().clone();
    let split_key = child_id(ctx.root_id, "split", split_id.0 as usize);
    let size_state = window.use_keyed_state(slot_id(&split_key, "size"), cx, |_, _| {
        Cell::new(size(px(800.0), px(500.0)))
    });
    let size_probe = {
        let st = size_state.clone();
        canvas(
            move |bounds, _win, cx| {
                if bounds.size.width > px(1.0) && bounds.size.height > px(1.0) {
                    st.read(cx).set(bounds.size);
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0()
        .size_full()
    };

    let n = children.len().max(1);
    let mut row_items: Vec<AnyElement> = Vec::with_capacity(children.len() * 2);
    for (idx, child) in children.iter().enumerate() {
        let ratio = ratios.get(idx).copied().unwrap_or(1.0 / n as f32).max(0.05);
        let mut cell = div()
            .id(child_id(&split_key, "cell", idx))
            .flex_1()
            .min_w_0()
            .min_h_0()
            .flex_basis(px(0.0))
            .overflow_hidden();
        cell.style().flex_grow = Some(ratio);
        cell.style().flex_shrink = Some(1.0);
        cell = match axis {
            SplitAxis::Horizontal => cell.h_full(),
            SplitAxis::Vertical => cell.w_full(),
        };
        row_items.push(cell.child(render_node(child, false, ctx, window, cx)).into_any_element());

        if idx + 1 < children.len() {
            let drag_axis = match axis {
                SplitAxis::Horizontal => DragAxis::Horizontal,
                SplitAxis::Vertical => DragAxis::Vertical,
            };
            let handle_id = child_id(&split_key, "sep", idx);
            let bar = match axis {
                SplitAxis::Horizontal => div()
                    .id(slot_id(&handle_id, "bar"))
                    .role(gpui::Role::Splitter)
                    .aria_label("Resize docked panes")
                    .aria_orientation(gpui::Orientation::Horizontal)
                    .w(px(5.0))
                    .h_full()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .hover(|s| s.bg(theme.ring.opacity(0.20)))
                    .child(div().w_px().h_full().bg(theme.border)),
                SplitAxis::Vertical => div()
                    .id(slot_id(&handle_id, "bar"))
                    .role(gpui::Role::Splitter)
                    .aria_label("Resize docked panes")
                    .aria_orientation(gpui::Orientation::Vertical)
                    .h(px(5.0))
                    .w_full()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .hover(|s| s.bg(theme.ring.opacity(0.20)))
                    .child(div().h_px().w_full().bg(theme.border)),
            };
            let tr_drag = ctx.tree_ent.clone();
            let sz_ref = size_state.clone();
            let drag_el = PointerDrag::new(handle_id, bar)
                .axis(drag_axis)
                .on_drag_move(move |frame: DragFrame, _win, app| {
                    let s: Size<gpui::Pixels> = sz_ref.read(app).get();
                    let span = match axis {
                        SplitAxis::Horizontal => f32::from(s.width).max(1.0),
                        SplitAxis::Vertical => f32::from(s.height).max(1.0),
                    };
                    let delta = match axis {
                        SplitAxis::Horizontal => f32::from(frame.delta.x),
                        SplitAxis::Vertical => f32::from(frame.delta.y),
                    } / span;
                    if delta.abs() >= 0.0005 {
                        tr_drag.update(app, |t, cx| {
                            t.set_split_ratio(split_id, idx, delta);
                            cx.notify();
                        });
                    }
                });
            row_items.push(drag_el.into_any_element());
        }
    }

    let mut container = div()
        .id(split_key)
        .relative()
        .size_full()
        .min_w_0()
        .min_h_0()
        .overflow_hidden()
        .flex();
    if axis == SplitAxis::Vertical {
        container = container.flex_col();
    }
    container.child(size_probe).children(row_items).into_any_element()
}
