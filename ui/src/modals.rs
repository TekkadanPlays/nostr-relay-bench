use anthos_kit::prelude_strict::*;
use anthos_kit::DescriptionList;

use crate::model::{ChangesFile, RunData, WeightClass};

pub fn render_methodology_modal(
    open: bool,
    run: Option<&RunData>,
    changes: &ChangesFile,
    compact: bool,
    on_open_change: impl Fn(bool, &mut Window, &mut App) + 'static,
    on_select_relay: impl Fn(String, &mut Window, &mut App) + 'static + Clone,
) -> AnyElement {
    let load_cpus = run
        .and_then(|r| r.settings.get("load_cpus"))
        .and_then(|v| v.as_str())
        .unwrap_or("isolated")
        .to_owned();
    let relay_cpus = run
        .and_then(|r| r.settings.get("relay_cpus"))
        .and_then(|v| v.as_str())
        .unwrap_or("isolated")
        .to_owned();
    let run_date = run.map(|r| r.date.clone()).unwrap_or_else(|| "—".to_owned());

    let harness_dl = DescriptionList::horizontal()
        .columns(if compact { 1 } else { 2 })
        .with_control_size(ControlSize::Sm)
        .item("Harness Engine", "nostr-bench-rs (single-process clean-room Rust)", 1)
        .item("Run Date", run_date, 1)
        .item("CPU Pinning", format!("Load {load_cpus} / Relay {relay_cpus}"), 1)
        .item("Scale Curve", "10k -> 50k -> 200k (Full: 50k -> 250k -> 1M)", 1)
        .item(
            "Dataset Mix",
            "80% public notes/reactions/threads/articles + 20% NIP-17 kind 1059 gift wraps",
            if compact { 1 } else { 2 },
        );

    let mut classes_dl = DescriptionList::horizontal()
        .columns(1)
        .with_control_size(ControlSize::Sm);
    for wc in WeightClass::ALL {
        classes_dl = classes_dl.item(wc.label(), wc.gate_description(), 1);
    }

    let rules = [
        (
            "Field Median = 100 & Anti-Survivorship Floor",
            "Every workload sets Field Median = 100 across passing relays in the same run. Relays that ingest events but fail/timeout/refuse or answer wrong receive a 0.5x slowest passing floor penalty.",
        ),
        (
            "Forged Duplicate Gate vs. OK Signature Verification",
            "forged_dup audits open live subscriptions + REQ storage for corrupted-sig duplicates. Per NIP-01, replying OK true 'duplicate:' while discarding forged payloads passes integrity; correctness separately rewards validating sigs prior to OK true (validates_dup_sig).",
        ),
        (
            "SIGKILL Crash Recovery Probe",
            "Sends 32 sequential W=1 writes, awaits 32 OK true ACKs, issues SIGKILL, restarts the existing container with warm HTTP health polling, and verifies 32/32 REQ survival (catches lost buffered writes after OK).",
        ),
    ];

    let mut notes_col = VStack::new().gap(Space::Sm);
    for (title, body) in rules {
        notes_col = notes_col.child(
            Surface::muted()
                .padding(Space::Sm)
                .gap(Space::Xxs)
                .child(Text::label(title))
                .child(Text::caption(body).muted()),
        );
    }

    let mut diffs_col = VStack::new().gap(Space::Xs);
    if changes.runs.is_empty() {
        diffs_col = diffs_col.child(Text::caption("No run-over-run changelog entries recorded.").muted());
    } else {
        for crun in changes.runs.iter().rev().take(2) {
            let hdr = match &crun.prev {
                Some(p) => format!("{} vs {} ({} relays)", crun.date, p, crun.relays),
                None => format!("Baseline {} ({} relays)", crun.date, crun.relays),
            };
            diffs_col = diffs_col.child(Text::label(hdr));
            for (idx, item) in crun.items.iter().take(12).enumerate() {
                let rid = item.relay.clone();
                let cb = on_select_relay.clone();
                let bvar = match item.good {
                    Some(true) => BadgeVariant::Success,
                    Some(false) => BadgeVariant::Destructive,
                    None => BadgeVariant::Outline,
                };
                diffs_col = diffs_col.child(
                    Pressable::new(SharedString::from(format!("mth-diff-{}-{idx}", crun.date)))
                        .padding(Space::Xs)
                        .on_click(move |_, w, cx| cb(rid.clone(), w, cx))
                        .child(
                            HStack::new()
                                .fill_width(true)
                                .align(StackAlign::Center)
                                .gap(Space::Xs)
                                .child(Badge::new(item.kind.clone()).variant(bvar).size(ControlSize::Xs))
                                .child(Text::caption(item.text.clone()).flex_1().min_w_0()),
                        ),
                );
            }
        }
    }

    ModalShell::new("bench-method-modal")
        .open(open)
        .width(px(if compact { 360.0 } else { 780.0 }))
        .max_body_height(px(560.0))
        .title("Benchmark Methodology & Run Log")
        .description("Harness configuration, cumulative qualification gates, scoring math, and recent diffs.")
        .on_open_change(on_open_change)
        .child(
            VStack::new()
                .gap(Space::Md)
                .child(harness_dl)
                .child(Separator::horizontal())
                .child(Text::label("Cumulative Weight Classes"))
                .child(classes_dl)
                .child(Separator::horizontal())
                .child(notes_col)
                .child(Separator::horizontal())
                .child(Text::label("Recent Run Changelog (click item to inspect relay)"))
                .child(diffs_col),
        )
        .into_any_element()
}
