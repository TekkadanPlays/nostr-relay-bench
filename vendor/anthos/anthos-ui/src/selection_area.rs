//! Read-only text selection (`SelectionArea` and `SelectableText`) supporting drag-to-select,
//! double-click word / triple-click block selection, multi-paragraph selection, clickable inline
//! link ranges, and `Ctrl+C` / `Cmd+C` clipboard copy + `Ctrl+A` / `Cmd+A` select-all.

use std::{
    cell::{Cell, RefCell},
    ops::Range,
    rc::Rc,
};

use anthos_core::{refine_style, ActiveTheme};
use anthos_primitives::slot_id;
use gpui::{
    div, fill, prelude::*, px, AnyElement, App, Bounds, ClipboardItem, CursorStyle, DispatchPhase,
    Element, ElementId, Entity, FocusHandle, GlobalElementId, Hitbox, HitboxBehavior,
    InspectorElementId, IntoElement, KeyDownEvent, LayoutId, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, ParentElement, Pixels, Point, RenderOnce, SharedString, Size,
    StyleRefinement, Styled, StyledText, TextLayout, Window,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct SelectionEndpoint {
    block: usize,
    offset: usize,
}

#[derive(Clone, Debug, Default)]
struct BlockRecord {
    text: SharedString,
    bounds: Bounds<Pixels>,
}

/// Shared selection state for a [`SelectionArea`] or standalone [`SelectableText`].
#[derive(Default)]
pub struct SelectionAreaState {
    anchor: Option<SelectionEndpoint>,
    head: Option<SelectionEndpoint>,
    dragging: bool,
    mouse_down_pos: Option<Point<Pixels>>,
    mouse_down_point: Option<SelectionEndpoint>,
    blocks: Rc<RefCell<Vec<BlockRecord>>>,
}

impl SelectionAreaState {
    fn normalized_range(&self) -> Option<(SelectionEndpoint, SelectionEndpoint)> {
        let a = self.anchor?;
        let b = self.head?;
        if a <= b {
            Some((a, b))
        } else {
            Some((b, a))
        }
    }

    pub fn has_selection(&self) -> bool {
        matches!(self.normalized_range(), Some((a, b)) if a != b)
    }

    pub fn clear(&mut self) {
        self.anchor = None;
        self.head = None;
        self.dragging = false;
        self.mouse_down_pos = None;
        self.mouse_down_point = None;
    }

    pub fn select_all(&mut self) {
        let blocks = self.blocks.borrow();
        if blocks.is_empty() {
            return;
        }
        let last_ix = blocks.len() - 1;
        let last_len = blocks[last_ix].text.len();
        self.anchor = Some(SelectionEndpoint {
            block: 0,
            offset: 0,
        });
        self.head = Some(SelectionEndpoint {
            block: last_ix,
            offset: last_len,
        });
        self.dragging = false;
    }

    /// Returns the currently selected UTF-8 text across one or more blocks.
    pub fn selected_text(&self) -> String {
        let Some((start, end)) = self.normalized_range() else {
            return String::new();
        };
        if start == end {
            return String::new();
        }
        let blocks = self.blocks.borrow();
        let mut out = String::new();
        let mut first = true;
        for (ix, blk) in blocks.iter().enumerate() {
            if ix < start.block || ix > end.block {
                continue;
            }
            let len = blk.text.len();
            let lo = if ix == start.block {
                start.offset.min(len)
            } else {
                0
            };
            let hi = if ix == end.block {
                end.offset.min(len)
            } else {
                len
            };
            if lo < hi {
                let lo = clamp_char_boundary(&blk.text, lo);
                let hi = clamp_char_boundary(&blk.text, hi);
                if lo < hi {
                    if !first {
                        out.push('\n');
                    }
                    first = false;
                    out.push_str(&blk.text[lo..hi]);
                }
            }
        }
        out
    }

    fn local_range_for_block(&self, block_idx: usize, text_len: usize) -> Option<Range<usize>> {
        let (start, end) = self.normalized_range()?;
        if start == end || block_idx < start.block || block_idx > end.block {
            return None;
        }
        let lo = if block_idx == start.block {
            start.offset.min(text_len)
        } else {
            0
        };
        let hi = if block_idx == end.block {
            end.offset.min(text_len)
        } else {
            text_len
        };
        if lo < hi {
            Some(lo..hi)
        } else {
            None
        }
    }
}

fn clamp_char_boundary(s: &str, mut ix: usize) -> usize {
    ix = ix.min(s.len());
    while ix > 0 && !s.is_char_boundary(ix) {
        ix -= 1;
    }
    ix
}

fn word_range_at(text: &str, ix: usize) -> Range<usize> {
    if text.is_empty() {
        return 0..0;
    }
    let ix = clamp_char_boundary(text, ix).min(text.len().saturating_sub(1));
    let is_word = |c: char| c.is_alphanumeric() || c == '_';

    let mut start = 0;
    let mut end = text.len();

    let mut hit_word = false;
    for (byte_ix, ch) in text.char_indices() {
        let next_ix = byte_ix + ch.len_utf8();
        if byte_ix <= ix && ix < next_ix {
            hit_word = is_word(ch);
            if !hit_word {
                return byte_ix..next_ix;
            }
            break;
        }
    }
    if !hit_word {
        return ix..ix;
    }

    for (byte_ix, ch) in text.char_indices() {
        if byte_ix <= ix {
            if !is_word(ch) {
                start = byte_ix + ch.len_utf8();
            }
        } else if !is_word(ch) {
            end = byte_ix;
            break;
        }
    }
    start..end
}

#[derive(Clone)]
pub(crate) struct ActiveSelectionArea {
    state: Entity<SelectionAreaState>,
    focus_handle: FocusHandle,
    next_block: Rc<Cell<usize>>,
    blocks: Rc<RefCell<Vec<BlockRecord>>>,
}

impl ActiveSelectionArea {
    pub(crate) fn claim_block(
        &self,
        text: SharedString,
    ) -> (usize, Entity<SelectionAreaState>, FocusHandle) {
        let ix = self.next_block.get();
        self.next_block.set(ix + 1);
        let mut blocks = self.blocks.borrow_mut();
        if ix >= blocks.len() {
            blocks.resize_with(ix + 1, BlockRecord::default);
        }
        blocks[ix].text = text;
        (ix, self.state.clone(), self.focus_handle.clone())
    }
}

thread_local! {
    static SELECTION_AREA_STACK: RefCell<Vec<ActiveSelectionArea>> = const { RefCell::new(Vec::new()) };
}

pub(crate) fn current_selection_area() -> Option<ActiveSelectionArea> {
    SELECTION_AREA_STACK.with(|s| s.borrow().last().cloned())
}

struct SelectionScopeGuard {
    pushed: bool,
}

impl SelectionScopeGuard {
    fn enter(ctx: ActiveSelectionArea, reset: bool) -> Self {
        if reset {
            ctx.next_block.set(0);
            ctx.blocks.borrow_mut().clear();
        }
        SELECTION_AREA_STACK.with(|s| s.borrow_mut().push(ctx));
        Self { pushed: true }
    }
}

impl Drop for SelectionScopeGuard {
    fn drop(&mut self) {
        if self.pushed {
            SELECTION_AREA_STACK.with(|s| {
                s.borrow_mut().pop();
            });
        }
    }
}

struct SelectionScopeElement {
    ctx: ActiveSelectionArea,
    child: AnyElement,
}

impl Element for SelectionScopeElement {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let _guard = SelectionScopeGuard::enter(self.ctx.clone(), true);
        (self.child.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _req: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let _guard = SelectionScopeGuard::enter(self.ctx.clone(), false);
        self.child.prepaint(window, cx);
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _req: &mut Self::RequestLayoutState,
        _pre: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let _guard = SelectionScopeGuard::enter(self.ctx.clone(), false);
        self.child.paint(window, cx);
    }
}

/// Container that enables cohesive drag-to-select and `Ctrl+C` / `Cmd+C` clipboard copy across
/// all nested [`Text`](crate::Text), [`Paragraph`](crate::Paragraph), [`Heading`](crate::Heading),
/// [`Lead`](crate::Lead), [`Blockquote`](crate::Blockquote), and [`RichText`](crate::RichText) prose.
#[derive(IntoElement)]
pub struct SelectionArea {
    id: ElementId,
    style: StyleRefinement,
    children: Vec<AnyElement>,
}

impl SelectionArea {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            style: StyleRefinement::default(),
            children: Vec::new(),
        }
    }
}

impl Styled for SelectionArea {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl ParentElement for SelectionArea {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

fn handle_selection_key_down(
    state_ent: &Entity<SelectionAreaState>,
    event: &KeyDownEvent,
    cx: &mut App,
) {
    let mod_key = event.keystroke.modifiers.platform || event.keystroke.modifiers.control;
    let key = event.keystroke.key.as_str();
    if mod_key && key.eq_ignore_ascii_case("c") {
        let selected = state_ent.read(cx).selected_text();
        if !selected.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(selected));
            cx.stop_propagation();
        }
    } else if mod_key && key.eq_ignore_ascii_case("a") {
        state_ent.update(cx, |s, cx| {
            s.select_all();
            cx.notify();
        });
        cx.stop_propagation();
    } else if key == "escape" {
        let cleared = state_ent.update(cx, |s, cx| {
            if s.has_selection() {
                s.clear();
                cx.notify();
                true
            } else {
                false
            }
        });
        if cleared {
            cx.stop_propagation();
        }
    }
}

impl RenderOnce for SelectionArea {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let blocks = Rc::new(RefCell::new(Vec::new()));
        let state_blocks = blocks.clone();
        let state_ent = window.use_keyed_state(slot_id(&self.id, "sel_state"), cx, |_, _| {
            SelectionAreaState {
                blocks: state_blocks,
                ..Default::default()
            }
        });
        let blocks = state_ent.read(cx).blocks.clone();
        let focus_handle =
            window.use_keyed_state(slot_id(&self.id, "sel_focus"), cx, |_, cx| {
                cx.focus_handle()
            });
        let focus = focus_handle.read(cx).clone();

        let ctx = ActiveSelectionArea {
            state: state_ent.clone(),
            focus_handle: focus.clone(),
            next_block: Rc::new(Cell::new(0)),
            blocks,
        };

        let key_state = state_ent.clone();
        let inner = SelectionScopeElement {
            ctx,
            child: div()
                .w_full()
                .min_w_0()
                .children(self.children)
                .into_any_element(),
        };

        let root = div()
            .id(self.id)
            .w_full()
            .min_w_0()
            .track_focus(&focus)
            .key_context("SelectionArea")
            .on_key_down(move |ev: &KeyDownEvent, _win, cx| {
                handle_selection_key_down(&key_state, ev, cx);
            })
            .child(inner);

        refine_style(root, &self.style)
    }
}

/// Clickable link range metadata paired with a [`SelectableText`] element.
#[derive(Clone, Debug)]
pub(crate) struct SelectableLinkRange {
    pub(crate) range: Range<usize>,
    pub(crate) href: SharedString,
}

/// Standalone or [`SelectionArea`]-scoped selectable `StyledText` element.
pub struct SelectableText {
    id: ElementId,
    text: SharedString,
    styled: StyledText,
    standalone_state: Option<(Entity<SelectionAreaState>, FocusHandle)>,
    area_ctx: Option<(usize, Entity<SelectionAreaState>, FocusHandle)>,
    selection_color: Option<gpui::Hsla>,
    link_ranges: Vec<SelectableLinkRange>,
    on_link_click: Option<Rc<dyn Fn(&str, &mut Window, &mut App)>>,
    selectable: bool,
    caller: &'static core::panic::Location<'static>,
}

impl SelectableText {
    #[track_caller]
    pub fn new(
        id: impl Into<ElementId>,
        text: impl Into<SharedString>,
        styled: StyledText,
    ) -> Self {
        Self {
            id: id.into(),
            text: text.into(),
            styled,
            standalone_state: None,
            area_ctx: None,
            selection_color: None,
            link_ranges: Vec::new(),
            on_link_click: None,
            selectable: true,
            caller: core::panic::Location::caller(),
        }
    }

    pub(crate) fn with_links(
        mut self,
        links: Vec<SelectableLinkRange>,
        on_click: Option<Rc<dyn Fn(&str, &mut Window, &mut App)>>,
    ) -> Self {
        self.link_ranges = links;
        self.on_link_click = on_click;
        self
    }

    pub fn selectable(mut self, enabled: bool) -> Self {
        self.selectable = enabled;
        self
    }

    /// Renders `SelectableText` with automatic standalone keyboard focus if not enclosed in a [`SelectionArea`].
    pub(crate) fn into_focusable_element(
        mut self,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        if let Some(area) = current_selection_area() {
            let claimed = area.claim_block(self.text.clone());
            self.area_ctx = Some(claimed);
            return self.into_any_element();
        }

        let sel_id = self.id.clone();
        let text_for_block = self.text.clone();
        let state_ent = window.use_keyed_state(slot_id(&sel_id, "blk_sel"), cx, |_, _| {
            SelectionAreaState {
                blocks: Rc::new(RefCell::new(vec![BlockRecord {
                    text: text_for_block,
                    bounds: Bounds::default(),
                }])),
                ..Default::default()
            }
        });
        state_ent.update(cx, |s, _| {
            let mut b = s.blocks.borrow_mut();
            if b.is_empty() {
                b.push(BlockRecord {
                    text: self.text.clone(),
                    bounds: Bounds::default(),
                });
            } else {
                b[0].text = self.text.clone();
            }
        });

        let focus_ent = window.use_keyed_state(slot_id(&sel_id, "blk_focus"), cx, |_, cx| {
            cx.focus_handle()
        });
        let focus = focus_ent.read(cx).clone();
        self.standalone_state = Some((state_ent.clone(), focus.clone()));

        let key_state = state_ent;
        div()
            .id(slot_id(&sel_id, "wrap"))
            .track_focus(&focus)
            .key_context("SelectableText")
            .on_key_down(move |ev: &KeyDownEvent, _win, cx| {
                handle_selection_key_down(&key_state, ev, cx);
            })
            .child(self)
            .into_any_element()
    }
}

pub struct SelectablePrepaintState {
    hitbox: Hitbox,
    link_hitboxes: Vec<Hitbox>,
}

impl Element for SelectableText {
    type RequestLayoutState = ();
    type PrepaintState = SelectablePrepaintState;

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        Some(self.caller)
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        if self.area_ctx.is_none() && self.standalone_state.is_none() {
            if let Some(area) = current_selection_area() {
                self.area_ctx = Some(area.claim_block(self.text.clone()));
            }
        }
        let layout_id = self.styled.request_layout(None, None, window, cx).0;
        (layout_id, ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _req: &mut Self::RequestLayoutState,
        window: &mut Window,
        _cx: &mut App,
    ) -> Self::PrepaintState {
        self.styled.prepaint(None, None, bounds, &mut (), window, _cx);

        if let Some((block_idx, state_ent, _)) = &self.area_ctx {
            let mut blocks = state_ent.read(_cx).blocks.borrow_mut();
            if *block_idx < blocks.len() {
                blocks[*block_idx].bounds = bounds;
                blocks[*block_idx].text = self.text.clone();
            }
        } else if let Some((state_ent, _)) = &self.standalone_state {
            let mut blocks = state_ent.read(_cx).blocks.borrow_mut();
            if !blocks.is_empty() {
                blocks[0].bounds = bounds;
                blocks[0].text = self.text.clone();
            }
        }

        let hitbox = window.insert_hitbox(bounds, HitboxBehavior::Normal);
        SelectablePrepaintState {
            hitbox,
            link_hitboxes: Vec::new(),
        }
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _req: &mut Self::RequestLayoutState,
        pre: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let sel_bg = self
            .selection_color
            .unwrap_or_else(|| cx.theme().primary.opacity(0.24));

        let (block_idx, active_pair) = if let Some((ix, st, fh)) = &self.area_ctx {
            (*ix, Some((st.clone(), fh.clone())))
        } else if let Some((st, fh)) = &self.standalone_state {
            (0usize, Some((st.clone(), fh.clone())))
        } else {
            (0usize, None)
        };

        if self.selectable {
            window.set_cursor_style(CursorStyle::IBeam, &pre.hitbox);
        }

        let layout: TextLayout = self.styled.layout().clone();
        let _ = layout.paint_background(window, cx);

        if self.selectable {
            if let Some((state_ent, _)) = &active_pair {
                let local_sel = state_ent
                    .read(cx)
                    .local_range_for_block(block_idx, self.text.len());
                if let Some(range) = local_sel {
                    paint_selection_quads(&layout, range, sel_bg, window);
                }
            }
        }

        let _ = layout.paint_foreground(window, cx);

        let _ = &pre.link_hitboxes;

        let Some((state_ent, focus_handle)) = active_pair else {
            return;
        };

        // Mouse down: start drag, double-click word, or triple-click block.
        let hitbox = pre.hitbox.clone();
        let text_down = self.text.clone();
        let layout_down = layout.clone();
        let st_down = state_ent.clone();
        let fh_down = focus_handle;
        let selectable = self.selectable;
        window.on_mouse_event(move |ev: &MouseDownEvent, phase, window, cx| {
            if phase != DispatchPhase::Bubble || ev.button != MouseButton::Left {
                return;
            }
            if !hitbox.is_hovered(window) {
                return;
            }
            let ix = match layout_down.index_for_position(ev.position) {
                Ok(i) | Err(i) => clamp_char_boundary(&text_down, i),
            };
            fh_down.focus(window, cx);
            st_down.update(cx, |s, cx| {
                let pt = SelectionEndpoint {
                    block: block_idx,
                    offset: ix,
                };
                if !selectable {
                    s.mouse_down_pos = Some(ev.position);
                    s.mouse_down_point = Some(pt);
                    return;
                }
                if ev.modifiers.shift && s.anchor.is_some() {
                    s.head = Some(pt);
                    s.dragging = true;
                } else if ev.click_count >= 3 {
                    s.anchor = Some(SelectionEndpoint {
                        block: block_idx,
                        offset: 0,
                    });
                    s.head = Some(SelectionEndpoint {
                        block: block_idx,
                        offset: text_down.len(),
                    });
                    s.dragging = false;
                } else if ev.click_count == 2 {
                    let wr = word_range_at(&text_down, ix);
                    s.anchor = Some(SelectionEndpoint {
                        block: block_idx,
                        offset: wr.start,
                    });
                    s.head = Some(SelectionEndpoint {
                        block: block_idx,
                        offset: wr.end,
                    });
                    s.dragging = false;
                } else {
                    s.anchor = Some(pt);
                    s.head = Some(pt);
                    s.dragging = true;
                }
                s.mouse_down_pos = Some(ev.position);
                s.mouse_down_point = Some(pt);
                cx.notify();
            });
            cx.stop_propagation();
        });

        // Mouse move: update head across blocks while dragging.
        if self.selectable {
            let layout_move = layout.clone();
            let text_move = self.text.clone();
            let st_move = state_ent.clone();
            window.on_mouse_event(move |ev: &MouseMoveEvent, phase, _window, cx| {
                if phase != DispatchPhase::Capture {
                    return;
                }
                let (dragging, block_count) = {
                    let st = st_move.read(cx);
                    (st.dragging, st.blocks.borrow().len())
                };
                if !dragging {
                    return;
                }
                let in_vertical_band = ev.position.y >= bounds.top() && ev.position.y <= bounds.bottom();
                let above_first = block_idx == 0 && ev.position.y < bounds.top();
                let below_last = block_idx + 1 >= block_count && ev.position.y > bounds.bottom();
                if !(in_vertical_band || above_first || below_last) {
                    return;
                }
                let ix = if above_first {
                    0
                } else if below_last {
                    text_move.len()
                } else {
                    match layout_move.index_for_position(ev.position) {
                        Ok(i) | Err(i) => clamp_char_boundary(&text_move, i),
                    }
                };
                st_move.update(cx, |s, cx| {
                    let next = SelectionEndpoint {
                        block: block_idx,
                        offset: ix,
                    };
                    if s.head != Some(next) {
                        s.head = Some(next);
                        cx.notify();
                    }
                });
            });
        }

        // Mouse up: end drag + trigger inline link click when pointer barely moved.
        let layout_up = layout;
        let text_up = self.text.clone();
        let st_up = state_ent;
        let link_ranges = self.link_ranges.clone();
        let on_link_click = self.on_link_click.clone();
        let hitbox_up = pre.hitbox.clone();
        window.on_mouse_event(move |ev: &MouseUpEvent, phase, window, cx| {
            if phase != DispatchPhase::Capture || ev.button != MouseButton::Left {
                return;
            }
            let (was_dragging, down_pos, down_pt) = st_up.update(cx, |s, cx| {
                let d = s.dragging;
                let dp = s.mouse_down_pos;
                let dpt = s.mouse_down_point;
                if s.dragging {
                    s.dragging = false;
                    cx.notify();
                }
                (d, dp, dpt)
            });

            if let Some(cb) = on_link_click.as_ref() {
                let is_click_distance = down_pos.is_some_and(|p| {
                    (ev.position.x - p.x).abs() <= px(5.0)
                        && (ev.position.y - p.y).abs() <= px(5.0)
                });
                let same_block = down_pt.is_some_and(|pt| pt.block == block_idx);
                if is_click_distance && same_block && hitbox_up.is_hovered(window) {
                    let up_ix = match layout_up.index_for_position(ev.position) {
                        Ok(i) | Err(i) => clamp_char_boundary(&text_up, i),
                    };
                    let down_ix = down_pt.map(|p| p.offset).unwrap_or(up_ix);
                    for link in &link_ranges {
                        if link.range.contains(&down_ix) && link.range.contains(&up_ix) {
                            cb(link.href.as_ref(), window, cx);
                            break;
                        }
                    }
                }
            }
            let _ = was_dragging;
        });
    }
}

fn paint_selection_quads(
    layout: &TextLayout,
    range: Range<usize>,
    color: gpui::Hsla,
    window: &mut Window,
) {
    let bounds = layout.bounds();
    let line_h = layout.line_height();
    if line_h <= px(0.0) || range.start >= range.end {
        return;
    }

    let Some(start_pt) = layout.position_for_index(range.start) else {
        return;
    };
    let Some(end_pt) = layout.position_for_index(range.end) else {
        return;
    };

    if (start_pt.y - end_pt.y).abs() < px(1.0) {
        let w = (end_pt.x - start_pt.x).max(px(4.0));
        window.paint_quad(fill(Bounds::new(start_pt, Size::new(w, line_h)), color));
        return;
    }

    let mut y = start_pt.y;
    let max_rows = ((end_pt.y - start_pt.y) / line_h).ceil().max(1.0) as usize + 1;
    for row in 0..max_rows {
        let is_first = row == 0;
        let is_last = (y - end_pt.y).abs() < px(1.0) || y >= end_pt.y;

        let x0 = if is_first { start_pt.x } else { bounds.left() };
        let x1 = if is_last {
            end_pt.x
        } else {
            let probe = Point::new(bounds.right() - px(0.5), y + line_h * 0.5);
            match layout.index_for_position(probe) {
                Ok(eol) | Err(eol) => layout
                    .position_for_index(eol)
                    .map(|p| p.x.max(x0 + px(4.0)))
                    .unwrap_or_else(|| bounds.right()),
            }
        };

        let w = (x1 - x0).max(px(4.0));
        window.paint_quad(fill(
            Bounds::new(Point::new(x0, y), Size::new(w, line_h)),
            color,
        ));

        if is_last {
            break;
        }
        y += line_h;
    }
}
