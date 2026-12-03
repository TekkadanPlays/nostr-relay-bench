//! Clean cross-platform clipboard read/write helpers without requiring raw GPUI imports.

use gpui::{App, ClipboardItem};

/// Copies plain UTF-8 `text` into the system clipboard (or headless clipboard in tests).
pub fn write_clipboard_text(text: impl Into<String>, cx: &mut App) {
    cx.write_to_clipboard(ClipboardItem::new_string(text.into()));
}

/// Reads plain UTF-8 text from the system clipboard if present.
pub fn read_clipboard_text(cx: &App) -> Option<String> {
    cx.read_from_clipboard().and_then(|item| item.text())
}
