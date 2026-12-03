//! Spinner matching `shadcn/ui` v4 (`registry/new-york-v4/ui/spinner.tsx`), isolated as an
//! `R0` viewport-gated leaf entity with 24-step quantized rotation so offscreen spinners
//! consume zero frames/RenderNode invalidations and on-screen icons cache in 24 atlas tiles.

use std::cell::Cell;
use std::f32::consts::TAU;
use std::rc::Rc;

use anthos_core::{motion, refine_style, ActiveTheme, ControlSize, Instant, Sizable};
use anthos_icons::{Icon, Lucide};
use anthos_primitives::slot_id;
use gpui::{
    div, prelude::*, px, AnyElement, App, Bounds, Context, Element, ElementId, Entity,
    GlobalElementId, Hsla, InspectorElementId, IntoElement, LayoutId, Pixels, Render, RenderOnce,
    Role, StyleRefinement, Styled, Window,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum SpinnerSize {
    Xs,
    Sm,
    #[default]
    Default,
    Lg,
    Xl,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum SpinnerVariant {
    /// Smooth 360° GPU-rotated `Lucide::Loader2` arc (mirrors `shadcn/ui`).
    #[default]
    Default,
    /// Terminal-style 10-frame Unicode Braille glyph spinner (`⠋⠙⠹⠸⠼⠴⠦⠧⠇⠏`).
    Braille,
}

#[derive(IntoElement)]
pub struct Spinner {
    id: ElementId,
    size: SpinnerSize,
    custom_px: Option<Pixels>,
    variant: SpinnerVariant,
    color: Option<Hsla>,
    style: StyleRefinement,
}

impl Spinner {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            size: SpinnerSize::Default,
            custom_px: None,
            variant: SpinnerVariant::Default,
            color: None,
            style: StyleRefinement::default(),
        }
    }

    pub fn size(mut self, size: SpinnerSize) -> Self {
        self.size = size;
        self
    }

    pub fn custom_size(mut self, px_size: impl Into<Pixels>) -> Self {
        self.custom_px = Some(px_size.into());
        self
    }

    pub fn variant(mut self, variant: SpinnerVariant) -> Self {
        self.variant = variant;
        self
    }

    pub fn color(mut self, color: impl Into<Hsla>) -> Self {
        self.color = Some(color.into());
        self
    }
}

impl Sizable for Spinner {
    fn with_control_size(mut self, size: ControlSize) -> Self {
        self.size = match size {
            ControlSize::Xs => SpinnerSize::Xs,
            ControlSize::Sm => SpinnerSize::Sm,
            ControlSize::Md => SpinnerSize::Default,
            ControlSize::Lg => SpinnerSize::Lg,
        };
        self
    }
}

impl Styled for Spinner {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

struct SpinnerLeaf {
    start: Instant,
    variant: SpinnerVariant,
    size: SpinnerSize,
    icon_px: Pixels,
    color: Hsla,
    last_step: usize,
    is_visible: Rc<Cell<bool>>,
    tick_armed: Rc<Cell<bool>>,
}

impl SpinnerLeaf {
    fn current_step(&self) -> usize {
        if motion::reduced_motion() {
            return 0;
        }
        let elapsed = self.start.elapsed().as_secs_f32();
        match self.variant {
            SpinnerVariant::Default => ((elapsed / 0.85).fract() * 24.0) as usize % 24,
            SpinnerVariant::Braille => ((elapsed / 0.80).fract() * 10.0) as usize % 10,
        }
    }

    fn arm_tick(&self, window: &mut Window, cx: &mut Context<Self>) {
        if self.tick_armed.get() || motion::reduced_motion() || !self.is_visible.get() {
            return;
        }
        self.tick_armed.set(true);
        let weak = cx.entity().downgrade();
        window.on_next_frame(move |win, app| {
            let _ = weak.update(app, |this, cx| {
                this.tick_armed.set(false);
                if !this.is_visible.get() || motion::reduced_motion() {
                    return;
                }
                if this.current_step() != this.last_step {
                    cx.notify();
                } else {
                    this.arm_tick(win, cx);
                }
            });
        });
    }
}

impl Render for SpinnerLeaf {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let step = self.current_step();
        self.last_step = step;

        let inner: AnyElement = match self.variant {
            SpinnerVariant::Default => Icon::new(Lucide::Loader2)
                .size(self.icon_px)
                .color(self.color)
                .rotation((step as f32 / 24.0) * TAU)
                .into_any_element(),
            SpinnerVariant::Braille => {
                let frames = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
                let label = frames[step % frames.len()];
                let d = match self.size {
                    SpinnerSize::Xs | SpinnerSize::Sm => div().text_xs(),
                    SpinnerSize::Default => div().text_sm(),
                    SpinnerSize::Lg => div().text_xl(),
                    SpinnerSize::Xl => div().text_2xl(),
                };
                d.text_color(self.color).child(label).into_any_element()
            }
        };

        let weak = cx.entity().downgrade();
        let vis_cell = self.is_visible.clone();
        VisibilityProbeElement {
            child: inner,
            vis_cell,
            on_visible: Rc::new(move |win, app| {
                let _ = weak.update(app, |this, cx| this.arm_tick(win, cx));
            }),
        }
    }
}

struct VisibilityProbeElement {
    child: AnyElement,
    vis_cell: Rc<Cell<bool>>,
    on_visible: Rc<dyn Fn(&mut Window, &mut App) + 'static>,
}

impl Element for VisibilityProbeElement {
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
        _inspector: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        (self.child.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _req: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let vp = window.viewport_size();
        let cm = window.content_mask().bounds;
        let x0 = f32::from(bounds.origin.x).max(f32::from(cm.origin.x)).max(0.0);
        let y0 = f32::from(bounds.origin.y).max(f32::from(cm.origin.y)).max(0.0);
        let x1 = f32::from(bounds.bottom_right().x)
            .min(f32::from(cm.bottom_right().x))
            .min(f32::from(vp.width));
        let y1 = f32::from(bounds.bottom_right().y)
            .min(f32::from(cm.bottom_right().y))
            .min(f32::from(vp.height));
        let visible = x1 > x0 + 0.5 && y1 > y0 + 0.5;
        self.vis_cell.set(visible);
        if visible && !motion::reduced_motion() {
            (self.on_visible)(window, cx);
        }
        self.child.prepaint(window, cx);
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _req: &mut Self::RequestLayoutState,
        _pre: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.child.paint(window, cx);
    }
}

impl RenderOnce for Spinner {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme().clone();
        let resolved_color = self.color.unwrap_or(theme.foreground);
        let icon_px = self.custom_px.unwrap_or(match self.size {
            SpinnerSize::Xs => px(12.0),
            SpinnerSize::Sm => px(14.0),
            SpinnerSize::Default => px(16.0),
            SpinnerSize::Lg => px(24.0),
            SpinnerSize::Xl => px(32.0),
        });

        let leaf_key = slot_id(&self.id, "r0_leaf");
        let leaf: Entity<SpinnerLeaf> = window.with_global_id(leaf_key, |gid, win| {
            win.with_element_state::<Entity<SpinnerLeaf>, _>(gid, |prev, _| {
                if let Some(ent) = prev {
                    (ent.clone(), ent)
                } else {
                    let ent = cx.new(|_| SpinnerLeaf {
                        start: Instant::now(),
                        variant: self.variant,
                        size: self.size,
                        icon_px,
                        color: resolved_color,
                        last_step: 0,
                        is_visible: Rc::new(Cell::new(true)),
                        tick_armed: Rc::new(Cell::new(false)),
                    });
                    (ent.clone(), ent)
                }
            })
        });
        leaf.update(cx, |st, _| {
            st.variant = self.variant;
            st.size = self.size;
            st.icon_px = icon_px;
            st.color = resolved_color;
        });

        let base = div()
            .id(self.id)
            .role(Role::ProgressIndicator)
            .aria_label("Loading")
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .when(self.variant == SpinnerVariant::Default, |d| d.size(icon_px));

        refine_style(base, &self.style).child(leaf)
    }
}
