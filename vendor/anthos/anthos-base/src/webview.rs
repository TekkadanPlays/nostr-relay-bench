//! Backend-agnostic hybrid WebView surface traits (`WebViewHost`, `WebViewBounds`, `WebViewEvent`),
//! overlay occlusion coordination, URL normalization, and [`RecordingWebViewHost`] for E2E tests.

use std::sync::{Arc, Mutex};

use gpui::SharedString;

/// Logical and physical screen-space bounds passed to native or browser WebView hosts (`Edge WebView2`,
/// `WKWebView`, WebKitGTK, or HTML `<iframe>`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WebViewBounds {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub scale_factor: f32,
}

impl Default for WebViewBounds {
    fn default() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            width: 0.0,
            height: 0.0,
            scale_factor: 1.0,
        }
    }
}

impl WebViewBounds {
    /// Converts logical GPUI pixels to scaled physical `(x, y, width, height)` device pixels.
    pub fn physical_rect(&self) -> (i32, i32, i32, i32) {
        let sf = self.scale_factor.max(0.5);
        (
            (self.x * sf).round() as i32,
            (self.y * sf).round() as i32,
            (self.width.max(0.0) * sf).round() as i32,
            (self.height.max(0.0) * sf).round() as i32,
        )
    }
}

/// Lifecycle / navigation events emitted by an embedded [`WebViewHost`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WebViewEvent {
    UrlChanged(SharedString),
    TitleChanged(SharedString),
    IpcMessage(SharedString),
    LoadFinished,
    Failed(SharedString),
}

/// Framework-level bridge implemented by OS/browser WebView backends (`WebView2`, `iframe`, etc.).
pub trait WebViewHost: 'static {
    fn sync_surface(&mut self, url: &str, bounds: WebViewBounds, visible: bool, muted: bool);
    fn eval_js(&mut self, script: &str);
    fn reload(&mut self) {}
    fn poll_events(&mut self) -> Vec<WebViewEvent> {
        Vec::new()
    }
}

/// Captured snapshot from [`RecordingWebViewHost`] for headless E2E assertions.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RecordedWebViewState {
    pub url: String,
    pub bounds: WebViewBounds,
    pub visible: bool,
    pub muted: bool,
    pub scripts: Vec<String>,
    pub sync_count: usize,
}

/// Deterministic mock [`WebViewHost`] recording all geometry, visibility, and JS calls.
#[derive(Clone, Default)]
pub struct RecordingWebViewHost {
    inner: Arc<Mutex<RecordedWebViewState>>,
}

impl RecordingWebViewHost {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn snapshot(&self) -> RecordedWebViewState {
        self.inner.lock().map(|g| g.clone()).unwrap_or_default()
    }
}

impl WebViewHost for RecordingWebViewHost {
    fn sync_surface(&mut self, url: &str, bounds: WebViewBounds, visible: bool, muted: bool) {
        if let Ok(mut guard) = self.inner.lock() {
            guard.url = url.to_string();
            guard.bounds = bounds;
            guard.visible = visible;
            guard.muted = muted;
            guard.sync_count += 1;
        }
    }

    fn eval_js(&mut self, script: &str) {
        if let Ok(mut guard) = self.inner.lock() {
            guard.scripts.push(script.to_string());
        }
    }
}

/// Extracts hostname for clean domain badges on [`crate::WebViewSurface`]-style cards.
pub fn extract_url_host(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    let without_scheme = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"))?;
    let host_port = without_scheme.split(['/', '?', '#']).next()?;
    let host = host_port.split('@').next_back()?;
    let domain = host.split(':').next()?;
    (!domain.is_empty()).then(|| domain.trim_start_matches("www.").to_string())
}

/// Rewrites YouTube watch/short links into clean inline embed URLs with optional `?t=` start cue,
/// leaving direct HTTP(S) embed/web URLs untouched.
pub fn normalize_embed_url(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Some(video_id) = extract_youtube_id(trimmed) {
        let start = extract_youtube_start_secs(trimmed)
            .map(|sec| format!("&start={sec}"))
            .unwrap_or_default();
        return format!(
            "https://www.youtube.com/embed/{video_id}?autoplay=1&controls=1&rel=0&playsinline=1{start}"
        );
    }
    trimmed.to_string()
}

fn extract_youtube_id(url: &str) -> Option<&str> {
    let lower = url.to_ascii_lowercase();
    if lower.contains("youtu.be/") {
        let after = url.split("youtu.be/").nth(1)?;
        let id = after.split(['?', '&', '/', '#']).next()?;
        return (!id.is_empty()).then_some(id);
    }
    if lower.contains("youtube.com/") {
        if let Some(idx) = lower.find("v=") {
            let after = &url[idx + 2..];
            let id = after.split(['&', '#', '/']).next()?;
            return (!id.is_empty()).then_some(id);
        }
        if lower.contains("/embed/") {
            let after = url.split("/embed/").nth(1)?;
            let id = after.split(['?', '&', '/']).next()?;
            return (!id.is_empty()).then_some(id);
        }
    }
    None
}

fn extract_youtube_start_secs(url: &str) -> Option<u64> {
    let query = url.split('?').nth(1)?;
    for pair in query.split('&') {
        if let Some(val) = pair.strip_prefix("t=").or_else(|| pair.strip_prefix("start=")) {
            let digits: String = val.chars().take_while(|c| c.is_ascii_digit()).collect();
            if let Ok(secs) = digits.parse::<u64>() {
                return Some(secs);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_youtube_embeds_and_scales_physical_bounds() {
        let embed = normalize_embed_url("https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=42s");
        assert_eq!(
            embed,
            "https://www.youtube.com/embed/dQw4w9WgXcQ?autoplay=1&controls=1&rel=0&playsinline=1&start=42"
        );
        assert_eq!(
            extract_url_host("https://www.twitch.tv/monstercat").as_deref(),
            Some("twitch.tv")
        );
        let bounds = WebViewBounds {
            x: 100.0,
            y: 50.0,
            width: 800.0,
            height: 450.0,
            scale_factor: 1.5,
        };
        assert_eq!(bounds.physical_rect(), (150, 75, 1200, 675));
    }
}
