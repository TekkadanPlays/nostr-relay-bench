//! Layout-free translation layer (`TranslateLayer`) using GPUI `window.with_element_offset`
//! so drawers, sheets, and sliding transitions animate cleanly at 120Hz+ without invalidating Taffy layout.

use gpui::{
    point, AnyElement, App, Bounds, Element, ElementId, GlobalElementId, InspectorElementId,
    IntoElement, LayoutId, Pixels, px, Window,
};

/// Translates `child` visually and hit-test-accurately via `window.with_element_offset`
/// without mutating Flexbox margins or invalidating parent Taffy layout.
pub struct TranslateLayer {
    id: Option<ElementId>,
    dx: Pixels,
    dy: Pixels,
    child: AnyElement,
}

impl TranslateLayer {
    pub fn new(child: impl IntoElement) -> Self {
        Self {
            id: None,
            dx: px(0.0),
            dy: px(0.0),
            child: child.into_any_element(),
        }
    }

    pub fn id(mut self, id: impl Into<ElementId>) -> Self {
        self.id = Some(id.into());
        self
    }

    pub fn offset(mut self, dx: Pixels, dy: Pixels) -> Self {
        self.dx = dx;
        self.dy = dy;
        self
    }
}

impl Element for TranslateLayer {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        self.id.clone()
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
        (self.child.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        window.with_element_offset(point(self.dx, self.dy), |window| {
            self.child.prepaint(window, cx);
        });
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        _prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.child.paint(window, cx);
    }
}
