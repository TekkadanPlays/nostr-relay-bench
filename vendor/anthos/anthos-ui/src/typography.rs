//! Typography primitives backed by [`anthos_core::TextRole`] and [`anthos_core::TextSpec`].
//!
//! [`Text`] is the canonical role-driven text element (including `tnum` OpenType tabular numerals
//! for [`TextRole::Metric`]); [`Heading`], [`Paragraph`], [`Lead`], [`Muted`], and [`InlineCode`]
//! compose cleanly over [`Text`] while preserving backward-compatible APIs.

use std::sync::Arc;

use anthos_core::{refine_style, ActiveTheme, TextRole};
use gpui::{
    div, prelude::*, px, AnyElement, App, ElementId, FontFeatures, FontWeight, Hsla, IntoElement,
    RenderOnce, SharedString, StyleRefinement, Styled, Window,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
enum TextTone {
    #[default]
    Default,
    Muted,
    Primary,
    Destructive,
}

/// Role-driven typographic primitive honoring [`TextRole`], [`StyleProfile::body_leading_scale`],
/// and OpenType tabular numerals (`tnum`) for metrics.
#[derive(IntoElement)]
pub struct Text {
    style: StyleRefinement,
    role: TextRole,
    text: SharedString,
    tone: TextTone,
    color_override: Option<Hsla>,
    weight_override: Option<FontWeight>,
    italic: bool,
    truncate: bool,
    tabular_nums_override: Option<bool>,
    selectable: Option<bool>,
    selection_id: Option<ElementId>,
    caller: &'static core::panic::Location<'static>,
}

impl Text {
    #[track_caller]
    pub fn new(text: impl Into<SharedString>) -> Self {
        Self {
            style: StyleRefinement::default(),
            role: TextRole::Body,
            text: text.into(),
            tone: TextTone::Default,
            color_override: None,
            weight_override: None,
            italic: false,
            truncate: false,
            tabular_nums_override: None,
            selectable: None,
            selection_id: None,
            caller: core::panic::Location::caller(),
        }
    }

    pub fn display(text: impl Into<SharedString>) -> Self {
        Self::new(text).role(TextRole::Display)
    }

    pub fn h1(text: impl Into<SharedString>) -> Self {
        Self::new(text).role(TextRole::H1)
    }

    pub fn h2(text: impl Into<SharedString>) -> Self {
        Self::new(text).role(TextRole::H2)
    }

    pub fn h3(text: impl Into<SharedString>) -> Self {
        Self::new(text).role(TextRole::H3)
    }

    pub fn title(text: impl Into<SharedString>) -> Self {
        Self::new(text).role(TextRole::Title)
    }

    pub fn body(text: impl Into<SharedString>) -> Self {
        Self::new(text).role(TextRole::Body)
    }

    pub fn body_sm(text: impl Into<SharedString>) -> Self {
        Self::new(text).role(TextRole::BodySm)
    }

    pub fn label(text: impl Into<SharedString>) -> Self {
        Self::new(text).role(TextRole::Label)
    }

    pub fn caption(text: impl Into<SharedString>) -> Self {
        Self::new(text).role(TextRole::Caption)
    }

    pub fn code(text: impl Into<SharedString>) -> Self {
        Self::new(text).role(TextRole::Code)
    }

    pub fn metric(text: impl Into<SharedString>) -> Self {
        Self::new(text).role(TextRole::Metric)
    }

    pub fn role(mut self, role: TextRole) -> Self {
        self.role = role;
        self
    }

    pub fn color(mut self, color: Hsla) -> Self {
        self.color_override = Some(color);
        self
    }

    pub fn muted(mut self) -> Self {
        self.tone = TextTone::Muted;
        self
    }

    pub fn primary(mut self) -> Self {
        self.tone = TextTone::Primary;
        self
    }

    pub fn destructive(mut self) -> Self {
        self.tone = TextTone::Destructive;
        self
    }

    pub fn weight(mut self, weight: FontWeight) -> Self {
        self.weight_override = Some(weight);
        self
    }

    pub fn italic(mut self) -> Self {
        self.italic = true;
        self
    }

    pub fn truncate(mut self) -> Self {
        self.truncate = true;
        self
    }

    pub fn tabular_nums(mut self, enabled: bool) -> Self {
        self.tabular_nums_override = Some(enabled);
        self
    }

    #[track_caller]
    pub fn selectable(mut self, enabled: bool) -> Self {
        self.selectable = Some(enabled);
        self.caller = core::panic::Location::caller();
        self
    }

    pub fn selection_id(mut self, id: impl Into<ElementId>) -> Self {
        self.selection_id = Some(id.into());
        self
    }
}

impl Styled for Text {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for Text {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme().clone();
        let spec = theme.text_spec(self.role);
        let color = self.color_override.unwrap_or(match self.tone {
            TextTone::Default => theme.foreground,
            TextTone::Muted => theme.muted_foreground,
            TextTone::Primary => theme.primary,
            TextTone::Destructive => theme.destructive,
        });
        let weight = self.weight_override.unwrap_or(spec.weight);
        let tabular = self.tabular_nums_override.unwrap_or(spec.tabular_nums);
        let features = if tabular {
            FontFeatures(Arc::new(vec![("tnum".to_string(), 1)]))
        } else {
            FontFeatures::default()
        };

        let text_audit = if anthos_core::is_text_audit_active() {
            let txt = self.text.clone();
            let font_px = f32::from(spec.size);
            let truncated = self.truncate;
            Some(
                gpui::canvas(
                    move |bounds, _, _| {
                        anthos_core::record_painted_text(anthos_core::PaintedTextSpan {
                            text: txt.clone(),
                            bounds,
                            font_px,
                            color,
                            truncated,
                        });
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0(),
            )
        } else {
            None
        };

        let in_area = crate::selection_area::current_selection_area().is_some();
        let enable_sel = match self.selectable {
            Some(v) => v,
            None => in_area,
        } && !self.truncate;

        let content_el: AnyElement = if enable_sel {
            let sel_id = self.selection_id.unwrap_or_else(|| {
                let loc = self.caller;
                ElementId::Name(SharedString::from(format!(
                    "sel-text-{}:{}:{}",
                    loc.file(),
                    loc.line(),
                    loc.column()
                )))
            });
            crate::selection_area::SelectableText::new(
                sel_id,
                self.text.clone(),
                gpui::StyledText::new(self.text),
            )
            .into_focusable_element(window, cx)
        } else {
            self.text.into_any_element()
        };

        let el = div()
            .when(text_audit.is_some(), |d| d.relative())
            .font_family(spec.font_family)
            .text_size(spec.size)
            .line_height(spec.line_height)
            .font_weight(weight)
            .font_features(features)
            .text_color(color)
            .when(self.italic, |d| d.italic())
            .when(self.truncate, |d| d.min_w_0().truncate())
            .child(content_el)
            .children(text_audit);

        refine_style(el, &self.style)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum HeadingLevel {
    #[default]
    H1,
    H2,
    H3,
    H4,
}

#[derive(IntoElement)]
pub struct Heading {
    id: Option<ElementId>,
    style: StyleRefinement,
    level: HeadingLevel,
    text: SharedString,
    caller: &'static core::panic::Location<'static>,
}

impl Heading {
    #[track_caller]
    pub fn h1(text: impl Into<SharedString>) -> Self {
        Self {
            id: None,
            style: StyleRefinement::default(),
            level: HeadingLevel::H1,
            text: text.into(),
            caller: core::panic::Location::caller(),
        }
    }

    #[track_caller]
    pub fn h2(text: impl Into<SharedString>) -> Self {
        Self {
            id: None,
            style: StyleRefinement::default(),
            level: HeadingLevel::H2,
            text: text.into(),
            caller: core::panic::Location::caller(),
        }
    }

    #[track_caller]
    pub fn h3(text: impl Into<SharedString>) -> Self {
        Self {
            id: None,
            style: StyleRefinement::default(),
            level: HeadingLevel::H3,
            text: text.into(),
            caller: core::panic::Location::caller(),
        }
    }

    #[track_caller]
    pub fn h4(text: impl Into<SharedString>) -> Self {
        Self {
            id: None,
            style: StyleRefinement::default(),
            level: HeadingLevel::H4,
            text: text.into(),
            caller: core::panic::Location::caller(),
        }
    }

    pub fn id(mut self, id: impl Into<ElementId>) -> Self {
        self.id = Some(id.into());
        self
    }
}

impl Styled for Heading {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for Heading {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let (role, aria_lvl) = match self.level {
            HeadingLevel::H1 => (TextRole::H1, 1),
            HeadingLevel::H2 => (TextRole::H2, 2),
            HeadingLevel::H3 => (TextRole::H3, 3),
            HeadingLevel::H4 => (TextRole::Title, 4),
        };
        let loc = self.caller;
        let hdg_id = self.id.unwrap_or_else(|| {
            ElementId::Name(SharedString::from(format!(
                "heading:{}:{}:{}",
                loc.file(),
                loc.line(),
                loc.column()
            )))
        });
        let el = div()
            .id(hdg_id)
            .role(gpui::Role::Heading)
            .aria_level(aria_lvl)
            .aria_label(self.text.clone())
            .w_full()
            .child(Text::new(self.text).role(role).w_full());
        refine_style(el, &self.style)
    }
}

#[derive(IntoElement)]
pub struct Paragraph {
    style: StyleRefinement,
    text: SharedString,
}

impl Paragraph {
    pub fn new(text: impl Into<SharedString>) -> Self {
        Self {
            style: StyleRefinement::default(),
            text: text.into(),
        }
    }
}

impl Styled for Paragraph {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for Paragraph {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let el = Text::body(self.text).w_full();
        refine_style(el, &self.style)
    }
}

#[derive(IntoElement)]
pub struct Lead {
    style: StyleRefinement,
    text: SharedString,
}

impl Lead {
    pub fn new(text: impl Into<SharedString>) -> Self {
        Self {
            style: StyleRefinement::default(),
            text: text.into(),
        }
    }
}

impl Styled for Lead {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for Lead {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let el = Text::h3(self.text).muted().weight(FontWeight::NORMAL).w_full();
        refine_style(el, &self.style)
    }
}

#[derive(IntoElement)]
pub struct Blockquote {
    style: StyleRefinement,
    text: SharedString,
}

impl Blockquote {
    pub fn new(text: impl Into<SharedString>) -> Self {
        Self {
            style: StyleRefinement::default(),
            text: text.into(),
        }
    }
}

impl Styled for Blockquote {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for Blockquote {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme().clone();
        let root = div()
            .w_full()
            .min_w_0()
            .flex()
            .items_stretch()
            .gap_3()
            .child(
                div()
                    .w(px(3.0))
                    .flex_shrink_0()
                    .rounded(theme.radius_full())
                    .bg(theme.effective_border()),
            )
            .child(
                Text::body(self.text)
                    .muted()
                    .italic()
                    .flex_1()
                    .min_w_0()
                    .py_0p5(),
            );
        refine_style(root, &self.style)
    }
}

#[derive(IntoElement)]
pub struct Muted {
    style: StyleRefinement,
    text: SharedString,
}

impl Muted {
    pub fn new(text: impl Into<SharedString>) -> Self {
        Self {
            style: StyleRefinement::default(),
            text: text.into(),
        }
    }
}

impl Styled for Muted {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for Muted {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let el = Text::body_sm(self.text).muted();
        refine_style(el, &self.style)
    }
}

#[derive(IntoElement)]
pub struct InlineCode {
    style: StyleRefinement,
    text: SharedString,
}

impl InlineCode {
    pub fn new(text: impl Into<SharedString>) -> Self {
        Self {
            style: StyleRefinement::default(),
            text: text.into(),
        }
    }
}

impl Styled for InlineCode {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for InlineCode {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme().clone();
        refine_style(
            div()
                .px_1p5()
                .py_0p5()
                .rounded(theme.control_radius(theme.radius_xs()))
                .bg(theme.muted)
                .child(Text::code(self.text)),
            &self.style,
        )
    }
}
