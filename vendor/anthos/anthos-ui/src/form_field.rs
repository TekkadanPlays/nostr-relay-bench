//! Ergonomic schema-bound form field wrapper (`BoundField`) connecting [`Field`], [`FieldLabel`],
//! [`FieldDescription`], [`FieldError`], [`FormState`], and [`FormSchema`].

use anthos_core::refine_style;
use anthos_primitives::{slot_id, FormSchema, FormState};
use gpui::{
    AnyElement, App, ElementId, IntoElement, RenderOnce, SharedString, StyleRefinement, Styled,
    Window,
};

use crate::field::{Field, FieldDescription, FieldError, FieldLabel};

/// Opinionated form field pairing a control with label, required mark, help text, and schema error binding.
#[derive(IntoElement)]
pub struct BoundField {
    style: StyleRefinement,
    field_key: SharedString,
    label: SharedString,
    control: AnyElement,
    description: Option<SharedString>,
    required: bool,
    error: Option<SharedString>,
}

impl BoundField {
    pub fn new(
        field_key: impl Into<SharedString>,
        label: impl Into<SharedString>,
        control: impl IntoElement,
    ) -> Self {
        Self {
            style: StyleRefinement::default(),
            field_key: field_key.into(),
            label: label.into(),
            control: control.into_any_element(),
            description: None,
            required: false,
            error: None,
        }
    }

    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = Some(description.into());
        self
    }

    pub fn required(mut self, required: bool) -> Self {
        self.required = required;
        self
    }

    pub fn error(mut self, error: Option<SharedString>) -> Self {
        self.error = error;
        self
    }

    /// Reads visible validation error directly from `form.visible_error(schema, &self.field_key)`.
    pub fn bind_error(mut self, form: &FormState, schema: &FormSchema) -> Self {
        self.error = form.visible_error(schema, &self.field_key);
        self
    }
}

impl Styled for BoundField {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for BoundField {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let mut field = Field::new()
            .id(slot_id(&ElementId::Name(self.field_key), "bound_field"))
            .child(FieldLabel::new(self.label).required(self.required))
            .child(self.control);

        if let Some(desc) = self.description {
            field = field.child(FieldDescription::new(desc));
        }
        if let Some(err) = self.error {
            field = field.child(FieldError::new(err));
        }

        refine_style(field, &self.style)
    }
}
