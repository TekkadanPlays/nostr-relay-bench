//! Workspace-wide license, layering, render-budget, and DirectX SDF guardrails.

use std::fs;
use std::path::{Path, PathBuf};

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("workspace root")
        .to_path_buf()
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

const TRACKED_GPL_ZED_CRATES: &[&str] = &[
    "clock",
    "rope",
    "text",
    "streaming_diff",
];

fn collect_manifests(root: &Path) -> Vec<PathBuf> {
    let mut manifests = vec![root.join("Cargo.toml")];
    for subdir in ["crates", "crates/domains", "apps"] {
        let dir = root.join(subdir);
        if let Ok(entries) = fs::read_dir(dir) {
            for e in entries.flatten() {
                let toml = e.path().join("Cargo.toml");
                if toml.exists() {
                    manifests.push(toml);
                }
            }
        }
    }
    manifests
}

fn extract_zed_crate_refs(toml_content: &str) -> Vec<String> {
    let mut refs = Vec::new();
    for line in toml_content.lines() {
        let code_only = line.split('#').next().unwrap_or("").replace('\\', "/");
        let mut rest = code_only.as_str();
        while let Some(idx) = rest.find("zed/crates/") {
            let after = &rest[idx + "zed/crates/".len()..];
            let name: String = after
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
                .collect();
            let nlen = name.len();
            if !name.is_empty() && !refs.contains(&name) {
                refs.push(name);
            }
            rest = &after[nlen..];
        }
    }
    refs
}

#[test]
fn zed_ui_crates_stay_banned_and_gpl_deps_are_tracked() {
    let root = workspace_root();
    let manifests = collect_manifests(&root);

    let banned = [
        "zed/crates/ui",
        "zed/crates/theme",
        "zed/crates/editor",
        "zed/crates/workspace",
        "zed/crates/settings",
        "zed/crates/sqlez",
        "zed/crates/lmstudio",
        "tinyagents",
    ];
    let mut violations = Vec::new();
    let mut seen_zed_crates = Vec::new();

    for path in &manifests {
        let content = fs::read_to_string(path).expect("read Cargo.toml");
        for (line_no, line) in content.lines().enumerate() {
            let code_only = line.split('#').next().unwrap_or("").replace('\\', "/");
            for b in banned {
                if code_only.contains(b) {
                    violations.push(format!(
                        "{}:{}: references banned monolith/unapproved crate `{b}`",
                        path.display(),
                        line_no + 1
                    ));
                }
            }
        }
        for zed_crate in extract_zed_crate_refs(&content) {
            if !seen_zed_crates.contains(&zed_crate) {
                seen_zed_crates.push(zed_crate);
            }
        }
    }

    let license_gpl = root.join("LICENSE-GPL");
    if !license_gpl.exists() {
        violations.push("Missing root `LICENSE-GPL` file for tracked GPL-3.0 dependencies".into());
    }
    let readme = fs::read_to_string(root.join("README.md")).unwrap_or_default();
    let notice = fs::read_to_string(root.join("NOTICE")).unwrap_or_default();

    for tracked in TRACKED_GPL_ZED_CRATES {
        let readme_row = format!("| `{tracked}` |");
        if !readme.contains(&readme_row) || !readme.contains("GPL-3.0-or-later") {
            violations.push(format!("`README.md` missing tracked GPL-3.0 table row `{readme_row}`"));
        }
        let notice_token = format!("`{tracked}`");
        if !notice.contains(&notice_token) || !notice.contains("GPL-3.0-or-later") {
            violations.push(format!("`NOTICE` missing GPL-3.0 attribution for `{tracked}`"));
        }
    }

    let zed_crates_root = root
        .parent()
        .map(|p| p.join("zed/crates"))
        .filter(|d| d.exists())
        .or_else(|| {
            root.parent()
                .and_then(Path::parent)
                .map(|p| p.join("vendor/zed/crates"))
        });
    if let Some(zed_dir) = zed_crates_root.filter(|d| d.exists()) {
        if let Ok(lock_raw) = fs::read_to_string(root.join("Cargo.lock")) {
            for block in lock_raw.split("\n[[package]]") {
                if block.lines().any(|l| l.trim_start().starts_with("source =")) {
                    continue;
                }
                if let Some(pkg_name) = block.lines().find_map(|l| {
                    let t = l.trim();
                    t.strip_prefix("name = \"")?.strip_suffix('"')
                }) && zed_dir.join(pkg_name).join("Cargo.toml").exists()
                    && !seen_zed_crates.iter().any(|s| s == pkg_name)
                {
                    seen_zed_crates.push(pkg_name.to_string());
                }
            }
        }
        for zed_crate in &seen_zed_crates {
            let upstream_toml = zed_dir.join(zed_crate).join("Cargo.toml");
            if let Ok(up_content) = fs::read_to_string(&upstream_toml) {
                let is_gpl = up_content.lines().any(|l| {
                    let t = l.trim();
                    t.starts_with("license") && t.to_ascii_uppercase().contains("GPL")
                });
                if is_gpl && !TRACKED_GPL_ZED_CRATES.contains(&zed_crate.as_str()) {
                    violations.push(format!(
                        "Untracked GPL Zed crate `{zed_crate}` referenced in Cargo.toml; register it in `TRACKED_GPL_ZED_CRATES`, `README.md`, and `NOTICE`"
                    ));
                }
            }
        }
    }

    assert!(
        violations.is_empty(),
        "License governance violation detected:\n{}",
        violations.join("\n")
    );
}

#[test]
fn no_blocking_git_or_process_spawns_in_gallery_render() {
    let root = workspace_root();
    let mut files = Vec::new();
    collect_rs_files(&root.join("apps/harness/src"), &root, &mut files);
    files.sort_by(|a, b| a.0.cmp(&b.0));

    let mut violations = Vec::new();
    for (file, content) in files {
        if file == "apps/harness/src/domains/mod.rs" {
            continue;
        }
        for (line_no, code) in non_comment_lines(&content) {
            if code.contains("Command::new(")
                || code.contains("inspect_git_repo(")
                || code.contains("inspect_project_git_repo(")
                || code.contains("inspect_git_repo_scoped(")
                || code.contains("current_workspace_tree_hash(")
            {
                violations.push(format!("{file}:{line_no}: {code}"));
            }
        }
    }

    assert!(
        violations.is_empty(),
        "Synchronous `Command::new`, `inspect_git_repo`, or `current_workspace_tree_hash` calls are banned in UI view files (`< 1 ms` render budget; read `GlobalGit` / `try_git_snapshot` or `background_executor().spawn` instead):\n{}",
        violations.join("\n")
    );
}

#[test]
fn whiteboard_pan_zoom_drag_stays_zero_io_and_isolated() {
    let root = workspace_root();
    let wb_src = fs::read_to_string(
        root.join("apps/harness/src/domains/brain/whiteboard_view.rs"),
    )
    .expect("whiteboard_view.rs");
    assert!(
        wb_src.contains("impl Render for WhiteboardCanvasView"),
        "Whiteboard must mount as an isolated GPUI Render entity so 240Hz pan/drag never repaints SuiteWindow"
    );
    assert!(
        wb_src.contains(".on_mouse_up(MouseButton::Middle")
            && wb_src.contains(".on_mouse_up_out(MouseButton::Middle"),
        "Middle-click drag must release cleanly on both inside and outside MouseUp"
    );

    let mv_body = wb_src
        .split("fn handle_stage_mouse_move(")
        .nth(1)
        .and_then(|s| s.split("fn handle_stage_key_down(").next())
        .expect("handle_stage_mouse_move section");
    assert!(
        !mv_body.contains("mutate_persisted_graph"),
        "handle_stage_mouse_move must never mutate or persist Graph during 240Hz pointer movement"
    );

    let wh_body = wb_src
        .split(".on_scroll(")
        .nth(1)
        .and_then(|s| s.split(".on_mouse_down(MouseButton::Middle").next())
        .expect("on_scroll section");
    assert!(
        !wh_body.contains("mutate_persisted_graph"),
        "on_scroll must update camera Viewport in RAM without synchronous Graph persistence"
    );
}

#[test]
fn no_unclamped_pill_radii_in_raw_paint_quad() {
    let root = workspace_root();
    let mut files = Vec::new();
    collect_rs_files(&root.join("crates"), &root, &mut files);
    collect_rs_files(&root.join("apps"), &root, &mut files);
    files.sort_by(|a, b| a.0.cmp(&b.0));

    let mut violations = Vec::new();
    for (file, content) in files {
        for (line_no, code) in non_comment_lines(&content) {
            if code.contains("Corners::all(px(999") || code.contains("Corners::all(px(9999") {
                violations.push(format!("{file}:{line_no}: {code}"));
            }
        }
    }

    assert!(
        violations.is_empty(),
        "Passing `Corners::all(px(999...))` to raw `gpui::quad`/`gpui::fill` bypasses `Div` half-size clamping and makes the DirectX 2D rounded-rect SDF positive everywhere (rendering the element 100% invisible). Clamp to `min(width, height) * 0.5` instead:\n{}",
        violations.join("\n")
    );
}

#[test]
fn no_moxie_references_in_anthos() {
    let root = workspace_root();
    let mut checked = Vec::new();
    for top_file in ["Cargo.toml", "DESIGN.md"] {
        let p = root.join(top_file);
        if let Ok(content) = fs::read_to_string(&p) {
            checked.push((top_file.to_string(), content));
        }
    }
    for subdir in ["crates", "apps"] {
        let dir = root.join(subdir);
        if let Ok(entries) = fs::read_dir(&dir) {
            for e in entries.flatten() {
                let toml = e.path().join("Cargo.toml");
                if let Ok(content) = fs::read_to_string(&toml) {
                    let rel = toml
                        .strip_prefix(&root)
                        .unwrap_or(&toml)
                        .to_string_lossy()
                        .replace('\\', "/");
                    checked.push((rel, content));
                }
            }
        }
    }
    collect_rs_files(&root.join("crates"), &root, &mut checked);
    collect_rs_files(&root.join("apps"), &root, &mut checked);
    checked.sort_by(|a, b| a.0.cmp(&b.0));

    let needle_word = ["mox", "ie"].concat();
    let needle_ns = ["mox", "."].concat();

    let mut violations = Vec::new();
    for (file, content) in checked {
        for (idx, line) in content.lines().enumerate() {
            let lower = line.to_ascii_lowercase();
            if lower.contains(&needle_word) || lower.contains(&needle_ns) {
                violations.push(format!("{}:{}: {}", file, idx + 1, line.trim()));
            }
        }
    }

    assert!(
        violations.is_empty(),
        "External unapproved framework namespaces (`moxie` / `mox.*`) are banned from tracked Anthos manifests and source files (keep experimental archives in git-ignored `.local-ignored/`):\n{}",
        violations.join("\n")
    );
}

fn manifest_deps(toml: &str) -> Vec<String> {
    let mut in_deps = false;
    let mut out = Vec::new();
    for line in toml.lines().map(str::trim) {
        if line.starts_with('[') {
            in_deps = line == "[dependencies]";
            continue;
        }
        if in_deps
            && let Some((name, _)) = line.split_once(['=', '.'])
            && !name.trim().is_empty()
            && !name.trim_start().starts_with('#')
        {
            out.push(name.trim().to_string());
        }
    }
    out
}

#[test]
fn no_upward_layer_dependencies_in_spec_and_state_crates() {
    let root = workspace_root();
    let rules: [(&str, &[&str]); 10] = [
        ("anthos-contracts", &["gpui", "anthos-agent", "anthos-state", "anthos-surface", "anthos-surface-spec", "anthos-ui"]),
        ("anthos-buffer", &["gpui", "anthos-agent", "anthos-state", "anthos-surface", "anthos-ui"]),
        ("anthos-delta", &["gpui", "anthos-agent", "anthos-state", "anthos-surface", "anthos-ui"]),
        ("anthos-flow-spec", &["gpui", "anthos-agent", "anthos-state", "anthos-ui", "anthos-flow"]),
        ("anthos-surface-spec", &["gpui", "anthos-agent", "anthos-state", "anthos-surface", "anthos-ui", "anthos-flow"]),
        ("anthos-state", &["anthos-agent", "anthos-surface", "anthos-surface-spec"]),
        ("anthos-graph", &["gpui", "anthos-agent", "anthos-state"]),
        ("anthos-graph-md", &["gpui", "anthos-agent", "anthos-state", "anthos-ui"]),
        ("anthos-graph-search", &["gpui", "anthos-agent", "anthos-state", "anthos-ui"]),
        ("anthos-mercury", &["gpui", "anthos-agent", "anthos-state", "anthos-surface", "anthos-ui"]),
    ];
    let mut violations = Vec::new();
    for (krate, banned) in rules {
        let path = root.join("crates").join(krate).join("Cargo.toml");
        let toml = fs::read_to_string(&path).unwrap_or_else(|_| panic!("missing {}", path.display()));
        for dep in manifest_deps(&toml) {
            if banned.contains(&dep.as_str()) {
                violations.push(format!("{krate} -> {dep}"));
            }
        }
    }
    assert!(
        violations.is_empty(),
        "Upward / GPU layer dependencies are forbidden (move shared types into anthos-contracts or a *-spec crate): {violations:?}"
    );
}
