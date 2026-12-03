use std::sync::Arc;

use anthos_core::{
    refine_style, ActiveTheme, ControlSize, Sizable,
};
use anthos_icons::{Icon, Lucide};
use gpui::{
    div, img, prelude::*, px, AnyElement, App, ElementId, FontWeight, Image, ImageFormat,
    ImageSource, IntoElement, ObjectFit, RenderOnce, SharedString, StyleRefinement, Styled, Window,
};

use crate::image_view::parse_image_source;

/// Optional presence status dot rendered on the bottom-right corner of an [`Avatar`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AvatarStatus {
    Online,
    Busy,
    Away,
    Offline,
}

/// Circular or squircle identity avatar supporting images, initials, Lucide icons, and status indicator.
#[derive(IntoElement)]
pub struct Avatar {
    id: Option<ElementId>,
    style: StyleRefinement,
    initials: SharedString,
    icon: Option<Lucide>,
    src: Option<SharedString>,
    image: Option<Arc<Image>>,
    image_bytes: Option<(ImageFormat, Vec<u8>)>,
    size: ControlSize,
    status: Option<AvatarStatus>,
    square: bool,
}

impl Avatar {
    pub fn new(initials: impl Into<SharedString>) -> Self {
        Self {
            id: None,
            style: StyleRefinement::default(),
            initials: initials.into(),
            icon: None,
            src: None,
            image: None,
            image_bytes: None,
            size: ControlSize::Md,
            status: None,
            square: false,
        }
    }

    /// Attaches an explicit element ID.
    pub fn id(mut self, id: impl Into<ElementId>) -> Self {
        self.id = Some(id.into());
        self
    }

    /// Sets an image URL, data URI, filesystem path, or asset key for the avatar.
    /// Falls back cleanly to [`Self::icon`] or initials while loading or on failure.
    pub fn src(mut self, src: impl Into<SharedString>) -> Self {
        self.src = Some(src.into());
        self
    }

    /// Sets an already-constructed shared `gpui::Image` without cloning encoded bytes per frame.
    pub fn image(mut self, image: Arc<Image>) -> Self {
        self.image = Some(image);
        self
    }

    /// Sets raw encoded image bytes (`Png`, `Jpeg`, `Webp`, etc.) for the avatar.
    pub fn image_bytes(mut self, format: ImageFormat, bytes: Vec<u8>) -> Self {
        self.image_bytes = Some((format, bytes));
        self
    }

    /// Displays a centered Lucide icon instead of text initials.
    pub fn icon(mut self, icon: Lucide) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Renders a presence status badge on the bottom-right corner.
    pub fn status(mut self, status: AvatarStatus) -> Self {
        self.status = Some(status);
        self
    }

    /// Switches between circle (`theme.radius_full()`) and rounded square (`theme.radius_md()`).
    pub fn square(mut self, square: bool) -> Self {
        self.square = square;
        self
    }
}

impl Styled for Avatar {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl Sizable for Avatar {
    fn with_control_size(mut self, size: ControlSize) -> Self {
        self.size = size;
        self
    }
}

impl RenderOnce for Avatar {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme().clone();
        let (dim, text_px, icon_px, dot_px) = match self.size {
            ControlSize::Xs => (px(24.0), px(10.5), px(12.0), px(6.0)),
            ControlSize::Sm => (px(28.0), px(11.5), px(13.0), px(7.0)),
            ControlSize::Md => (px(36.0), px(13.0), px(16.0), px(8.5)),
            ControlSize::Lg => (px(44.0), px(15.0), px(19.0), px(10.0)),
        };

        let radius = if self.square {
            theme.radius_md()
        } else {
            theme.radius_full()
        };

        let status_color = self.status.map(|st| match st {
            AvatarStatus::Online => theme.status_success(),
            AvatarStatus::Busy => theme.destructive,
            AvatarStatus::Away => theme.status_warning(),
            AvatarStatus::Offline => theme.muted_foreground,
        });

        let image_source: Option<ImageSource> = if let Some(img) = self.image {
            Some(ImageSource::Image(img))
        } else if let Some((fmt, bytes)) = self.image_bytes {
            Some(ImageSource::Image(Arc::new(Image::from_bytes(fmt, bytes))))
        } else {
            self.src.as_deref().map(parse_image_source)
        };

        let fg = theme.foreground;
        let fallback_icon = self.icon;
        let fallback_initials = self.initials;
        let build_fallback = move || {
            div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .child(if let Some(ic) = fallback_icon {
                    Icon::new(ic).size(icon_px).color(fg).into_any_element()
                } else {
                    div().child(fallback_initials.clone()).into_any_element()
                })
                .into_any_element()
        };

        let inner_content = if let Some(source) = image_source {
            let loading_fb = build_fallback.clone();
            let error_fb = build_fallback;
            div()
                .size_full()
                .overflow_hidden()
                .rounded(radius)
                .child(
                    img(source)
                        .size_full()
                        .object_fit(ObjectFit::Cover)
                        .rounded(radius)
                        .with_loading(move || loading_fb())
                        .with_fallback(move || error_fb()),
                )
                .into_any_element()
        } else {
            build_fallback()
        };

        let mut circle = div()
            .relative()
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .size(dim)
            .rounded(radius)
            .bg(theme.secondary)
            .border_1()
            .border_color(theme.border)
            .text_size(text_px)
            .font_weight(FontWeight::MEDIUM)
            .text_color(theme.foreground)
            .child(inner_content)
            .when_some(status_color, |d, col| {
                d.child(
                    div()
                        .absolute()
                        .bottom_0()
                        .right_0()
                        .size(dot_px)
                        .rounded(theme.radius_full())
                        .bg(col)
                        .border_1()
                        .border_color(theme.background),
                )
            });

        if let Some(id) = self.id {
            let wrap = div().id(id).flex_shrink_0().child(circle);
            refine_style(wrap, &self.style).into_any_element()
        } else {
            circle = refine_style(circle, &self.style);
            circle.into_any_element()
        }
    }
}

/// Overlapping horizontal stack of [`Avatar`] items with optional `+N` overflow badge.
#[derive(IntoElement)]
pub struct AvatarGroup {
    style: StyleRefinement,
    size: ControlSize,
    max: usize,
    avatars: Vec<Avatar>,
}

impl AvatarGroup {
    pub fn new() -> Self {
        Self {
            style: StyleRefinement::default(),
            size: ControlSize::Md,
            max: 4,
            avatars: Vec::new(),
        }
    }

    pub fn max(mut self, max: usize) -> Self {
        self.max = max.max(1);
        self
    }

    pub fn child(mut self, avatar: Avatar) -> Self {
        self.avatars.push(avatar);
        self
    }

    pub fn children(mut self, avatars: impl IntoIterator<Item = Avatar>) -> Self {
        self.avatars.extend(avatars);
        self
    }
}

impl Default for AvatarGroup {
    fn default() -> Self {
        Self::new()
    }
}

impl Styled for AvatarGroup {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl Sizable for AvatarGroup {
    fn with_control_size(mut self, size: ControlSize) -> Self {
        self.size = size;
        self
    }
}

impl RenderOnce for AvatarGroup {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme().clone();
        let total = self.avatars.len();
        let shown: Vec<AnyElement> = self
            .avatars
            .into_iter()
            .take(self.max)
            .enumerate()
            .map(|(i, av)| {
                div()
                    .when(i > 0, |d| d.ml(px(-8.0)))
                    .rounded(theme.radius_full())
                    .border_2()
                    .border_color(theme.background)
                    .child(av.with_control_size(self.size))
                    .into_any_element()
            })
            .collect();

        let overflow = total.saturating_sub(self.max);
        let row = div()
            .flex()
            .items_center()
            .children(shown)
            .when(overflow > 0, |d| {
                d.child(
                    div()
                        .ml(px(-8.0))
                        .rounded(theme.radius_full())
                        .border_2()
                        .border_color(theme.background)
                        .child(Avatar::new(format!("+{overflow}")).with_control_size(self.size)),
                )
            });

        refine_style(row, &self.style)
    }
}
