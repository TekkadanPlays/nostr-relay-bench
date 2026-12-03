//! Mechanical UI framework boundary & R1 overlay isolation guardrails (`anthos-base`, `anthos-kit`, `anthos-surface`, `apps/handbook`).

use std::fs;
use std::path::{Path, PathBuf};

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("workspace root")
        .to_path_buf()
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
fn anthos_kit_and_handbook_never_depend_on_workstation_crates() {
    let root = workspace_root();
    let targets = [
        "crates/anthos-core/Cargo.toml",
        "crates/anthos-base/Cargo.toml",
        "crates/anthos-icons/Cargo.toml",
        "crates/anthos-primitives/Cargo.toml",
        "crates/anthos-scroll/Cargo.toml",
        "crates/anthos-syntax/Cargo.toml",
        "crates/anthos-text/Cargo.toml",
        "crates/anthos-charts/Cargo.toml",
        "crates/anthos-flow/Cargo.toml",
        "crates/anthos-3d/Cargo.toml",
        "crates/anthos-p5/Cargo.toml",
        "crates/anthos-desktop/Cargo.toml",
        "crates/anthos-devtools/Cargo.toml",
        "crates/anthos-ui/Cargo.toml",
        "crates/anthos-ui-ai/Cargo.toml",
        "crates/anthos-ui-ide/Cargo.toml",
        "crates/anthos-ui-verticals/Cargo.toml",
        "crates/anthos-ui-workspace/Cargo.toml",
        "crates/anthos-surface/Cargo.toml",
        "crates/anthos-m3/Cargo.toml",
        "crates/anthos-kit/Cargo.toml",
        "apps/handbook/Cargo.toml",
        "apps/kit-portable-demo/Cargo.toml",
    ];
    let banned_workstation = [
        "anthos",
        "anthos-agent",
        "anthos-contracts",
        "anthos-state",
        "anthos-mercury",
        "anthos-delta",
        "anthos-issues",
        "anthos-issues-spec",
        "anthos-memory",
        "anthos-memory-reasoner",
        "anthos-memory-spec",
        "anthos-hub",
        "anthos-plan-ingest",
    ];

    let mut violations = Vec::new();
    for rel in targets {
        let path = root.join(rel);
        let raw = fs::read_to_string(&path).unwrap_or_else(|_| panic!("missing {}", path.display()));
        for dep in manifest_deps(&raw) {
            if banned_workstation.contains(&dep.as_str()) {
                violations.push(format!("{rel} -> `{dep}`"));
            }
        }
    }

    assert!(
        violations.is_empty(),
        "UI framework crates and standalone Handbook must stay completely decoupled from Tier-3 workstation/agent/database crates:\n{}",
        violations.join("\n")
    );
}

#[test]
fn permissive_framework_and_agent_crates_have_zero_gpl_dependencies() {
    let root = workspace_root();
    let permissive_manifests = [
        "crates/anthos-core/Cargo.toml",
        "crates/anthos-base/Cargo.toml",
        "crates/anthos-buffer/Cargo.toml",
        "crates/anthos-icons/Cargo.toml",
        "crates/anthos-primitives/Cargo.toml",
        "crates/anthos-scroll/Cargo.toml",
        "crates/anthos-syntax/Cargo.toml",
        "crates/anthos-text/Cargo.toml",
        "crates/anthos-charts/Cargo.toml",
        "crates/anthos-flow-spec/Cargo.toml",
        "crates/anthos-flow/Cargo.toml",
        "crates/anthos-3d-spec/Cargo.toml",
        "crates/anthos-3d/Cargo.toml",
        "crates/anthos-p5/Cargo.toml",
        "crates/anthos-desktop/Cargo.toml",
        "crates/anthos-devtools/Cargo.toml",
        "crates/anthos-ui/Cargo.toml",
        "crates/anthos-ui-ai/Cargo.toml",
        "crates/anthos-ui-ide/Cargo.toml",
        "crates/anthos-ui-verticals/Cargo.toml",
        "crates/anthos-ui-workspace/Cargo.toml",
        "crates/anthos-surface-spec/Cargo.toml",
        "crates/anthos-surface/Cargo.toml",
        "crates/anthos-m3/Cargo.toml",
        "crates/anthos-kit/Cargo.toml",
        "crates/anthos-kit-cli/Cargo.toml",
        "crates/anthos-agent/Cargo.toml",
        "apps/handbook/Cargo.toml",
        "apps/kit-portable-demo/Cargo.toml",
    ];
    let banned_gpl = [
        "clock",
        "rope",
        "zed_text",
        "text",
        "streaming_diff",
        "fuzzy",
        "griffin-delta",
    ];

    let mut violations = Vec::new();
    for rel in permissive_manifests {
        let path = root.join(rel);
        let raw = fs::read_to_string(&path).unwrap_or_else(|_| panic!("missing {}", path.display()));
        for dep in manifest_deps(&raw) {
            if banned_gpl.contains(&dep.as_str()) {
                violations.push(format!("{rel} -> `{dep}` (GPL-3.0)"));
            }
        }
    }

    assert!(
        violations.is_empty(),
        "All MIT OR Apache-2.0 Anthos framework crates, anthos-agent, and Handbook must have zero GPL dependencies:\n{}",
        violations.join("\n")
    );
}

#[test]
fn overlay_and_toast_hosts_enforce_r1_isolation() {
    let root = workspace_root();
    let root_src = fs::read_to_string(root.join("crates/anthos-base/src/root.rs"))
        .expect("crates/anthos-base/src/root.rs");
    assert!(
        !root_src.contains("cx.observe(&overlay_host"),
        "Root must NEVER observe OverlayHost (R3 root invalidation anti-pattern)"
    );
    assert!(
        !root_src.contains("window.refresh()"),
        "Root / OverlayHost must NEVER call window.refresh()"
    );

    let store_src = fs::read_to_string(root.join("crates/anthos-ui/src/toast/store.rs"))
        .expect("crates/anthos-ui/src/toast/store.rs");
    assert!(
        store_src.contains("fn notify_hosts(") && store_src.contains("Self::notify_hosts(cx);"),
        "ToastStore must invalidate live ToastHostView entities via notify_hosts(cx) (R1 isolation)"
    );
}

fn collect_rs_recursive(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_rs_recursive(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

#[test]
fn no_hardcoded_radii_or_uncalibrated_shadows_in_anthos_ui() {
    let root = workspace_root();
    let ui_src = root.join("crates/anthos-ui/src");
    let mut files = Vec::new();
    collect_rs_recursive(&ui_src, &mut files);
    files.sort();

    let forbidden = [
        ".rounded_full(",
        ".rounded_xs(",
        ".rounded_sm(",
        ".rounded_md(",
        ".rounded_lg(",
        ".rounded_xl(",
        ".rounded_2xl(",
        ".rounded_3xl(",
        ".shadow_2xs(",
        ".shadow_xs(",
        ".shadow_sm(",
        ".shadow_md(",
        ".shadow_lg(",
        ".shadow_xl(",
        ".shadow_2xl(",
    ];

    let mut violations = Vec::new();
    for path in files {
        let rel = path
            .strip_prefix(&root)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        let raw = fs::read_to_string(&path).expect("read anthos-ui source");
        for (idx, line) in raw.lines().enumerate() {
            let trimmed = line.trim();
            if trimmed.starts_with("//") {
                continue;
            }
            let code = trimmed.split("//").next().unwrap_or(trimmed);
            for pat in forbidden {
                if code.contains(pat) {
                    violations.push(format!("{rel}:{}: `{pat}` in `{}`", idx + 1, trimmed));
                }
            }
        }
    }

    assert!(
        violations.is_empty(),
        "anthos-ui must use theme.radius_*() / theme.radius_half() and calibrated .elevation_*() shadows:\n{}",
        violations.join("\n")
    );
}
