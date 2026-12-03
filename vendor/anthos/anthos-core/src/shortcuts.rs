//! Unified global command shortcut catalog (`ShortcutRegistry` & `ShortcutSpec`) shared across
//! GPUI keybindings, menu `Kbd` badges, tooltips, and command palettes.

use gpui::{App, Global, SharedString};

/// Single registered keyboard shortcut metadata record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShortcutSpec {
    pub id: SharedString,
    pub label: SharedString,
    pub category: Option<SharedString>,
    pub keystroke: SharedString,
}

impl ShortcutSpec {
    pub fn new(
        id: impl Into<SharedString>,
        label: impl Into<SharedString>,
        keystroke: impl Into<SharedString>,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            category: None,
            keystroke: keystroke.into(),
        }
    }

    pub fn category(mut self, category: impl Into<SharedString>) -> Self {
        self.category = Some(category.into());
        self
    }

    /// Formats `keystroke` for the active OS (`⌘K` / `⇧⌘P` on macOS, `Ctrl+K` / `Ctrl+Shift+P` elsewhere).
    pub fn display_hint(&self) -> SharedString {
        format_keystroke_hint(&self.keystroke, cfg!(target_os = "macos")).into()
    }
}

/// Formats a normalized keystroke spec (`"cmd-k"`, `"secondary-shift-p"`, `"f12"`) for display.
pub fn format_keystroke_hint(spec: &str, macos: bool) -> String {
    let parts: Vec<&str> = spec
        .split('-')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    if parts.is_empty() {
        return String::new();
    }

    let mut shift = false;
    let mut alt = false;
    let mut ctrl = false;
    let mut cmd = false;
    let mut key = "";

    for (idx, part) in parts.iter().enumerate() {
        let lower = part.to_ascii_lowercase();
        if idx + 1 == parts.len() {
            key = match lower.as_str() {
                "space" => "Space",
                "enter" | "return" => "Enter",
                "escape" | "esc" => "Esc",
                "backspace" => "Backspace",
                "tab" => "Tab",
                "up" => "↑",
                "down" => "↓",
                "left" => "←",
                "right" => "→",
                _ => part,
            };
        } else {
            match lower.as_str() {
                "secondary" | "cmd" | "super" | "meta" => {
                    if macos {
                        cmd = true;
                    } else {
                        ctrl = true;
                    }
                }
                "ctrl" | "control" => ctrl = true,
                "alt" | "opt" | "option" => alt = true,
                "shift" => shift = true,
                _ => {}
            }
        }
    }

    let key_upper = if key.chars().count() == 1 {
        key.to_ascii_uppercase()
    } else if key.starts_with('f') && key[1..].chars().all(|c| c.is_ascii_digit()) {
        key.to_ascii_uppercase()
    } else {
        key.to_string()
    };

    if macos {
        let mut out = String::new();
        if ctrl {
            out.push('⌃');
        }
        if alt {
            out.push('⌥');
        }
        if shift {
            out.push('⇧');
        }
        if cmd {
            out.push('⌘');
        }
        out.push_str(&key_upper);
        out
    } else {
        let mut tokens: Vec<&str> = Vec::new();
        if ctrl {
            tokens.push("Ctrl");
        }
        if alt {
            tokens.push("Alt");
        }
        if shift {
            tokens.push("Shift");
        }
        if cmd {
            tokens.push("Super");
        }
        tokens.push(&key_upper);
        tokens.join("+")
    }
}

/// Application-wide shortcut registry stored as a GPUI [`Global`].
#[derive(Clone, Debug, Default)]
pub struct ShortcutRegistry {
    entries: Vec<ShortcutSpec>,
}

impl Global for ShortcutRegistry {}

impl ShortcutRegistry {
    pub fn ensure(cx: &mut App) -> &mut Self {
        cx.default_global::<Self>()
    }

    /// Inserts or replaces a shortcut spec matching `spec.id`.
    pub fn register(&mut self, spec: ShortcutSpec) {
        if let Some(existing) = self.entries.iter_mut().find(|s| s.id == spec.id) {
            *existing = spec;
        } else {
            self.entries.push(spec);
        }
    }

    pub fn get(&self, id: &str) -> Option<&ShortcutSpec> {
        self.entries.iter().find(|s| s.id.as_ref() == id)
    }

    pub fn hint_for(id: &str, cx: &App) -> Option<SharedString> {
        cx.try_global::<Self>()
            .and_then(|reg| reg.get(id))
            .map(ShortcutSpec::display_hint)
    }

    pub fn entries(&self) -> &[ShortcutSpec] {
        &self.entries
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcut_registry_formats_cross_platform_hints_and_upserts() {
        assert_eq!(format_keystroke_hint("secondary-k", false), "Ctrl+K");
        assert_eq!(format_keystroke_hint("secondary-k", true), "⌘K");
        assert_eq!(
            format_keystroke_hint("secondary-shift-p", false),
            "Ctrl+Shift+P"
        );
        assert_eq!(format_keystroke_hint("secondary-shift-p", true), "⇧⌘P");
        assert_eq!(format_keystroke_hint("f12", false), "F12");

        let mut reg = ShortcutRegistry::default();
        reg.register(ShortcutSpec::new("cmd.open", "Open File", "secondary-o"));
        reg.register(
            ShortcutSpec::new("cmd.open", "Open Media", "secondary-shift-o")
                .category("Navigation"),
        );
        assert_eq!(reg.entries().len(), 1);
        let entry = reg.get("cmd.open").expect("registered entry");
        assert_eq!(entry.label.as_ref(), "Open Media");
        assert_eq!(entry.category.as_deref(), Some("Navigation"));
    }
}
