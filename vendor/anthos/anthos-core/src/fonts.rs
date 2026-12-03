//! Bundled SIL OFL 1.1 fonts (`Geist` & `Geist Mono` — the canonical `shadcn/ui` typefaces)
//! embedded directly inside `anthos-core` so every native and `wasm32` target renders
//! identical typography with preserved weights, italics, tabular numerals (`tnum`), and monospace alignment.

use std::borrow::Cow;

use gpui::{App, Global};

#[derive(Clone, Copy, Default)]
struct BundledFontsRegistered;

impl Global for BundledFontsRegistered {}

/// Embedded OFL `.ttf` font slices (`Geist` Regular/Italic/Medium/SemiBold/Bold + `Geist Mono` Regular/Medium/SemiBold).
pub fn bundled_fonts() -> Vec<Cow<'static, [u8]>> {
    vec![
        Cow::Borrowed(include_bytes!("../assets/fonts/Geist-Regular.ttf")),
        Cow::Borrowed(include_bytes!("../assets/fonts/Geist-Italic.ttf")),
        Cow::Borrowed(include_bytes!("../assets/fonts/Geist-Medium.ttf")),
        Cow::Borrowed(include_bytes!("../assets/fonts/Geist-SemiBold.ttf")),
        Cow::Borrowed(include_bytes!("../assets/fonts/Geist-Bold.ttf")),
        Cow::Borrowed(include_bytes!("../assets/fonts/GeistMono-Regular.ttf")),
        Cow::Borrowed(include_bytes!("../assets/fonts/GeistMono-Medium.ttf")),
        Cow::Borrowed(include_bytes!("../assets/fonts/GeistMono-SemiBold.ttf")),
    ]
}

/// Registers bundled `Geist` and `Geist Mono` fonts with `cx.text_system()` once per `App`.
pub fn register_bundled_fonts(cx: &mut App) {
    if cx.has_global::<BundledFontsRegistered>() {
        return;
    }
    let _ = cx.text_system().add_fonts(bundled_fonts());
    cx.set_global(BundledFontsRegistered);
}
