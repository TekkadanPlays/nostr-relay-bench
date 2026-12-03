//! Thread-local frame-scoped text span capture for headless E2E queries and WCAG contrast auditing.
//!
//! Zero overhead in live 240Hz rendering: [`record_painted_text`] is only invoked when an outer
//! [`capture_painted_texts`] scope is active during headless/audit passes.

use std::cell::RefCell;

use gpui::{Bounds, Hsla, Pixels, SharedString};

/// Metadata captured during prepaint for a rendered text label or copy span.
#[derive(Clone, Debug)]
pub struct PaintedTextSpan {
    pub text: SharedString,
    pub bounds: Bounds<Pixels>,
    pub font_px: f32,
    pub color: Hsla,
    pub truncated: bool,
}

/// Metadata captured during prepaint for a rendered text input's glyph size and caret height.
#[derive(Clone, Copy, Debug)]
pub struct AuditInputSpan {
    pub bounds: Bounds<Pixels>,
    pub font_px: f32,
    pub caret_px: f32,
    pub multiline: bool,
}

thread_local! {
    static AUDIT_TEXT_SPANS: RefCell<Option<Vec<PaintedTextSpan>>> = const { RefCell::new(None) };
    static AUDIT_INPUT_SPANS: RefCell<Option<Vec<AuditInputSpan>>> = const { RefCell::new(None) };
}

/// Returns `true` when the current thread is inside [`capture_painted_texts`].
#[inline]
pub fn is_text_audit_active() -> bool {
    AUDIT_TEXT_SPANS.with(|cell| cell.borrow().is_some())
}

/// Records a painted text span if an audit capture scope is active and the string is non-blank.
#[inline]
pub fn record_painted_text(span: PaintedTextSpan) {
    if span.text.trim().is_empty() {
        return;
    }
    AUDIT_TEXT_SPANS.with(|cell| {
        if let Some(ref mut vec) = *cell.borrow_mut() {
            vec.push(span);
        }
    });
}

/// Records an input typography & caret height sample if an audit capture scope is active.
#[inline]
pub fn record_audit_input(span: AuditInputSpan) {
    AUDIT_INPUT_SPANS.with(|cell| {
        if let Some(ref mut vec) = *cell.borrow_mut() {
            vec.push(span);
        }
    });
}

/// Captures every [`PaintedTextSpan`] and [`AuditInputSpan`] prepainted while `f` runs.
pub fn capture_painted_texts<R>(f: impl FnOnce() -> R) -> (R, Vec<PaintedTextSpan>) {
    let (res, texts, _) = capture_audit_spans(f);
    (res, texts)
}

/// Captures both [`PaintedTextSpan`]s and [`AuditInputSpan`]s during a headless frame pass.
pub fn capture_audit_spans<R>(
    f: impl FnOnce() -> R,
) -> (R, Vec<PaintedTextSpan>, Vec<AuditInputSpan>) {
    let prev_text = AUDIT_TEXT_SPANS.with(|cell| cell.borrow_mut().replace(Vec::new()));
    let prev_input = AUDIT_INPUT_SPANS.with(|cell| cell.borrow_mut().replace(Vec::new()));
    let result = f();
    let captured_texts = AUDIT_TEXT_SPANS.with(|cell| {
        let out = cell.borrow_mut().take().unwrap_or_default();
        if let Some(old) = prev_text {
            *cell.borrow_mut() = Some(old);
        }
        out
    });
    let captured_inputs = AUDIT_INPUT_SPANS.with(|cell| {
        let out = cell.borrow_mut().take().unwrap_or_default();
        if let Some(old) = prev_input {
            *cell.borrow_mut() = Some(old);
        }
        out
    });
    (result, captured_texts, captured_inputs)
}
