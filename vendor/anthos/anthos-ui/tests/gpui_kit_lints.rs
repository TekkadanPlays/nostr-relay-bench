//! Mechanical `gpui-kit` desktop-native design & coding lints for Anthos.
//!
//! Enforces desktop pointer semantics, monotonic `SpacingTokens` / `concentric_radius`,
//! and narrow R0–R2 root-window notification discipline during `cargo test -p anthos-ui --offline`.

use std::fs;
use std::path::{Path, PathBuf};

fn collect_rs_recursive(dir: &Path, root: &Path, out: &mut Vec<(String, String)>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if path
                .file_name()
                .is_some_and(|n| n == "target" || n == "tests")
            {
                continue;
            }
            collect_rs_recursive(&path, root, out);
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

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("workspace root")
        .to_path_buf()
}

/// Enforces the `gpui-kit` desktop pointer convention:
/// default arrow cursor on buttons, switches, menus, tabs, rows, and in-app controls;
/// `.cursor_pointer()` is strictly restricted to external `Link` widgets (`ButtonVariant::Link`).
#[test]
fn no_pointer_cursor_on_non_link_controls_in_ui_crates() {
    let root = workspace_root();
    let ui_crates = [
        "anthos-base",
        "anthos-ui",
        "anthos-ui-ai",
        "anthos-ui-ide",
        "anthos-ui-verticals",
        "anthos-ui-workspace",
        "anthos-charts",
        "anthos-devtools",
        "anthos-flow",
        "anthos-m3",
        "anthos-scroll",
        "anthos-surface",
    ];
    let mut scan_roots: Vec<PathBuf> = ui_crates
        .iter()
        .map(|crate_name| root.join("crates").join(crate_name).join("src"))
        .collect();
    scan_roots.push(root.join("apps/harness/src"));
    scan_roots.push(root.join("apps/handbook/src"));
    let mut violations = Vec::new();
    for src in scan_roots {
        let mut files = Vec::new();
        collect_rs_recursive(&src, &root, &mut files);
        for (rel, content) in files {
            for (line_no, code) in non_comment_lines(&content) {
                if !code.contains("cursor_pointer(") && !code.contains("PointingHand") {
                    continue;
                }
                // Only `ButtonVariant::Link` (`button.rs`) and external `Link` (`link.rs`) may use a pointer hand.
                let is_allowed_link = (rel == "crates/anthos-ui/src/button.rs"
                    && code.contains("ButtonVariant::Link"))
                    || rel == "crates/anthos-ui/src/link.rs";
                if !is_allowed_link {
                    violations.push(format!("{rel}:{line_no}: {code}"));
                }
            }
        }
    }
    assert!(
        violations.is_empty(),
        "`gpui-kit` desktop pointer rule violated: `.cursor_pointer()` is allowed ONLY on external Link controls (`ButtonVariant::Link`), never on buttons/menus/tabs/rows:\n{}",
        violations.join("\n")
    );
}

/// Ensures `SpacingTokens` and `concentric_radius` stay available on `Theme` and obey
/// the `gpui-kit` monotonic spatial scale.
#[test]
fn theme_exposes_gpui_kit_spacing_and_concentric_radius() {
    let theme = anthos_core::Theme::default();
    let sp = theme.spacing_tokens();
    assert!(sp.xxs < sp.xs && sp.xs < sp.sm && sp.sm < sp.md && sp.md < sp.lg && sp.lg < sp.xl && sp.xl < sp.xxl);
    assert_eq!(
        theme.concentric_radius(gpui::px(12.0), sp.xs),
        gpui::px(8.0)
    );
    let sharp = theme.with_radius(gpui::px(0.0));
    assert_eq!(
        sharp.concentric_radius(gpui::px(12.0), sp.xs),
        gpui::px(0.0)
    );
}

/// Prevents root-window R3 re-render fan-out: `SuiteWindow` (`apps/harness/src/lib.rs`) may only
/// observe shell-level preferences and the window modal (`<= 3` observers), delegating domain
/// subscriptions to narrow capability-scoped R2 viewports (`surface_viewport.rs`).
#[test]
fn no_root_window_domain_notify_fanout() {
    let root = workspace_root();
    let lib_rs = fs::read_to_string(root.join("apps/harness/src/lib.rs"))
        .expect("read apps/harness/src/lib.rs");
    let observe_count = non_comment_lines(&lib_rs)
        .filter(|(_, code)| code.contains("cx.observe("))
        .count();
    assert!(
        observe_count <= 3,
        "Root `SuiteWindow` has {observe_count} `cx.observe(` listeners (max 3); route domain subscriptions through narrow R2 views in `surface_viewport.rs`."
    );
}

/// Prevents 3 FPS CPU rasterization & GPU atlas leaks inside UI components and apps:
/// UI crates, `anthos-p5`, and app views must use hardware GPUI shaders (`linear_gradient`,
/// SDF `quad`, `paint_path`) or audited GPU presenters (`anthos-3d`), never ad-hoc `RenderImage::new`.
#[test]
fn no_unmanaged_render_image_allocation_in_ui_and_apps() {
    let root = workspace_root();
    let scan_dirs = [
        root.join("crates/anthos-ui/src"),
        root.join("crates/anthos-ui-ai/src"),
        root.join("crates/anthos-ui-ide/src"),
        root.join("crates/anthos-ui-verticals/src"),
        root.join("crates/anthos-ui-workspace/src"),
        root.join("crates/anthos-charts/src"),
        root.join("crates/anthos-flow/src"),
        root.join("crates/anthos-m3/src"),
        root.join("crates/anthos-surface/src"),
        root.join("crates/anthos-p5/src"),
        root.join("apps/handbook/src"),
        root.join("apps/harness/src"),
    ];
    let mut violations = Vec::new();
    for src in scan_dirs {
        let mut files = Vec::new();
        collect_rs_recursive(&src, &root, &mut files);
        for (rel, content) in files {
            for (line_no, code) in non_comment_lines(&content) {
                if code.contains("RenderImage::new(") {
                    violations.push(format!("{rel}:{line_no}: {code}"));
                }
            }
        }
    }
    assert!(
        violations.is_empty(),
        "Unmanaged `RenderImage::new` found in UI/`anthos-p5`/app code (causes per-frame CPU rasterization & VRAM leaks; use hardware `linear_gradient`/SDF `quad`/`paint_path` or `anthos-3d` presenters):\n{}",
        violations.join("\n")
    );
}

/// Ensures `HandbookAppView` never subscribes to continuous `R0` stage views (`p5_stage`) and
/// `p5_studio` never regresses to background `timer(...ms)` polling that re-renders the whole Handbook.
#[test]
fn no_handbook_root_frame_ticker_fanout() {
    let root = workspace_root();
    let app_rs = fs::read_to_string(root.join("apps/handbook/src/app.rs"))
        .expect("read apps/handbook/src/app.rs");
    for (line_no, code) in non_comment_lines(&app_rs) {
        assert!(
            !code.contains("cx.observe(&p5_stage"),
            "apps/handbook/src/app.rs:{line_no} must NEVER observe `p5_stage` (`R3` full-window re-render)"
        );
    }
    let p5_mod = fs::read_to_string(root.join("apps/handbook/src/routes/p5_studio/mod.rs"))
        .expect("read apps/handbook/src/routes/p5_studio/mod.rs");
    for (line_no, code) in non_comment_lines(&p5_mod) {
        assert!(
            !code.contains("Duration::from_millis("),
            "apps/handbook/src/routes/p5_studio/mod.rs:{line_no} must use `R0` `window.request_animation_frame()`, not timer polling"
        );
    }
}
