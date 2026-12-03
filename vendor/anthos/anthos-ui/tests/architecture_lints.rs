//! Compile/test-time UI primitive & render-safety guardrails for `anthos-ui`.
//!
//! Enforces `.agents/rules/anthos-rules.md` mechanically across `anthos-ui*`, `anthos-charts`,
//! `anthos-flow`, and `anthos-surface` (including nested submodules) so regressions in color
//! hardcoding, magic overlay offsets, unscoped dynamic `ElementId`s, or render-only `Window`
//! calls inside event closures fail `cargo test` immediately.

use std::fs;
use std::path::{Path, PathBuf};

fn collect_crate_rs_recursive(dir: &Path, prefix: &str, out: &mut Vec<(String, String)>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if path.is_dir() {
            let sub_prefix = format!("{prefix}/{name}");
            collect_crate_rs_recursive(&path, &sub_prefix, out);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            let rel_name = format!("{prefix}/{name}");
            let content = fs::read_to_string(&path).expect("read source file");
            out.push((rel_name, content));
        }
    }
}

fn ui_src_files() -> Vec<(String, String)> {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let crates_dir = manifest_dir.parent().expect("crates dir");
    let mut files = Vec::new();
    for entry in fs::read_dir(crates_dir).expect("read crates/") {
        let entry = entry.expect("crate entry");
        let crate_name = entry.file_name().to_string_lossy().into_owned();
        if !crate_name.starts_with("anthos-ui")
            && crate_name != "anthos-base"
            && crate_name != "anthos-charts"
            && crate_name != "anthos-flow"
            && crate_name != "anthos-surface"
            && crate_name != "anthos-m3"
        {
            continue;
        }
        let src_dir = entry.path().join("src");
        if !src_dir.is_dir() {
            continue;
        }
        collect_crate_rs_recursive(&src_dir, &crate_name, &mut files);
    }
    files.sort_by(|a, b| a.0.cmp(&b.0));
    files
}

fn non_comment_lines(content: &str) -> impl Iterator<Item = (usize, &str)> {
    content.lines().enumerate().filter_map(|(idx, line)| {
        let trimmed = line.trim();
        if trimmed.starts_with("//") {
            None
        } else {
            let code_only = trimmed.split("//").next().unwrap_or(trimmed);
            Some((idx + 1, code_only))
        }
    })
}

fn collect_rs_files(dir: &Path, root: &Path, out: &mut Vec<(String, String)>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if path.file_name().is_some_and(|n| n == "target" || n == "tests") {
                continue;
            }
            collect_rs_files(&path, root, out);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            let rel = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            let content = fs::read_to_string(&path).expect("read rust source");
            out.push((rel, content));
        }
    }
}

#[test]
fn no_raw_color_literals_in_anthos_ui() {
    let mut violations = Vec::new();
    for (file, content) in ui_src_files() {
        for (line_no, code) in non_comment_lines(&content) {
            if code.contains("hsla(") || code.contains("rgb(") {
                violations.push(format!("{file}:{line_no}: {code}"));
            }
        }
    }
    assert!(
        violations.is_empty(),
        "Raw `hsla(` / `rgb(` color literals are banned in `anthos-ui` (use `cx.theme()` semantic tokens or `gpui::transparent_black()`):\n{}",
        violations.join("\n")
    );
}

#[test]
fn no_raw_portals_or_magic_offsets_in_anthos_ui() {
    let mut violations = Vec::new();
    for (file, content) in ui_src_files() {
        for (line_no, code) in non_comment_lines(&content) {
            if code.contains("anchored(") || code.contains(".offset(point(") {
                violations.push(format!("{file}:{line_no}: {code}"));
            }
        }
    }
    assert!(
        violations.is_empty(),
        "Raw `anchored(` and magic `.offset(point(` are banned in `anthos-ui` (use `anthos_primitives::{{Popper, ModalPortal, PointPortal, ViewportDock}}`):\n{}",
        violations.join("\n")
    );
}

#[test]
fn no_unscoped_named_integer_ids_in_anthos_ui() {
    let mut violations = Vec::new();
    for (file, content) in ui_src_files() {
        for (line_no, code) in non_comment_lines(&content) {
            if code.contains("ElementId::NamedInteger(") {
                violations.push(format!("{file}:{line_no}: {code}"));
            }
        }
    }
    assert!(
        violations.is_empty(),
        "Unscoped `ElementId::NamedInteger` is banned in `anthos-ui` because multiple instances collide (use `anthos_primitives::child_id(&self.id, ...)`):\n{}",
        violations.join("\n")
    );
}

#[test]
fn no_render_only_window_calls_in_event_closures() {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let workspace_root = manifest_dir
        .parent()
        .and_then(Path::parent)
        .expect("workspace root");

    let mut files = Vec::new();
    collect_rs_files(&workspace_root.join("crates"), workspace_root, &mut files);
    collect_rs_files(&workspace_root.join("apps"), workspace_root, &mut files);
    files.sort_by(|a, b| a.0.cmp(&b.0));

    let event_openers = [
        ".on_click(",
        ".on_mouse_down(",
        ".on_mouse_up(",
        ".on_mouse_move(",
        ".on_mouse_event(",
        ".on_hover(",
        ".on_key_down(",
        ".on_key_up(",
        ".capture_key_down(",
        ".capture_key_up(",
        ".on_drag_start(",
        ".on_drag_move(",
        ".on_drag_end(",
        ".on_action(",
    ];
    let render_only_calls = [
        ".use_keyed_state(",
        ".use_state(",
        ".request_animation_frame(",
        ".defer_draw(",
        ".use_asset(",
        ".current_view(",
        ".with_element_state(",
    ];

    let mut violations = Vec::new();
    for (file, content) in files {
        let mut paren_depth: i32 = 0;
        let mut active_event_depths: Vec<i32> = Vec::new();

        for (line_no, code) in non_comment_lines(&content) {
            if !active_event_depths.is_empty() {
                for banned in render_only_calls {
                    if code.contains(banned) {
                        violations.push(format!("{file}:{line_no}: {code}"));
                    }
                }
            }

            let mut in_str = false;
            let mut prev_escape = false;
            let bytes = code.as_bytes();
            let mut i = 0;
            while i < bytes.len() {
                let ch = bytes[i] as char;
                if in_str {
                    if prev_escape {
                        prev_escape = false;
                    } else if ch == '\\' {
                        prev_escape = true;
                    } else if ch == '"' {
                        in_str = false;
                    }
                    i += 1;
                    continue;
                }
                if ch == '"' {
                    in_str = true;
                    i += 1;
                    continue;
                }

                let tail = &bytes[i..];
                let mut matched_opener = None;
                for opener in event_openers {
                    if tail.starts_with(opener.as_bytes()) {
                        matched_opener = Some(opener);
                        break;
                    }
                }
                if let Some(opener) = matched_opener {
                    paren_depth += 1;
                    active_event_depths.push(paren_depth);
                    i += opener.len();
                    continue;
                }

                if ch == '(' {
                    paren_depth += 1;
                } else if ch == ')' {
                    active_event_depths.retain(|&d| d < paren_depth);
                    paren_depth = (paren_depth - 1).max(0);
                }
                i += 1;
            }
        }
    }

    assert!(
        violations.is_empty(),
        "Render-only `Window` methods (`use_keyed_state`, `request_animation_frame`, `current_view`, etc.) panic during `Window::dispatch_event` when `rendered_entity_stack` is empty. Acquire `Entity<T>` during `render`/`request_layout`/`paint` and clone it into the event closure instead:\n{}",
        violations.join("\n")
    );
}

#[test]
fn no_unsized_min_w_0_flex_columns_in_workspace() {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let workspace_root = manifest_dir
        .parent()
        .and_then(Path::parent)
        .expect("workspace root");

    let mut files = Vec::new();
    collect_rs_files(&workspace_root.join("crates"), workspace_root, &mut files);
    collect_rs_files(&workspace_root.join("apps"), workspace_root, &mut files);
    files.sort_by(|a, b| a.0.cmp(&b.0));

    let mut violations = Vec::new();
    for (file, content) in files {
        let lines: Vec<&str> = content.lines().collect();
        for (idx, line) in lines.iter().enumerate() {
            if !line.contains("div()") {
                continue;
            }
            let mut chain = String::new();
            for sub in &lines[idx..(idx + 14).min(lines.len())] {
                let trimmed = sub.trim();
                if trimmed.starts_with("//") {
                    continue;
                }
                if trimmed == "}" {
                    break;
                }
                if let Some(before_child) = trimmed.split(".child(").next() {
                    let before_children = before_child.split(".children(").next().unwrap_or(before_child);
                    chain.push_str(before_children);
                    if trimmed.contains(".child(") || trimmed.contains(".children(") || trimmed.ends_with(';') {
                        break;
                    }
                }
            }
            if chain.contains(".flex_col()") && chain.contains(".min_w_0()") {
                let has_explicit_width = chain.contains(".flex_1()")
                    || chain.contains(".w_full()")
                    || chain.contains(".size_full()")
                    || chain.contains(".w(");
                if !has_explicit_width {
                    violations.push(format!("{}:{}: {}", file, idx + 1, line.trim()));
                }
            }
        }
    }

    assert!(
        violations.is_empty(),
        "`div()...flex_col()...min_w_0()` without `.flex_1()` or `.w_full()` collapses text to 1-character-per-line (`AvailableSpace::MinContent`) inside horizontal flex rows:\n{}",
        violations.join("\n")
    );
}
