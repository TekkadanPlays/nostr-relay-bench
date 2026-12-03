//! Flowing mixed-format rich text (`RichText` and `InlineSpan`) with inline bold, italic,
//! colored spans, monospace code chips, clickable inline links, and optional drag-to-select.

use std::{ops::Range, rc::Rc};

use anthos_core::{refine_style, ActiveTheme};
use gpui::{
    div, prelude::*, px, AnyElement, App, ElementId, FontStyle, FontWeight, HighlightStyle, Hsla,
    InteractiveText, IntoElement, RenderOnce, SharedString, StrikethroughStyle, StyleRefinement,
    Styled, StyledText, UnderlineStyle, Window,
};

use crate::selection_area::{current_selection_area, SelectableLinkRange, SelectableText};

#[derive(Clone, Debug)]
enum SpanKind {
    Plain,
    Code,
    Link { href: SharedString },
}

/// A formatted inline segment inside [`RichText`].
#[derive(Clone, Debug)]
pub struct InlineSpan {
    text: SharedString,
    kind: SpanKind,
    bold: bool,
    italic: bool,
    muted: bool,
    underline: bool,
    strikethrough: bool,
    color: Option<Hsla>,
}

impl InlineSpan {
    /// Plain flowing text span.
    pub fn text(text: impl Into<SharedString>) -> Self {
        Self {
            text: text.into(),
            kind: SpanKind::Plain,
            bold: false,
            italic: false,
            muted: false,
            underline: false,
            strikethrough: false,
            color: None,
        }
    }

    /// Flowing monospace inline code span shaded cleanly with `theme.muted`.
    pub fn code(text: impl Into<SharedString>) -> Self {
        Self {
            text: text.into(),
            kind: SpanKind::Code,
            bold: false,
            italic: false,
            muted: false,
            underline: false,
            strikethrough: false,
            color: None,
        }
    }

    /// Clickable flowing link span styled with `theme.primary` and underline.
    pub fn link(label: impl Into<SharedString>, href: impl Into<SharedString>) -> Self {
        Self {
            text: label.into(),
            kind: SpanKind::Link { href: href.into() },
            bold: false,
            italic: false,
            muted: false,
            underline: true,
            strikethrough: false,
            color: None,
        }
    }

    pub fn bold(mut self) -> Self {
        self.bold = true;
        self
    }

    pub fn italic(mut self) -> Self {
        self.italic = true;
        self
    }

    pub fn muted(mut self) -> Self {
        self.muted = true;
        self
    }

    pub fn underline(mut self) -> Self {
        self.underline = true;
        self
    }

    pub fn strikethrough(mut self) -> Self {
        self.strikethrough = true;
        self
    }

    pub fn color(mut self, color: Hsla) -> Self {
        self.color = Some(color);
        self
    }
}

impl From<&'static str> for InlineSpan {
    fn from(s: &'static str) -> Self {
        Self::text(s)
    }
}

impl From<String> for InlineSpan {
    fn from(s: String) -> Self {
        Self::text(s)
    }
}

impl From<SharedString> for InlineSpan {
    fn from(s: SharedString) -> Self {
        Self::text(s)
    }
}

/// Flowing multi-style paragraph element wrapping GPUI [`StyledText`] and [`InteractiveText`]
/// so inline `code`, `bold`, `italic`, muted text, and clickable links wrap seamlessly on a single baseline.
#[derive(IntoElement)]
pub struct RichText {
    id: ElementId,
    style: StyleRefinement,
    spans: Vec<InlineSpan>,
    selectable: Option<bool>,
    on_link_click: Option<Rc<dyn Fn(&str, &mut Window, &mut App)>>,
}

impl RichText {
    pub fn new(
        id: impl Into<ElementId>,
        spans: impl IntoIterator<Item = impl Into<InlineSpan>>,
    ) -> Self {
        Self {
            id: id.into(),
            style: StyleRefinement::default(),
            spans: spans.into_iter().map(Into::into).collect(),
            selectable: None,
            on_link_click: None,
        }
    }

    /// Enables or disables read-only drag-to-select + `Ctrl+C` copy. Defaults to enabled when
    /// enclosed inside a [`SelectionArea`](crate::SelectionArea).
    pub fn selectable(mut self, enabled: bool) -> Self {
        self.selectable = Some(enabled);
        self
    }

    /// Registers a callback invoked with the clicked link's `href` target string.
    pub fn on_link_click(
        mut self,
        cb: impl Fn(&str, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_link_click = Some(Rc::new(cb));
        self
    }
}

impl Styled for RichText {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for RichText {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme().clone();
        let mut full = String::new();
        let mut highlights: Vec<(Range<usize>, HighlightStyle)> = Vec::new();
        let mut mono_ranges: Vec<(Range<usize>, SharedString)> = Vec::new();
        let mut links: Vec<SelectableLinkRange> = Vec::new();

        for span in &self.spans {
            if span.text.is_empty() {
                continue;
            }
            let start = full.len();
            full.push_str(span.text.as_ref());
            let end = full.len();
            let range = start..end;

            let mut hl = HighlightStyle::default();
            if span.bold {
                hl.font_weight = Some(FontWeight::SEMIBOLD);
            }
            if span.italic {
                hl.font_style = Some(FontStyle::Italic);
            }
            if span.muted {
                hl.color = Some(theme.muted_foreground);
            }
            if let Some(c) = span.color {
                hl.color = Some(c);
            }
            if span.strikethrough {
                hl.strikethrough = Some(StrikethroughStyle {
                    thickness: px(1.0),
                    color: hl.color.or(Some(theme.muted_foreground)),
                });
            }

            match &span.kind {
                SpanKind::Plain => {
                    if span.underline {
                        hl.underline = Some(UnderlineStyle {
                            thickness: px(1.0),
                            color: hl.color,
                            wavy: false,
                        });
                    }
                }
                SpanKind::Code => {
                    hl.background_color = Some(theme.muted);
                    if hl.color.is_none() {
                        hl.color = Some(theme.foreground);
                    }
                    mono_ranges.push((range.clone(), theme.font_mono.clone()));
                }
                SpanKind::Link { href } => {
                    let link_color = hl.color.unwrap_or(theme.primary);
                    hl.color = Some(link_color);
                    if span.underline {
                        hl.underline = Some(UnderlineStyle {
                            thickness: px(1.0),
                            color: Some(link_color),
                            wavy: false,
                        });
                    }
                    links.push(SelectableLinkRange {
                        range: range.clone(),
                        href: href.clone(),
                    });
                }
            }

            if hl != HighlightStyle::default() {
                highlights.push((range, hl));
            }
        }

        let full_shared: SharedString = full.into();
        let text_audit = if anthos_core::is_text_audit_active() {
            let txt = full_shared.clone();
            let fg = theme.foreground;
            Some(
                gpui::canvas(
                    move |bounds, _, _| {
                        anthos_core::record_painted_text(anthos_core::PaintedTextSpan {
                            text: txt.clone(),
                            bounds,
                            font_px: 14.0,
                            color: fg,
                            truncated: false,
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

        let mut styled = StyledText::new(full_shared.clone()).with_highlights(highlights);
        if !mono_ranges.is_empty() {
            styled = styled.with_font_family_overrides(mono_ranges);
        }

        let in_selection_area = current_selection_area().is_some();
        let use_selectable = match self.selectable {
            Some(v) => v,
            None => in_selection_area,
        };

        let content: AnyElement = if use_selectable {
            SelectableText::new(self.id.clone(), full_shared, styled)
                .with_links(links, self.on_link_click)
                .into_focusable_element(window, cx)
        } else if !links.is_empty() {
            let hrefs: Vec<SharedString> = links.iter().map(|l| l.href.clone()).collect();
            let ranges: Vec<Range<usize>> = links.into_iter().map(|l| l.range).collect();
            let on_click = self.on_link_click;
            InteractiveText::new(self.id.clone(), styled)
                .on_click(ranges, move |ix, window, cx| {
                    if let (Some(cb), Some(href)) = (on_click.as_ref(), hrefs.get(ix)) {
                        cb(href.as_ref(), window, cx);
                    }
                })
                .into_any_element()
        } else {
            styled.into_any_element()
        };

        let container = div()
            .when(text_audit.is_some(), |d| d.relative())
            .w_full()
            .min_w_0()
            .font_family(theme.font_sans)
            .text_sm()
            .line_height(px(22.0))
            .text_color(theme.foreground)
            .child(content)
            .children(text_audit);

        refine_style(container, &self.style)
    }
}
