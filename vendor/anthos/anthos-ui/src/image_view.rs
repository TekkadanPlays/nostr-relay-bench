//! Async cached image (`AsyncImage`) and crisp vector (`SvgPicture`) components built directly
//! on GPUI's native `img()` / `retain_all()` cache and `svg()` pipelines.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use anthos_core::{refine_style, ActiveTheme};
use anthos_icons::{Icon, Lucide};
use anthos_primitives::slot_id;
use base64::Engine as _;
use gpui::{
    div, image_cache, img, prelude::*, px, retain_all, svg, AnyElement, App, ElementId, Hsla,
    Image, ImageFormat, ImageSource, IntoElement, ObjectFit, Pixels, RenderOnce, Resource, Role,
    SharedString, StyleRefinement, Styled, Window,
};

use crate::aspect_ratio::AspectRatio;

/// Spatial object-fit strategy for [`AsyncImage`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ImageFit {
    #[default]
    Cover,
    Contain,
    Fill,
    ScaleDown,
    None,
}

impl ImageFit {
    pub fn to_gpui(self) -> ObjectFit {
        match self {
            Self::Cover => ObjectFit::Cover,
            Self::Contain => ObjectFit::Contain,
            Self::Fill => ObjectFit::Fill,
            Self::ScaleDown => ObjectFit::ScaleDown,
            Self::None => ObjectFit::None,
        }
    }
}

fn parse_data_uri_image(raw: &str) -> Option<ImageSource> {
    let rest = raw.strip_prefix("data:")?;
    let (meta, payload) = rest.split_once(',')?;
    if !meta.to_ascii_lowercase().contains(";base64") {
        return None;
    }
    let mime = meta.split(';').next().unwrap_or("").trim().to_ascii_lowercase();
    let format = match mime.as_str() {
        "image/png" => ImageFormat::Png,
        "image/jpeg" | "image/jpg" => ImageFormat::Jpeg,
        "image/webp" => ImageFormat::Webp,
        "image/gif" => ImageFormat::Gif,
        "image/svg+xml" => ImageFormat::Svg,
        "image/bmp" => ImageFormat::Bmp,
        "image/tiff" => ImageFormat::Tiff,
        "image/x-icon" | "image/vnd.microsoft.icon" => ImageFormat::Ico,
        _ => return None,
    };
    let clean_b64: String = payload.chars().filter(|c| !c.is_ascii_whitespace()).collect();
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(clean_b64)
        .ok()?;
    Some(ImageSource::Image(Arc::new(Image::from_bytes(format, bytes))))
}

fn looks_like_filesystem_path(raw: &str) -> bool {
    if raw.starts_with('/') || raw.starts_with('\\') || raw.starts_with("./") || raw.starts_with("../")
    {
        return true;
    }
    let bytes = raw.as_bytes();
    bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'\\' || bytes[2] == b'/')
}

/// Resolves `data:*;base64,*`, `file://`, filesystem paths, HTTP(S) URLs, and bundled asset keys
/// into a [`gpui::ImageSource`].
pub fn parse_image_source(raw: &str) -> ImageSource {
    let trimmed = raw.trim();
    if let Some(decoded) = parse_data_uri_image(trimmed) {
        return decoded;
    }
    if let Some(file_path) = trimmed.strip_prefix("file:///") {
        let path_str = if file_path.as_bytes().get(1) == Some(&b':') {
            file_path.to_string()
        } else {
            format!("/{file_path}")
        };
        return ImageSource::Resource(Resource::Path(Arc::from(PathBuf::from(path_str))));
    }
    if looks_like_filesystem_path(trimmed) || Path::new(trimmed).exists() {
        return ImageSource::Resource(Resource::Path(Arc::from(PathBuf::from(trimmed))));
    }
    SharedString::from(trimmed.to_string()).into()
}

/// Async cached raster/animated image component with placeholder shimmer and themed error fallback.
#[derive(IntoElement)]
pub struct AsyncImage {
    id: ElementId,
    style: StyleRefinement,
    source: ImageSource,
    alt: Option<SharedString>,
    fit: ImageFit,
    radius: Option<Pixels>,
    aspect_ratio: Option<f32>,
    cached: bool,
    fallback_label: Option<SharedString>,
    fallback_icon: Lucide,
}

impl AsyncImage {
    pub fn new(id: impl Into<ElementId>, src: impl Into<SharedString>) -> Self {
        let src_str = src.into();
        let source = parse_image_source(&src_str);
        Self::from_source(id, source)
    }

    pub fn path(id: impl Into<ElementId>, path: impl Into<PathBuf>) -> Self {
        Self::from_source(id, ImageSource::Resource(Resource::Path(Arc::from(path.into()))))
    }

    pub fn bytes(
        id: impl Into<ElementId>,
        format: ImageFormat,
        bytes: Vec<u8>,
    ) -> Self {
        Self::from_source(id, ImageSource::Image(Arc::new(Image::from_bytes(format, bytes))))
    }

    fn from_source(id: impl Into<ElementId>, source: ImageSource) -> Self {
        Self {
            id: id.into(),
            style: StyleRefinement::default(),
            source,
            alt: None,
            fit: ImageFit::Cover,
            radius: None,
            aspect_ratio: None,
            cached: true,
            fallback_label: None,
            fallback_icon: Lucide::Image,
        }
    }

    pub fn alt(mut self, alt: impl Into<SharedString>) -> Self {
        self.alt = Some(alt.into());
        self
    }

    pub fn fit(mut self, fit: ImageFit) -> Self {
        self.fit = fit;
        self
    }

    pub fn radius(mut self, radius: Pixels) -> Self {
        self.radius = Some(radius);
        self
    }

    pub fn aspect_ratio(mut self, ratio: f32) -> Self {
        self.aspect_ratio = Some(ratio.clamp(0.25, 4.0));
        self
    }

    pub fn cached(mut self, cached: bool) -> Self {
        self.cached = cached;
        self
    }

    pub fn fallback_label(mut self, label: impl Into<SharedString>) -> Self {
        self.fallback_label = Some(label.into());
        self
    }

    pub fn fallback_icon(mut self, icon: Lucide) -> Self {
        self.fallback_icon = icon;
        self
    }
}

impl Styled for AsyncImage {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for AsyncImage {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme().clone();
        let radius = self.radius.unwrap_or_else(|| theme.radius_md());
        let muted = theme.muted;
        let border = theme.border;
        let muted_fg = theme.muted_foreground;
        let fallback_icon = self.fallback_icon;
        let fallback_label = self.fallback_label;
        let img_id = slot_id(&self.id, "img");
        let cache_id = slot_id(&self.id, "cache");

        let image_el = img(self.source)
            .id(img_id)
            .size_full()
            .object_fit(self.fit.to_gpui())
            .rounded(radius)
            .with_loading(move || {
                div()
                    .size_full()
                    .rounded(radius)
                    .bg(muted)
                    .border_1()
                    .border_color(border)
                    .into_any_element()
            })
            .with_fallback(move || {
                let label = fallback_label.clone();
                div()
                    .size_full()
                    .rounded(radius)
                    .bg(muted)
                    .border_1()
                    .border_color(border)
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap_1()
                    .p_2()
                    .child(Icon::new(fallback_icon).size(px(18.0)).color(muted_fg))
                    .when_some(label, |d, text| {
                        d.child(
                            div()
                                .text_xs()
                                .text_color(muted_fg)
                                .truncate()
                                .child(text),
                        )
                    })
                    .into_any_element()
            });

        let content: AnyElement = if self.cached {
            div()
                .size_full()
                .child(image_cache(retain_all(cache_id)).size_full().child(image_el))
                .into_any_element()
        } else {
            div().size_full().child(image_el).into_any_element()
        };

        let sized_inner = if let Some(ratio) = self.aspect_ratio {
            AspectRatio::new(ratio).child(content).into_any_element()
        } else {
            content
        };

        let mut wrapper = div()
            .id(self.id)
            .overflow_hidden()
            .rounded(radius)
            .role(Role::Image);
        if let Some(alt) = self.alt {
            wrapper = wrapper.aria_label(alt);
        }
        wrapper = wrapper.child(sized_inner);
        refine_style(wrapper, &self.style)
    }
}

#[derive(Clone)]
enum SvgSourceKind {
    Asset(SharedString),
    External(SharedString),
    Bytes(Arc<[u8]>),
}

/// Hardware-cached vector SVG artwork element wrapping [`gpui::svg`].
#[derive(IntoElement)]
pub struct SvgPicture {
    id: ElementId,
    style: StyleRefinement,
    source: SvgSourceKind,
    size: Pixels,
    color: Option<Hsla>,
    alt: Option<SharedString>,
}

impl SvgPicture {
    pub fn asset(id: impl Into<ElementId>, asset_path: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            style: StyleRefinement::default(),
            source: SvgSourceKind::Asset(asset_path.into()),
            size: px(24.0),
            color: None,
            alt: None,
        }
    }

    pub fn external_path(id: impl Into<ElementId>, path: impl AsRef<Path>) -> Self {
        Self {
            id: id.into(),
            style: StyleRefinement::default(),
            source: SvgSourceKind::External(path.as_ref().to_string_lossy().into_owned().into()),
            size: px(24.0),
            color: None,
            alt: None,
        }
    }

    pub fn bytes(id: impl Into<ElementId>, svg_bytes: impl AsRef<[u8]>) -> Self {
        Self {
            id: id.into(),
            style: StyleRefinement::default(),
            source: SvgSourceKind::Bytes(Arc::from(svg_bytes.as_ref())),
            size: px(24.0),
            color: None,
            alt: None,
        }
    }

    pub fn from_svg_str(id: impl Into<ElementId>, svg_markup: &str) -> Self {
        Self::bytes(id, svg_markup.as_bytes())
    }

    pub fn size(mut self, size: Pixels) -> Self {
        self.size = size;
        self
    }

    pub fn color(mut self, color: Hsla) -> Self {
        self.color = Some(color);
        self
    }

    pub fn alt(mut self, alt: impl Into<SharedString>) -> Self {
        self.alt = Some(alt.into());
        self
    }
}

impl Styled for SvgPicture {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for SvgPicture {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let tint = self.color.unwrap_or_else(|| cx.theme().foreground);
        let el = match self.source {
            SvgSourceKind::Asset(p) => svg().path(p),
            SvgSourceKind::External(p) => svg().external_path(p),
            SvgSourceKind::Bytes(bytes) => svg().data(&bytes),
        }
        .size(self.size)
        .text_color(tint)
        .flex_shrink_0();

        let mut wrapper = div()
            .id(self.id)
            .flex()
            .items_center()
            .justify_center()
            .flex_shrink_0()
            .role(Role::Image);
        if let Some(alt) = self.alt {
            wrapper = wrapper.aria_label(alt);
        }
        wrapper = wrapper.child(el);
        refine_style(wrapper, &self.style)
    }
}
