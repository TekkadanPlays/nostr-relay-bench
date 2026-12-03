use crate::crypto::{blossom_auth_header, corrupt_sig_line, sign_nip42_auth, SignedEvent, Signer};
use crate::dataset::{
    Dataset, FilterSpec, Manifest, GIFT_WRAP_KIND, SEARCH_PAIRS, SEARCH_SINGLE, TWO_DAYS, WORDS,
};
use crate::negentropy::{NegClient, NegItem};
use crate::rng::Rng;
use crate::ws::{authenticate_nip42, now_unix, resolve_target, WsConn};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet, VecDeque};
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::net::SocketAddr;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Debug)]
pub struct RunReport {
    pub label: String,
    pub stage: String,
    pub command: String,
    pub workload: String,
    pub conns: usize,
    pub ops: u64,
    pub duration_s: f64,
    pub ops_per_s: f64,
    pub server_ops_per_s: Option<f64>,
    pub lat_us: Vec<f64>,
    pub errors: u64,
    pub mismatches: u64,
    pub supported: bool,
    pub ok: bool,
    pub detail: serde_json::Map<String, Value>,
}

impl RunReport {
    fn new(label: &str, stage: &str, command: &str, workload: &str, conns: usize) -> Self {
        Self {
            label: label.to_owned(),
            stage: stage.to_owned(),
            command: command.to_owned(),
            workload: workload.to_owned(),
            conns,
            ops: 0,
            duration_s: 0.0,
            ops_per_s: 0.0,
            server_ops_per_s: None,
            lat_us: Vec::new(),
            errors: 0,
            mismatches: 0,
            supported: true,
            ok: true,
            detail: serde_json::Map::new(),
        }
    }

    fn unsupported(label: &str, stage: &str, command: &str, workload: &str, reason: &str) -> Self {
        let mut r = Self::new(label, stage, command, workload, 1);
        r.supported = false;
        r.ok = false;
        r.detail.insert("reason".into(), Value::String(reason.to_owned()));
        r
    }

    fn write_jsonl(&self, out_path: &Path) -> Result<(), String> {
        let mut sorted = self.lat_us.clone();
        sorted.sort_by(|a, b| a.total_cmp(b));
        let pct = |q: f64| -> Option<f64> {
            if sorted.is_empty() {
                None
            } else {
                let idx = ((sorted.len() - 1) as f64 * q).round() as usize;
                Some(sorted[idx.min(sorted.len() - 1)])
            }
        };
        let lat_obj = if sorted.is_empty() {
            serde_json::json!({"count": 0})
        } else {
            serde_json::json!({
                "count": sorted.len(),
                "p50": pct(0.50),
                "p90": pct(0.90),
                "p99": pct(0.99),
                "max": sorted.last().copied(),
            })
        };
        let mut detail = self.detail.clone();
        if let Some(sv) = self.server_ops_per_s {
            detail.insert("server_ops_per_s".into(), serde_json::json!(sv));
        }
        let row = serde_json::json!({
            "label": self.label,
            "stage": self.stage,
            "command": self.command,
            "workload": self.workload,
            "conns": self.conns,
            "ops": self.ops,
            "duration_s": self.duration_s,
            "ops_per_s": self.ops_per_s,
            "lat_us": lat_obj,
            "errors": self.errors,
            "mismatches": self.mismatches,
            "supported": self.supported,
            "ok": self.ok,
            "detail": detail,
        });
        let mut f = OpenOptions::new()
            .create(true)
            .append(true)
            .open(out_path)
            .map_err(|e| format!("{}: {e}", out_path.display()))?;
        writeln!(f, "{}", serde_json::to_string(&row).unwrap()).map_err(|e| e.to_string())
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum LoadMode {
    Normal,
    BurstAck,
    Duplicates,
    ForgedDup,
}

pub async fn run_load(
    label: &str,
    stage: &str,
    workload: &str,
    addr: SocketAddr,
    url: &str,
    lines: Arc<Vec<String>>,
    conns: usize,
    window: usize,
    mode: LoadMode,
    max_secs: u64,
) -> RunReport {
    let total = lines.len();
    let mut rep = RunReport::new(label, stage, "load", workload, conns);
    if total == 0 {
        rep.ok = false;
        return rep;
    }

    let next_idx = Arc::new(AtomicUsize::new(0));
    let ok_true = Arc::new(AtomicU64::new(0));
    let ok_benign = Arc::new(AtomicU64::new(0));
    let ok_refused = Arc::new(AtomicU64::new(0));
    let unacked = Arc::new(AtomicU64::new(0));
    let accepted_forged = Arc::new(AtomicU64::new(0));
    let abort = Arc::new(AtomicBool::new(false));
    let timed_out = Arc::new(AtomicBool::new(false));
    let lats = Arc::new(Mutex::new(Vec::with_capacity(total.min(50_000))));

    let t0 = Instant::now();
    let deadline = t0 + Duration::from_secs(max_secs.max(5));
    let workers = conns.min(total).max(1);

    let mut handles = Vec::with_capacity(workers);
    for _ in 0..workers {
        let lines = lines.clone();
        let next_idx = next_idx.clone();
        let ok_true = ok_true.clone();
        let ok_benign = ok_benign.clone();
        let ok_refused = ok_refused.clone();
        let unacked = unacked.clone();
        let accepted_forged = accepted_forged.clone();
        let abort = abort.clone();
        let timed_out = timed_out.clone();
        let lats = lats.clone();
        let url_s = url.to_owned();

        handles.push(tokio::spawn(async move {
            let mut conn = match WsConn::connect(addr, &url_s, None).await {
                Ok(c) => c,
                Err(_) => {
                    return;
                }
            };
            let mut local_lats = Vec::with_capacity(1024);

            loop {
                if abort.load(Relaxed) || Instant::now() >= deadline {
                    if Instant::now() >= deadline {
                        timed_out.store(true, Relaxed);
                    }
                    break;
                }
                let start = next_idx.fetch_add(window, Relaxed);
                if start >= lines.len() {
                    break;
                }
                let end = (start + window).min(lines.len());
                let mut sent: VecDeque<Instant> = VecDeque::with_capacity(end - start);

                if mode == LoadMode::BurstAck {
                    for i in start..end {
                        let line = &lines[i];
                        sent.push_back(Instant::now());
                        if conn.send_text(&format!("[\"EVENT\",{line}]")).await.is_err() {
                            unacked.fetch_add(sent.len() as u64, Relaxed);
                            return;
                        }
                    }
                    while let Some(t_send) = sent.pop_front() {
                        match conn.recv_text(Duration::from_secs(10)).await {
                            Ok(txt) => {
                                if let Some(acc) = parse_ok_msg(&txt) {
                                    local_lats.push(t_send.elapsed().as_micros() as f64);
                                    record_ack(
                                        acc,
                                        mode,
                                        &ok_true,
                                        &ok_benign,
                                        &ok_refused,
                                        &accepted_forged,
                                    );
                                } else {
                                    sent.push_front(t_send);
                                }
                            }
                            Err(_) => {
                                unacked.fetch_add((sent.len() + 1) as u64, Relaxed);
                                return;
                            }
                        }
                    }
                } else {
                    for i in start..end {
                        if Instant::now() >= deadline {
                            timed_out.store(true, Relaxed);
                            break;
                        }
                        let send_line: std::borrow::Cow<str> = if mode == LoadMode::ForgedDup {
                            std::borrow::Cow::Owned(corrupt_sig_line(&lines[i]))
                        } else {
                            std::borrow::Cow::Borrowed(&lines[i])
                        };
                        sent.push_back(Instant::now());
                        if conn
                            .send_text(&format!("[\"EVENT\",{send_line}]"))
                            .await
                            .is_err()
                        {
                            unacked.fetch_add(sent.len() as u64, Relaxed);
                            return;
                        }
                        // Drain non-blocking when full window or at batch end.
                        while sent.len() >= window || i + 1 == end {
                            let Some(t_send) = sent.pop_front() else { break };
                            match conn.recv_text(Duration::from_secs(10)).await {
                                Ok(txt) => {
                                    if let Some(acc) = parse_ok_msg(&txt) {
                                        local_lats.push(t_send.elapsed().as_micros() as f64);
                                        record_ack(
                                            acc,
                                            mode,
                                            &ok_true,
                                            &ok_benign,
                                            &ok_refused,
                                            &accepted_forged,
                                        );
                                        let ref_cnt = ok_refused.load(Relaxed);
                                        let true_cnt = ok_true.load(Relaxed);
                                        if mode == LoadMode::Normal && ref_cnt >= 256 && true_cnt == 0
                                        {
                                            abort.store(true, Relaxed);
                                            break;
                                        }
                                    } else {
                                        sent.push_front(t_send);
                                    }
                                }
                                Err(_) => {
                                    unacked.fetch_add((sent.len() + 1) as u64, Relaxed);
                                    return;
                                }
                            }
                        }
                    }
                }
            }
            if !local_lats.is_empty() {
                let mut g = lats.lock().unwrap();
                if g.len() < 100_000 {
                    g.extend(local_lats);
                }
            }
        }));
    }

    for h in handles {
        let _ = h.await;
    }

    let dt = t0.elapsed().as_secs_f64().max(1e-6);
    let ot = ok_true.load(Relaxed);
    let ob = ok_benign.load(Relaxed);
    let or = ok_refused.load(Relaxed);
    let ua = unacked.load(Relaxed);
    let af = accepted_forged.load(Relaxed);
    let acked = ot + ob + or;
    let sent_n = next_idx.load(Relaxed).min(total) as u64;

    rep.ops = if mode == LoadMode::ForgedDup { acked } else { ot + ob };
    rep.duration_s = dt;
    rep.ops_per_s = (acked as f64) / dt;
    rep.lat_us = std::mem::take(&mut *lats.lock().unwrap());
    let tout = timed_out.load(Relaxed);

    rep.detail.insert("sent".into(), serde_json::json!(sent_n));
    rep.detail.insert("acked".into(), serde_json::json!(acked));
    rep.detail.insert("ok_true".into(), serde_json::json!(ot));
    rep.detail.insert("ok_false_benign".into(), serde_json::json!(ob));
    rep.detail.insert("ok_false_refused".into(), serde_json::json!(or));
    rep.detail.insert("unacked".into(), serde_json::json!(ua));
    rep.detail.insert("accepted_forged".into(), serde_json::json!(af));
    if tout {
        rep.detail.insert("timeout".into(), serde_json::json!(true));
    }

    if mode == LoadMode::ForgedDup {
        rep.errors = or + ua;
        rep.ok = !tout && ua == 0 && acked > 0 && or <= (sent_n / 100).max(1);
    } else if mode == LoadMode::Duplicates {
        rep.errors = or + ua;
        rep.ok = !tout && acked > 0 && or <= (sent_n / 100).max(1) && ua == 0;
    } else {
        rep.errors = or + ua;
        rep.ok = !tout && !abort.load(Relaxed) && ot > 0 && or <= (sent_n / 100).max(1) && ua == 0;
    }
    rep
}

pub fn extract_forged_targets(lines: &[String]) -> (Vec<(String, String)>, Vec<[u8; 32]>) {
    let mut pairs = Vec::with_capacity(lines.len());
    let mut ids = Vec::with_capacity(lines.len());
    for line in lines {
        if let Ok(v) = serde_json::from_str::<Value>(line) {
            if let (Some(id_hex), Some(sig_hex)) = (
                v.get("id").and_then(Value::as_str),
                v.get("sig").and_then(Value::as_str),
            ) {
                let mut raw = [0u8; 32];
                if id_hex.len() == 64 && hex::decode_to_slice(id_hex, &mut raw).is_ok() {
                    pairs.push((id_hex.to_owned(), sig_hex.to_owned()));
                    ids.push(raw);
                }
            }
        }
    }
    (pairs, ids)
}

pub fn evaluate_forged_stored_sigs(
    expected: &[(String, String)],
    returned: &HashMap<String, String>,
) -> (u64, u64) {
    let mut corrupted = 0u64;
    let mut missing = 0u64;
    for (id_hex, orig_sig) in expected {
        match returned.get(id_hex) {
            Some(sig) if sig != orig_sig => corrupted += 1,
            None => missing += 1,
            _ => {}
        }
    }
    (corrupted, missing)
}

/// NIP-01 compliant `forged_dup` probe:
/// Holds a live subscription open across forged-signature duplicate resends and
/// verifies stored event signatures via `REQ` afterward, rather than grading on `OK true/false`.
pub async fn run_forged_dup(
    label: &str,
    stage: &str,
    addr: SocketAddr,
    url: &str,
    lines: Arc<Vec<String>>,
    conns: usize,
    max_secs: u64,
) -> RunReport {
    let (all_targets, target_ids) = extract_forged_targets(&lines);
    let mut present_before: HashSet<String> = HashSet::with_capacity(all_targets.len());
    let mut watch_conn = match WsConn::connect(addr, url, None).await {
        Ok(mut c) if !target_ids.is_empty() => {
            let f = FilterSpec {
                ids: target_ids.clone(),
                ..Default::default()
            };
            let req = format!("[\"REQ\",\"forged-watch\",{}]", f.to_json());
            if c.send_text(&req).await.is_ok() {
                let deadline = Instant::now() + Duration::from_secs(5);
                while Instant::now() < deadline {
                    let rem = deadline.saturating_duration_since(Instant::now());
                    match c.recv_text(rem).await {
                        Ok(txt) => {
                            if let Ok(v) = serde_json::from_str::<Value>(&txt) {
                                if let Some(arr) = v.as_array() {
                                    let kind = arr.first().and_then(Value::as_str);
                                    let sub = arr.get(1).and_then(Value::as_str);
                                    if kind == Some("EVENT") && sub == Some("forged-watch") {
                                        if let Some(id) = arr.get(2).and_then(|ev| ev.get("id")).and_then(Value::as_str) {
                                            present_before.insert(id.to_owned());
                                        }
                                    } else if matches!(kind, Some("EOSE") | Some("CLOSED"))
                                        && sub == Some("forged-watch")
                                    {
                                        break;
                                    }
                                }
                            }
                        }
                        Err(_) => break,
                    }
                }
                Some(c)
            } else {
                None
            }
        }
        _ => None,
    };
    let targets: Vec<(String, String)> = if present_before.is_empty() {
        all_targets
    } else {
        all_targets
            .into_iter()
            .filter(|(id, _)| present_before.contains(id))
            .collect()
    };

    let mut rep = run_load(
        label,
        stage,
        "forged_dup",
        addr,
        url,
        lines,
        conns,
        1,
        LoadMode::ForgedDup,
        max_secs,
    )
    .await;

    let mut forged_live_leaked = 0u64;
    if let Some(ref mut c) = watch_conn {
        let drain_end = Instant::now() + Duration::from_millis(250);
        while Instant::now() < drain_end {
            match c.recv_text(Duration::from_millis(120)).await {
                Ok(txt) => {
                    if let Ok(v) = serde_json::from_str::<Value>(&txt) {
                        if let Some(arr) = v.as_array() {
                            if arr.first().and_then(Value::as_str) == Some("EVENT")
                                && arr.get(1).and_then(Value::as_str) == Some("forged-watch")
                            {
                                forged_live_leaked += 1;
                            }
                        }
                    }
                }
                Err(_) => break,
            }
        }
        let _ = c.send_text("[\"CLOSE\",\"forged-watch\"]").await;
    }

    let acked = rep.detail.get("acked").and_then(Value::as_u64).unwrap_or(0);
    let ok_true = rep.detail.get("ok_true").and_then(Value::as_u64).unwrap_or(0);
    let refused = rep
        .detail
        .get("ok_false_refused")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let sent_n = rep.detail.get("sent").and_then(Value::as_u64).unwrap_or(0);
    let ua = rep.detail.get("unacked").and_then(Value::as_u64).unwrap_or(0);

    let mut corrupted_stored = 0u64;
    let mut missing_after_forged = 0u64;
    let mut verify_failed = false;

    if acked > 0 && refused <= (sent_n / 100).max(1) && !targets.is_empty() {
        match WsConn::connect(addr, url, None).await {
            Ok(mut c) => {
                let f = FilterSpec {
                    ids: target_ids.clone(),
                    limit: Some(target_ids.len()),
                    ..Default::default()
                };
                let req = format!("[\"REQ\",\"forged-check\",{}]", f.to_json());
                if c.send_text(&req).await.is_ok() {
                    let mut returned = HashMap::with_capacity(targets.len());
                    let deadline = Instant::now() + Duration::from_secs(5);
                    while Instant::now() < deadline {
                        let rem = deadline.saturating_duration_since(Instant::now());
                        match c.recv_text(rem).await {
                            Ok(txt) => {
                                if let Ok(v) = serde_json::from_str::<Value>(&txt) {
                                    if let Some(arr) = v.as_array() {
                                        let kind = arr.first().and_then(Value::as_str);
                                        let sub = arr.get(1).and_then(Value::as_str);
                                        if kind == Some("EVENT") && sub == Some("forged-check") {
                                            if let Some(ev) = arr.get(2) {
                                                if let (Some(id), Some(sig)) = (
                                                    ev.get("id").and_then(Value::as_str),
                                                    ev.get("sig").and_then(Value::as_str),
                                                ) {
                                                    returned.insert(id.to_owned(), sig.to_owned());
                                                }
                                            }
                                        } else if kind == Some("EOSE") && sub == Some("forged-check") {
                                            break;
                                        } else if kind == Some("CLOSED") && sub == Some("forged-check") {
                                            verify_failed = true;
                                            break;
                                        }
                                    }
                                }
                            }
                            Err(_) => {
                                verify_failed = true;
                                break;
                            }
                        }
                    }
                    let _ = c.send_text("[\"CLOSE\",\"forged-check\"]").await;
                    if !verify_failed {
                        (corrupted_stored, missing_after_forged) =
                            evaluate_forged_stored_sigs(&targets, &returned);
                    }
                } else {
                    verify_failed = true;
                }
            }
            Err(_) => verify_failed = true,
        }
    }

    let accepted_forged = corrupted_stored + forged_live_leaked;
    rep.detail.insert("accepted_forged".into(), serde_json::json!(accepted_forged));
    rep.detail.insert("corrupted_stored".into(), serde_json::json!(corrupted_stored));
    rep.detail.insert("forged_live_leaked".into(), serde_json::json!(forged_live_leaked));
    rep.detail.insert("missing_after_forged".into(), serde_json::json!(missing_after_forged));
    rep.detail.insert("unverified_dup_ok_true".into(), serde_json::json!(ok_true));
    if verify_failed {
        rep.detail.insert("verify_failed".into(), serde_json::json!(true));
    }
    rep.errors = accepted_forged + missing_after_forged + ua + if verify_failed { 1 } else { 0 };
    rep.ok = acked > 0
        && !verify_failed
        && accepted_forged == 0
        && missing_after_forged == 0
        && ua == 0
        && refused <= (sent_n / 100).max(1);
    rep
}

enum OkOutcome {
    True,
    BenignFalse,
    Refused,
}

fn parse_ok_msg(txt: &str) -> Option<OkOutcome> {
    let v: Value = serde_json::from_str(txt).ok()?;
    let arr = v.as_array()?;
    if arr.first()?.as_str()? != "OK" {
        return None;
    }
    let acc = arr.get(2)?.as_bool()?;
    if acc {
        return Some(OkOutcome::True);
    }
    let msg = arr.get(3).and_then(Value::as_str).unwrap_or("").to_lowercase();
    if msg.starts_with("duplicate") || msg.contains("duplicate") || msg.starts_with("replaced") {
        Some(OkOutcome::BenignFalse)
    } else {
        Some(OkOutcome::Refused)
    }
}

fn record_ack(
    out: OkOutcome,
    mode: LoadMode,
    ok_true: &AtomicU64,
    ok_benign: &AtomicU64,
    ok_refused: &AtomicU64,
    _accepted_forged: &AtomicU64,
) {
    match (mode, out) {
        (LoadMode::ForgedDup, OkOutcome::True) => {
            ok_true.fetch_add(1, Relaxed);
        }
        (LoadMode::ForgedDup, OkOutcome::BenignFalse) => {
            ok_benign.fetch_add(1, Relaxed);
        }
        (LoadMode::ForgedDup, OkOutcome::Refused) => {
            // Relays reject bad Schnorr signatures with OK false ("error: bad sig", etc.) — treat as benign unless auth/blocked.
            ok_benign.fetch_add(1, Relaxed);
        }
        (_, OkOutcome::True) => {
            ok_true.fetch_add(1, Relaxed);
        }
        (_, OkOutcome::BenignFalse) => {
            ok_benign.fetch_add(1, Relaxed);
        }
        (_, OkOutcome::Refused) => {
            ok_refused.fetch_add(1, Relaxed);
        }
    }
}

// --- Query Execution Engine ---------------------------------------------------------------

#[derive(Clone)]
pub enum StepKind {
    Req {
        filter_json: String,
        expected_ids: Vec<[u8; 32]>,
        search_needle: Option<String>,
        search_has_hits: bool,
        allow_prefix_limit: bool,
    },
    Count {
        filter_json: String,
        expected: usize,
    },
}

#[derive(Clone)]
pub struct QueryOp {
    pub steps: Vec<StepKind>,
    pub mailbox: Option<[u8; 32]>,
}

pub async fn run_query_workload(
    label: &str,
    stage: &str,
    workload: &str,
    addr: SocketAddr,
    url: &str,
    ops_pool: Vec<QueryOp>,
    conns: usize,
    max_queries: u64,
    max_secs: u64,
    auth_keys: Option<&HashMap<[u8; 32], Signer>>,
    warmup_n: u64,
) -> RunReport {
    let mut rep = RunReport::new(label, stage, "query", workload, conns);
    if ops_pool.is_empty() {
        rep.detail.insert("reason".into(), serde_json::json!("empty pool"));
        rep.ok = false;
        rep.supported = false;
        return rep;
    }

    let pool = Arc::new(ops_pool);
    let workers = conns.min(max_queries as usize).max(1);

    // Optional NIP-42 pre-authenticated mailbox connections.
    let mb_conns: Option<Arc<Mutex<HashMap<[u8; 32], WsConn>>>> = if pool.iter().any(|o| o.mailbox.is_some()) {
        if let Some(keys) = auth_keys {
            let m = Arc::new(Mutex::new(HashMap::new()));
            let accepted = Arc::new(AtomicU64::new(0));
            let unasked = Arc::new(AtomicU64::new(0));
            let refused = Arc::new(AtomicU64::new(0));
            let mut want: Vec<[u8; 32]> = Vec::new();
            let mut seen = HashSet::new();
            for op in pool.iter() {
                if let Some(pk) = op.mailbox {
                    if seen.insert(pk) {
                        want.push(pk);
                    }
                }
            }
            let mut ohs = Vec::new();
            for w in 0..workers {
                let mine: Vec<[u8; 32]> = want.iter().skip(w).step_by(workers).copied().collect();
                let keys = keys.clone();
                let m = m.clone();
                let accepted = accepted.clone();
                let unasked = unasked.clone();
                let refused = refused.clone();
                let url_s = url.to_owned();
                ohs.push(tokio::spawn(async move {
                    for pk in mine {
                        if let Ok(mut c) = WsConn::connect(addr, &url_s, None).await {
                            if let Some(signer) = keys.get(&pk) {
                                match authenticate_nip42(&mut c, signer, &url_s, Duration::from_secs(5)).await {
                                    Ok(true) => { accepted.fetch_add(1, Relaxed); }
                                    Ok(false) => { unasked.fetch_add(1, Relaxed); }
                                    Err(_) => { refused.fetch_add(1, Relaxed); }
                                }
                            }
                            m.lock().unwrap().insert(pk, c);
                        }
                    }
                }));
            }
            for h in ohs {
                let _ = h.await;
            }
            rep.detail.insert("auth_accepted".into(), serde_json::json!(accepted.load(Relaxed)));
            rep.detail.insert("auth_unasked".into(), serde_json::json!(unasked.load(Relaxed)));
            rep.detail.insert("auth_refused".into(), serde_json::json!(refused.load(Relaxed)));
            Some(m)
        } else {
            None
        }
    } else {
        None
    };

    if warmup_n > 0 {
        let (_, _, _, _, _) = run_query_phase(
            addr,
            url,
            &pool,
            workers,
            warmup_n,
            Duration::from_secs(3),
            mb_conns.as_ref(),
        )
        .await;
    }

    let (lats, server_ns, mismatches, errors, unsupported_msg) = run_query_phase(
        addr,
        url,
        &pool,
        workers,
        max_queries,
        Duration::from_secs(max_secs.max(3)),
        mb_conns.as_ref(),
    )
    .await;

    let count = lats.len() as u64;
    rep.ops = count;
    rep.lat_us = lats;
    rep.mismatches = mismatches;
    rep.errors = errors;
    let total_server_s = (server_ns as f64) / 1e9;
    let wall_est = total_server_s / (workers as f64);
    rep.duration_s = wall_est.max(0.001);
    rep.ops_per_s = if wall_est > 0.0 { count as f64 / wall_est } else { 0.0 };
    rep.server_ops_per_s = if server_ns > 0 {
        Some((count as f64 * workers as f64) / total_server_s)
    } else {
        None
    };
    if let Some(why) = unsupported_msg {
        rep.supported = false;
        rep.ok = false;
        rep.detail.insert("reason".into(), Value::String(why));
    } else {
        rep.ok = count > 0 && mismatches == 0 && errors == 0;
    }
    rep
}

async fn run_query_phase(
    addr: SocketAddr,
    url: &str,
    pool: &Arc<Vec<QueryOp>>,
    workers: usize,
    max_ops: u64,
    max_dur: Duration,
    mb_conns: Option<&Arc<Mutex<HashMap<[u8; 32], WsConn>>>>,
) -> (Vec<f64>, u128, u64, u64, Option<String>) {
    let claimed = Arc::new(AtomicU64::new(0));
    let completed = Arc::new(AtomicU64::new(0));
    let mismatches = Arc::new(AtomicU64::new(0));
    let errors = Arc::new(AtomicU64::new(0));
    let unsupported: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
    let start_clock = Instant::now();
    let deadline = start_clock + max_dur;

    let mut handles = Vec::with_capacity(workers);
    for w in 0..workers {
        let pool = pool.clone();
        let claimed = claimed.clone();
        let completed = completed.clone();
        let mismatches = mismatches.clone();
        let errors = errors.clone();
        let unsupported = unsupported.clone();
        let mb_conns = mb_conns.cloned();
        let url_s = url.to_owned();

        handles.push(tokio::spawn(async move {
            let own: Vec<usize> = if mb_conns.is_some() {
                (w..pool.len()).step_by(workers).collect()
            } else {
                Vec::new()
            };
            if mb_conns.is_some() && own.is_empty() {
                return (Vec::new(), 0u128);
            }
            let mut plain_conn: Option<WsConn> = None;
            let mut local_lats = Vec::with_capacity(64);
            let mut local_ns = 0u128;
            let mut seq = 0u64;
            let mut fails = 0u32;

            loop {
                if Instant::now() >= deadline && completed.load(Relaxed) >= 16 {
                    break;
                }
                let n = claimed.fetch_add(1, Relaxed);
                if n >= max_ops {
                    break;
                }
                let op = if own.is_empty() {
                    let mut rng = Rng::for_item(0x55AA, n, w as u64 + 1);
                    &pool[rng.below(pool.len() as u64) as usize]
                } else {
                    let mut rng = Rng::for_item(0x55AA, n, w as u64 + 1);
                    &pool[own[rng.below(own.len() as u64) as usize]]
                };

                let mut held: Option<([u8; 32], WsConn)> = if let (Some(pk), Some(mb)) = (op.mailbox, &mb_conns) {
                    let existing = mb.lock().unwrap().remove(&pk);
                    match existing {
                        Some(c) => Some((pk, c)),
                        None => match WsConn::connect(addr, &url_s, None).await {
                            Ok(c) => Some((pk, c)),
                            Err(_) => {
                                errors.fetch_add(1, Relaxed);
                                fails += 1;
                                if fails >= 4 { break; }
                                continue;
                            }
                        }
                    }
                } else {
                    None
                };

                for step in &op.steps {
                    if held.is_none() && plain_conn.is_none() {
                        match WsConn::connect(addr, &url_s, None).await {
                            Ok(c) => plain_conn = Some(c),
                            Err(_) => {
                                errors.fetch_add(1, Relaxed);
                                fails += 1;
                                break;
                            }
                        }
                    }
                    let c = match held.as_mut() {
                        Some((_, c)) => c,
                        None => plain_conn.as_mut().unwrap(),
                    };
                    seq += 1;
                    let sub = format!("q{w}-{seq}");
                    match exec_step(c, &sub, step).await {
                        Ok((dt, mis, unsup)) => {
                            fails = 0;
                            if let Some(reason) = unsup {
                                *unsupported.lock().unwrap() = Some(reason);
                                break;
                            }
                            mismatches.fetch_add(mis, Relaxed);
                            completed.fetch_add(1, Relaxed);
                            local_ns += dt.as_nanos();
                            local_lats.push(dt.as_micros() as f64);
                        }
                        Err(_) => {
                            errors.fetch_add(1, Relaxed);
                            if held.take().is_none() {
                                plain_conn = None;
                            }
                            fails += 1;
                            if fails >= 4 {
                                break;
                            }
                        }
                    }
                }
                if let (Some((pk, c)), Some(mb)) = (held.take(), &mb_conns) {
                    mb.lock().unwrap().insert(pk, c);
                }
                if fails >= 4 || unsupported.lock().unwrap().is_some() {
                    break;
                }
            }
            (local_lats, local_ns)
        }));
    }

    let mut all_lats = Vec::new();
    let mut total_ns = 0u128;
    for h in handles {
        if let Ok((ls, ns)) = h.await {
            all_lats.extend(ls);
            total_ns += ns;
        }
    }
    let unsup = unsupported.lock().unwrap().clone();
    (all_lats, total_ns, mismatches.load(Relaxed), errors.load(Relaxed), unsup)
}

async fn exec_step(
    conn: &mut WsConn,
    sub: &str,
    step: &StepKind,
) -> Result<(Duration, u64, Option<String>), String> {
    match step {
        StepKind::Req {
            filter_json,
            expected_ids,
            search_needle,
            search_has_hits,
            allow_prefix_limit,
        } => {
            let msg = format!("[\"REQ\",\"{sub}\",{filter_json}]");
            let t0 = Instant::now();
            conn.send_text(&msg).await?;
            let mut got_ids: Vec<[u8; 32]> = Vec::new();
            let mut search_bad = false;
            loop {
                let txt = conn
                    .recv_text(Duration::from_secs(10))
                    .await
                    .map_err(|e| e.to_string())?;
                let v: Value = match serde_json::from_str(&txt) {
                    Ok(v) => v,
                    Err(_) => return Err("malformed json".into()),
                };
                let Some(arr) = v.as_array() else { continue };
                let Some(kind) = arr.first().and_then(Value::as_str) else { continue };
                match kind {
                    "EVENT" if arr.get(1).and_then(Value::as_str) == Some(sub) => {
                        let Some(ev) = arr.get(2) else { continue };
                        if let Some(id_hex) = ev.get("id").and_then(Value::as_str) {
                            if id_hex.len() == 64 {
                                let mut id = [0u8; 32];
                                if hex::decode_to_slice(id_hex, &mut id).is_ok() {
                                    got_ids.push(id);
                                }
                            }
                        }
                        if let Some(needle) = search_needle {
                            let content = ev.get("content").and_then(Value::as_str).unwrap_or("").to_lowercase();
                            let title_hit = ev
                                .get("tags")
                                .and_then(Value::as_array)
                                .map(|tags| {
                                    tags.iter().any(|t| {
                                        t.as_array()
                                            .and_then(|p| {
                                                if p.first().and_then(Value::as_str) == Some("title") {
                                                    p.get(1).and_then(Value::as_str)
                                                } else {
                                                    None
                                                }
                                            })
                                            .is_some_and(|s| s.to_lowercase().contains(needle))
                                    })
                                })
                                .unwrap_or(false);
                            if !content.contains(needle) && !title_hit {
                                search_bad = true;
                            }
                        }
                    }
                    "EOSE" if arr.get(1).and_then(Value::as_str) == Some(sub) => {
                        let dt = t0.elapsed();
                        let _ = conn.send_text(&format!("[\"CLOSE\",\"{sub}\"]")).await;
                        let mis = if search_needle.is_some() {
                            if search_bad || (*search_has_hits && got_ids.is_empty()) {
                                1
                            } else {
                                0
                            }
                        } else if *allow_prefix_limit {
                            if got_ids.is_empty() && !expected_ids.is_empty() {
                                1
                            } else {
                                let exp_set: HashSet<[u8; 32]> = expected_ids.iter().copied().collect();
                                if got_ids.iter().all(|id| exp_set.contains(id)) {
                                    0
                                } else {
                                    1
                                }
                            }
                        } else {
                            let got_set: HashSet<[u8; 32]> = got_ids.iter().copied().collect();
                            let exp_set: HashSet<[u8; 32]> = expected_ids.iter().copied().collect();
                            if got_set != exp_set || got_ids.len() != expected_ids.len() {
                                1
                            } else {
                                0
                            }
                        };
                        return Ok((dt, mis, None));
                    }
                    "CLOSED" if arr.get(1).and_then(Value::as_str) == Some(sub) => {
                        let why = arr.get(2).and_then(Value::as_str).unwrap_or("").to_lowercase();
                        if why.contains("unsupported") || why.contains("not implemented") {
                            return Ok((t0.elapsed(), 0, Some(why)));
                        }
                        return Err(format!("CLOSED: {why}"));
                    }
                    _ => {}
                }
            }
        }
        StepKind::Count {
            filter_json,
            expected,
        } => {
            let msg = format!("[\"COUNT\",\"{sub}\",{filter_json}]");
            let t0 = Instant::now();
            conn.send_text(&msg).await?;
            loop {
                let txt = conn
                    .recv_text(Duration::from_secs(10))
                    .await
                    .map_err(|e| e.to_string())?;
                let v: Value = serde_json::from_str(&txt).map_err(|_| "malformed".to_owned())?;
                let Some(arr) = v.as_array() else { continue };
                match arr.first().and_then(Value::as_str) {
                    Some("COUNT") if arr.get(1).and_then(Value::as_str) == Some(sub) => {
                        let dt = t0.elapsed();
                        let got = arr.get(2).and_then(|o| o.get("count")).and_then(Value::as_u64).unwrap_or(u64::MAX);
                        let mis = if got != *expected as u64 { 1 } else { 0 };
                        return Ok((dt, mis, None));
                    }
                    Some("CLOSED") if arr.get(1).and_then(Value::as_str) == Some(sub) => {
                        let why = arr.get(2).and_then(Value::as_str).unwrap_or("").to_lowercase();
                        if why.contains("unsupported") || why.contains("unknown") {
                            return Ok((t0.elapsed(), 0, Some(why)));
                        }
                        return Err(format!("COUNT CLOSED: {why}"));
                    }
                    Some("NOTICE") => {
                        let why = arr.get(1).and_then(Value::as_str).unwrap_or("").to_lowercase();
                        if why.contains("count") || why.contains("unsupported") || why.contains("unknown") {
                            return Ok((t0.elapsed(), 0, Some(why)));
                        }
                    }
                    _ => {}
                }
            }
        }
    }
}

// --- Public Query Pool Builders -----------------------------------------------------------

fn pick_mixed(list: &[[u8; 32]], rng: &mut Rng, n: usize) -> Vec<[u8; 32]> {
    if list.is_empty() {
        return Vec::new();
    }
    let hot = (n / 2).min(list.len());
    let mut out = Vec::with_capacity(n);
    out.extend_from_slice(&list[..hot]);
    for _ in hot..n {
        let idx = rng.below(list.len() as u64) as usize;
        out.push(list[idx]);
    }
    out
}

pub fn build_query_pool(ds: &Dataset, workload: &str, distinct: usize, seed: u64) -> Vec<QueryOp> {
    let mut rng = Rng::new(seed ^ workload.bytes().fold(0u64, |a, b| a.wrapping_mul(131).wrapping_add(b as u64)));
    let pub_filter = FilterSpec {
        kinds: vec![1, 7, 30023],
        ..Default::default()
    };
    let req_op = |filters: Vec<FilterSpec>, allow_prefix_limit: bool| -> QueryOp {
        let expected_ids = ds.expected(&filters);
        let filter_json = filters.iter().map(FilterSpec::to_json).collect::<Vec<_>>().join(",");
        QueryOp {
            steps: vec![StepKind::Req {
                filter_json,
                expected_ids,
                search_needle: None,
                search_has_hits: false,
                allow_prefix_limit,
            }],
            mailbox: None,
        }
    };

    let mut ops = Vec::new();
    match workload {
        "latest_1" => {
            ops.push(req_op(vec![FilterSpec { limit: Some(1), ..pub_filter.clone() }], false));
        }
        "latest_100" => {
            ops.push(req_op(vec![FilterSpec { limit: Some(100), ..pub_filter.clone() }], false));
        }
        "latest_500" => {
            ops.push(req_op(vec![FilterSpec { limit: Some(500), ..pub_filter.clone() }], false));
        }
        "home_feed" => {
            let max_authors = ds.top_authors.len().min(50);
            if max_authors > 0 {
                for _ in 0..distinct.min(64) {
                    let mut picked = HashSet::new();
                    let mut authors = Vec::with_capacity(50);
                    let cap = ds.top_authors.len();
                    for _ in 0..200 {
                        let a = ds.top_authors[rng.below(cap as u64) as usize];
                        if picked.insert(a) {
                            authors.push(a);
                            if authors.len() >= max_authors {
                                break;
                            }
                        }
                    }
                    if !authors.is_empty() {
                        ops.push(req_op(vec![FilterSpec { authors, limit: Some(100), ..pub_filter.clone() }], false));
                    }
                }
            }
        }
        "mentions" => {
            for pk in pick_mixed(&ds.public_mentions, &mut rng, distinct) {
                ops.push(req_op(vec![FilterSpec { kinds: vec![1, 7], p: vec![pk], limit: Some(100), ..Default::default() }], false));
            }
        }
        "thread" => {
            for root_id in pick_mixed(&ds.root_ids, &mut rng, distinct) {
                ops.push(req_op(vec![FilterSpec { kinds: vec![1, 7], e: vec![root_id], limit: Some(100), ..Default::default() }], false));
            }
        }
        "author" => {
            for pk in pick_mixed(&ds.top_authors, &mut rng, distinct) {
                ops.push(req_op(vec![FilterSpec { authors: vec![pk], limit: Some(100), ..Default::default() }], false));
            }
        }
        "kind" => {
            for &k in &[0u16, 1, 3, 7, 10002, 30023] {
                ops.push(req_op(vec![FilterSpec { kinds: vec![k], limit: Some(100), ..Default::default() }], false));
            }
        }
        "author_kind" => {
            for pk in pick_mixed(&ds.top_authors, &mut rng, distinct) {
                let k = [1u16, 7, 30023][rng.below(3) as usize];
                ops.push(req_op(vec![FilterSpec { authors: vec![pk], kinds: vec![k], limit: Some(100), ..Default::default() }], false));
            }
        }
        "tag" => {
            for w in WORDS {
                ops.push(req_op(vec![FilterSpec { t: vec![w.to_owned()], limit: Some(100), ..Default::default() }], false));
            }
        }
        "time_window" => {
            let span = ds.max_ts.saturating_sub(ds.min_ts);
            let win = 3600u64;
            for _ in 0..distinct.min(64) {
                let off = if span > win { rng.below(span - win) } else { 0 };
                let s = ds.min_ts + off;
                ops.push(req_op(vec![FilterSpec { since: Some(s), until: Some(s + win), limit: Some(500), ..pub_filter.clone() }], false));
            }
        }
        "exact_id" => {
            if !ds.public_indices.is_empty() {
                for _ in 0..distinct {
                    let idx = ds.public_indices[rng.below(ds.public_indices.len() as u64) as usize];
                    let id = ds.events[idx].id;
                    ops.push(req_op(vec![FilterSpec { ids: vec![id], limit: Some(1), ..Default::default() }], false));
                }
            }
        }
        "exact_ids_100" => {
            let batch_n = ds.public_indices.len().min(100);
            if batch_n > 0 {
                for _ in 0..distinct.min(64) {
                    let mut ids = Vec::with_capacity(batch_n);
                    let mut seen = HashSet::new();
                    while ids.len() < batch_n {
                        let idx = ds.public_indices[rng.below(ds.public_indices.len() as u64) as usize];
                        let id = ds.events[idx].id;
                        if seen.insert(id) {
                            ids.push(id);
                        }
                    }
                    ops.push(req_op(vec![FilterSpec { ids, limit: Some(100), ..Default::default() }], false));
                }
            }
        }
        "miss" => {
            for i in 0..distinct.min(64) {
                let miss_pk = Signer::derive(seed ^ 0xDEAD, "miss", i as u64).pk;
                ops.push(req_op(vec![FilterSpec { ids: vec![miss_pk], limit: Some(1), ..Default::default() }], false));
            }
        }
        "multi_filter" => {
            for _ in 0..distinct.min(64) {
                let a1 = ds.top_authors[rng.below(ds.top_authors.len() as u64) as usize];
                let t1 = WORDS[rng.below(WORDS.len() as u64) as usize].to_owned();
                let f1 = FilterSpec { authors: vec![a1], limit: Some(50), ..pub_filter.clone() };
                let f2 = FilterSpec { t: vec![t1], limit: Some(50), ..pub_filter.clone() };
                let f3 = FilterSpec { kinds: vec![30023], limit: Some(50), ..Default::default() };
                ops.push(req_op(vec![f1, f2, f3], false));
            }
        }
        "sentinel_read" => {
            // Balanced mix: home_feed, thread, tag, miss for 10k / 50k / 200k scale curve!
            let hf = build_query_pool(ds, "home_feed", 16, seed + 11);
            let th = build_query_pool(ds, "thread", 16, seed + 12);
            let tg = build_query_pool(ds, "tag", 16, seed + 13);
            let ms = build_query_pool(ds, "miss", 16, seed + 14);
            let max_len = hf.len().max(th.len()).max(tg.len()).max(ms.len());
            for i in 0..max_len {
                if let Some(op) = hf.get(i) { ops.push(op.clone()); }
                if let Some(op) = th.get(i) { ops.push(op.clone()); }
                if let Some(op) = tg.get(i) { ops.push(op.clone()); }
                if let Some(op) = ms.get(i) { ops.push(op.clone()); }
            }
        }
        "wide_filter" => {
            ops.push(req_op(vec![FilterSpec { limit: Some(2000), ..pub_filter }], true));
        }
        "search_term" => {
            for sw in SEARCH_SINGLE {
                let f = FilterSpec { kinds: vec![1, 30023], search: Some(sw.to_owned()), limit: Some(50), ..Default::default() };
                let hits = ds.expected(&[f.clone()]);
                ops.push(QueryOp {
                    steps: vec![StepKind::Req {
                        filter_json: f.to_json(),
                        expected_ids: vec![],
                        search_needle: Some(sw.to_owned()),
                        search_has_hits: !hits.is_empty(),
                        allow_prefix_limit: true,
                    }],
                    mailbox: None,
                });
            }
        }
        "search_phrase" => {
            for sp in SEARCH_PAIRS {
                let f = FilterSpec { kinds: vec![1], search: Some(sp.to_owned()), limit: Some(50), ..Default::default() };
                let hits = ds.expected(&[f.clone()]);
                ops.push(QueryOp {
                    steps: vec![StepKind::Req {
                        filter_json: f.to_json(),
                        expected_ids: vec![],
                        search_needle: Some(sp.to_owned()),
                        search_has_hits: !hits.is_empty(),
                        allow_prefix_limit: true,
                    }],
                    mailbox: None,
                });
            }
        }
        "search_scoped" => {
            for sw in SEARCH_SINGLE {
                for w in WORDS.iter().take(12) {
                    let f = FilterSpec { kinds: vec![1, 30023], t: vec![(*w).to_owned()], search: Some(sw.to_owned()), limit: Some(50), ..Default::default() };
                    let hits = ds.expected(&[f.clone()]);
                    if !hits.is_empty() {
                        ops.push(QueryOp {
                            steps: vec![StepKind::Req {
                                filter_json: f.to_json(),
                                expected_ids: vec![],
                                search_needle: Some(sw.to_owned()),
                                search_has_hits: true,
                                allow_prefix_limit: true,
                            }],
                            mailbox: None,
                        });
                    }
                }
            }
        }
        "dm_inbox" => {
            for pk in pick_mixed(&ds.wrap_mailboxes, &mut rng, distinct) {
                let f = FilterSpec { kinds: vec![GIFT_WRAP_KIND], p: vec![pk], limit: Some(500), ..Default::default() };
                ops.push(QueryOp { mailbox: Some(pk), ..req_op(vec![f], false) });
            }
        }
        "dm_catchup" => {
            let since = Some(ds.max_ts.saturating_sub(TWO_DAYS));
            for pk in pick_mixed(&ds.wrap_mailboxes, &mut rng, distinct) {
                let f = FilterSpec { kinds: vec![GIFT_WRAP_KIND], p: vec![pk], since, limit: Some(500), ..Default::default() };
                ops.push(QueryOp { mailbox: Some(pk), ..req_op(vec![f], false) });
            }
        }
        "dm_ids" => {
            for pk in pick_mixed(&ds.wrap_mailboxes, &mut rng, distinct.min(64)) {
                if let Some(list) = ds.by_p.get(&pk) {
                    let ids: Vec<[u8; 32]> = list
                        .iter()
                        .filter(|&&i| ds.events[i].kind == GIFT_WRAP_KIND)
                        .take(50)
                        .map(|&i| ds.events[i].id)
                        .collect();
                    if !ids.is_empty() {
                        let f = FilterSpec { ids: ids.clone(), kinds: vec![GIFT_WRAP_KIND], p: vec![pk], limit: Some(ids.len()), ..Default::default() };
                        ops.push(QueryOp { mailbox: Some(pk), ..req_op(vec![f], false) });
                    }
                }
            }
        }
        "concord_page" => {
            for pk in pick_mixed(&ds.concord_planes, &mut rng, distinct) {
                let f = FilterSpec { kinds: vec![GIFT_WRAP_KIND], authors: vec![pk], limit: Some(500), ..Default::default() };
                ops.push(req_op(vec![f], false));
            }
        }
        "concord_paging" => {
            for pk in pick_mixed(&ds.concord_planes, &mut rng, distinct.min(32)) {
                let mut steps = Vec::new();
                let mut until = None;
                for _ in 0..4 {
                    let f = FilterSpec { kinds: vec![GIFT_WRAP_KIND], authors: vec![pk], until, limit: Some(10), ..Default::default() };
                    let expected_ids = ds.expected(&[f.clone()]);
                    if expected_ids.is_empty() {
                        break;
                    }
                    let last_id = *expected_ids.last().unwrap();
                    let last_ts = ds.events[ds.by_id[&last_id]].created_at;
                    steps.push(StepKind::Req {
                        filter_json: f.to_json(),
                        expected_ids,
                        search_needle: None,
                        search_has_hits: false,
                        allow_prefix_limit: false,
                    });
                    if last_ts == 0 {
                        break;
                    }
                    until = Some(last_ts - 1);
                }
                if !steps.is_empty() {
                    ops.push(QueryOp { steps, mailbox: None });
                }
            }
        }
        "count" => {
            for pk in pick_mixed(&ds.wrap_mailboxes, &mut rng, distinct) {
                let f = FilterSpec { kinds: vec![GIFT_WRAP_KIND], p: vec![pk], ..Default::default() };
                ops.push(QueryOp {
                    steps: vec![StepKind::Count {
                        filter_json: f.to_json(),
                        expected: ds.expected_count(&f),
                    }],
                    mailbox: Some(pk),
                });
            }
        }
        _ => {}
    }
    ops
}

// --- Specialized Probes & Multi-Actor Workloads -------------------------------------------

pub async fn probe_search_support(addr: SocketAddr, url: &str) -> Result<(), String> {
    let mut c = WsConn::connect(addr, url, None).await?;
    // 1. Nonsense token MUST return 0 events!
    c.send_text(r#"["REQ","s-zero",{"kinds":[1],"search":"zzznomatchtoken999","limit":10}]"#)
        .await?;
    let mut zero_hits = 0usize;
    loop {
        let txt = c.recv_text(Duration::from_secs(5)).await.map_err(|e| e.to_string())?;
        let v: Value = serde_json::from_str(&txt).map_err(|_| "bad json".to_owned())?;
        let Some(arr) = v.as_array() else { continue };
        match arr.first().and_then(Value::as_str) {
            Some("EVENT") if arr.get(1).and_then(Value::as_str) == Some("s-zero") => zero_hits += 1,
            Some("EOSE") if arr.get(1).and_then(Value::as_str) == Some("s-zero") => break,
            Some("CLOSED") if arr.get(1).and_then(Value::as_str) == Some("s-zero") => {
                return Err("search closed".into());
            }
            _ => {}
        }
    }
    let _ = c.send_text(r#"["CLOSE","s-zero"]"#).await;
    if zero_hits > 0 {
        return Err(format!("relay ignored search filter ({zero_hits} hits on nonsense token)"));
    }
    // 2. Real token MUST return >=1 event containing "hyperion".
    c.send_text(r#"["REQ","s-hit",{"kinds":[1,30023],"search":"hyperion","limit":10}]"#)
        .await?;
    let mut hits = 0usize;
    let mut valid_hits = 0usize;
    loop {
        let txt = c.recv_text(Duration::from_secs(5)).await.map_err(|e| e.to_string())?;
        let v: Value = serde_json::from_str(&txt).map_err(|_| "bad json".to_owned())?;
        let Some(arr) = v.as_array() else { continue };
        match arr.first().and_then(Value::as_str) {
            Some("EVENT") if arr.get(1).and_then(Value::as_str) == Some("s-hit") => {
                hits += 1;
                if let Some(ev) = arr.get(2) {
                    if ev.get("content").and_then(Value::as_str).unwrap_or("").to_lowercase().contains("hyperion") {
                        valid_hits += 1;
                    }
                }
            }
            Some("EOSE") if arr.get(1).and_then(Value::as_str) == Some("s-hit") => break,
            Some("CLOSED") if arr.get(1).and_then(Value::as_str) == Some("s-hit") => {
                return Err("search closed".into());
            }
            _ => {}
        }
    }
    if hits == 0 || valid_hits != hits {
        return Err(format!("search probe returned hits={hits} valid={valid_hits}"));
    }
    Ok(())
}

pub async fn run_negentropy(
    label: &str,
    stage: &str,
    workload: &str,
    addr: SocketAddr,
    url: &str,
    ds: &Dataset,
    heavy: bool,
    sessions: usize,
    conns: usize,
    max_secs: u64,
) -> RunReport {
    let mut sets: Vec<(FilterSpec, Vec<NegItem>)> = Vec::new();
    if !heavy {
        for w in WORDS.iter().rev() {
            let f = FilterSpec { t: vec![(*w).to_owned()], ..Default::default() };
            let idxs = ds.matching_indices_unbounded(&f);
            if (20..=250).contains(&idxs.len()) {
                let items = idxs
                    .into_iter()
                    .map(|i| NegItem { ts: ds.events[i].created_at, id: ds.events[i].id })
                    .collect();
                sets.push((f, items));
            }
        }
        if sets.is_empty() {
            for w in WORDS.iter().rev() {
                let f = FilterSpec { t: vec![(*w).to_owned()], ..Default::default() };
                let idxs = ds.matching_indices_unbounded(&f);
                if idxs.len() >= 20 {
                    let items = idxs
                        .into_iter()
                        .map(|i| NegItem { ts: ds.events[i].created_at, id: ds.events[i].id })
                        .collect();
                    sets.push((f, items));
                }
            }
        }
    } else {
        let span = ds.max_ts.saturating_sub(ds.min_ts);
        let step = (span / 16).max(1);
        for k in 0..14u64 {
            let s = ds.min_ts + k * step;
            let f = FilterSpec { kinds: vec![1, 7, 30023], since: Some(s), until: Some(s + step * 2), ..Default::default() };
            let idxs = ds.matching_indices_unbounded(&f);
            if idxs.len() >= 150 {
                let items = idxs
                    .into_iter()
                    .map(|i| NegItem { ts: ds.events[i].created_at, id: ds.events[i].id })
                    .collect();
                sets.push((f, items));
            }
        }
    }
    if sets.is_empty() {
        return RunReport::unsupported(label, stage, "neg", workload, "no sets in dataset");
    }

    // Single probe session first to detect unsupported relays cleanly.
    if let Err(why) = probe_one_neg(addr, url, &sets[0].0, &sets[0].1).await {
        return RunReport::unsupported(label, stage, "neg", workload, &why);
    }

    let sets = Arc::new(sets);
    let next = Arc::new(AtomicUsize::new(0));
    let done = Arc::new(AtomicU64::new(0));
    let errs = Arc::new(AtomicU64::new(0));
    let mismatches = Arc::new(AtomicU64::new(0));
    let lats = Arc::new(Mutex::new(Vec::with_capacity(sessions)));
    let workers = conns.min(sessions).max(1);
    let t0 = Instant::now();
    let deadline = t0 + Duration::from_secs(max_secs.max(5));

    let mut handles = Vec::with_capacity(workers);
    for _ in 0..workers {
        let sets = sets.clone();
        let next = next.clone();
        let done = done.clone();
        let errs = errs.clone();
        let mismatches = mismatches.clone();
        let lats = lats.clone();
        let url_s = url.to_owned();
        handles.push(tokio::spawn(async move {
            let Ok(mut conn) = WsConn::connect(addr, &url_s, None).await else { return };
            let mut local_lats = Vec::new();
            let mut seq = 0u64;
            loop {
                if Instant::now() >= deadline && done.load(Relaxed) >= 4 {
                    break;
                }
                let k = next.fetch_add(1, Relaxed);
                if k >= sessions {
                    break;
                }
                let (ref f, ref full_items) = sets[k % sets.len()];
                seq += 1;
                match run_neg_session(&mut conn, &format!("neg-{seq}"), f, full_items).await {
                    Ok((dt, mis)) => {
                        done.fetch_add(1, Relaxed);
                        mismatches.fetch_add(mis, Relaxed);
                        local_lats.push(dt.as_micros() as f64);
                    }
                    Err(_) => {
                        errs.fetch_add(1, Relaxed);
                        break;
                    }
                }
            }
            lats.lock().unwrap().extend(local_lats);
        }));
    }
    for h in handles {
        let _ = h.await;
    }
    let dt = t0.elapsed().as_secs_f64().max(1e-6);
    let ops = done.load(Relaxed);
    let mut rep = RunReport::new(label, stage, "neg", workload, workers);
    rep.ops = ops;
    rep.duration_s = dt;
    rep.ops_per_s = ops as f64 / dt;
    rep.lat_us = std::mem::take(&mut *lats.lock().unwrap());
    rep.errors = errs.load(Relaxed);
    rep.mismatches = mismatches.load(Relaxed);
    rep.ok = ops > 0 && rep.errors == 0 && rep.mismatches == 0;
    rep
}

async fn probe_one_neg(addr: SocketAddr, url: &str, f: &FilterSpec, items: &[NegItem]) -> Result<(), String> {
    let mut c = WsConn::connect(addr, url, None).await?;
    let (_, mis) = run_neg_session(&mut c, "neg-probe", f, items).await?;
    if mis > 0 {
        return Err("probe mismatch".into());
    }
    Ok(())
}

async fn run_neg_session(
    conn: &mut WsConn,
    sub: &str,
    f: &FilterSpec,
    full_items: &[NegItem],
) -> Result<(Duration, u64), String> {
    let mut sorted = full_items.to_vec();
    sorted.sort();
    sorted.dedup();
    let mut client_items = Vec::with_capacity(sorted.len());
    let mut expected_missing = HashSet::new();
    for (i, it) in sorted.iter().enumerate() {
        if i % 10 == 0 {
            expected_missing.insert(it.id);
        } else {
            client_items.push(it.clone());
        }
    }

    let mut nc = NegClient::new(client_items);
    let t0 = Instant::now();
    conn.send_text(&format!("[\"NEG-OPEN\",\"{sub}\",{},\"{}\"]", f.to_json(), nc.initial_hex()))
        .await?;

    for _ in 0..16 {
        let txt = conn.recv_text(Duration::from_secs(4)).await.map_err(|e| e.to_string())?;
        let v: Value = serde_json::from_str(&txt).map_err(|_| "bad json".to_owned())?;
        let Some(arr) = v.as_array() else { continue };
        match arr.first().and_then(Value::as_str) {
            Some("NEG-MSG") if arr.get(1).and_then(Value::as_str) == Some(sub) => {
                let hex_payload = arr.get(2).and_then(Value::as_str).unwrap_or("");
                match nc.step_hex(hex_payload)? {
                    None => break,
                    Some(next_hex) => {
                        conn.send_text(&format!("[\"NEG-MSG\",\"{sub}\",\"{next_hex}\"]")).await?;
                    }
                }
            }
            Some("NEG-ERR") if arr.get(1).and_then(Value::as_str) == Some(sub) => {
                let msg = arr.get(2).and_then(Value::as_str).unwrap_or("");
                return Err(format!("NEG-ERR: {msg}"));
            }
            Some("NOTICE") => {
                let msg = arr.get(1).and_then(Value::as_str).unwrap_or("").to_lowercase();
                if msg.contains("neg") || msg.contains("unknown") {
                    return Err(format!("NOTICE: {msg}"));
                }
            }
            Some("CLOSED") if arr.get(1).and_then(Value::as_str) == Some(sub) => {
                return Err("CLOSED".into());
            }
            _ => {}
        }
    }
    let _ = conn.send_text(&format!("[\"NEG-CLOSE\",\"{sub}\"]")).await;
    let dt = t0.elapsed();
    let mis = if nc.need == expected_missing { 0 } else { 1 };
    Ok((dt, mis))
}

pub async fn run_fanout(
    label: &str,
    stage: &str,
    workload: &str,
    addr: SocketAddr,
    url: &str,
    seed: u64,
    subscribers: usize,
    publishers: usize,
    rate: usize,
    duration_s: u64,
    wedged_count: usize,
    domain: &str,
) -> RunReport {
    let mut rep = RunReport::new(label, stage, "fanout", workload, subscribers + wedged_count + publishers);
    let mut sub_conns = Vec::with_capacity(subscribers);
    let mut wedged_conns = Vec::with_capacity(wedged_count);
    let n_channels = (subscribers / 20).max(1);

    // 1. Open stalled wedged subscribers first if requested (`slow_consumer_p99`).
    for w in 0..wedged_count {
        match WsConn::connect(addr, url, Some(4096)).await {
            Ok(mut c) => {
                let filter = format!("{{\"kinds\":[1],\"#t\":[\"__wedge_{domain}\"]}}");
                if c.send_text(&format!("[\"REQ\",\"wdg-{w}\",{filter}]")).await.is_ok() {
                    // Wait for EOSE, then intentionally stop reading forever!
                    loop {
                        match c.recv_text(Duration::from_secs(3)).await {
                            Ok(t) if t.contains("\"EOSE\"") => break,
                            Ok(_) => {}
                            Err(_) => break,
                        }
                    }
                    wedged_conns.push(c);
                }
            }
            Err(_) => {
                rep.errors += 1;
            }
        }
    }

    // 2. Open healthy live subscribers and wait for EOSE.
    for b in (0..subscribers).step_by(64) {
        let end = (b + 64).min(subscribers);
        let mut futs = Vec::new();
        for s in b..end {
            let url_s = url.to_owned();
            let dom = domain.to_owned();
            futs.push(tokio::spawn(async move {
                let mut c = WsConn::connect(addr, &url_s, None).await.ok()?;
                let pk = Signer::derive(seed, &format!("fan-sub-{dom}"), s as u64).pk_hex;
                let ch = s % n_channels;
                let sub_json = format!(
                    "[\"REQ\",\"s-{s}\",{{\"kinds\":[1],\"#p\":[\"{pk}\"]}},{{\"kinds\":[1],\"#t\":[\"__fch_{dom}_{ch}\"]}}]"
                );
                c.send_text(&sub_json).await.ok()?;
                loop {
                    let t = c.recv_text(Duration::from_secs(5)).await.ok()?;
                    if t.contains("\"EOSE\"") {
                        break;
                    }
                }
                Some((s, c))
            }));
        }
        for f in futs {
            if let Ok(Some(item)) = f.await {
                sub_conns.push(item);
            } else {
                rep.errors += 1;
            }
        }
    }

    if sub_conns.is_empty() {
        rep.ok = false;
        return rep;
    }

    let expected_map: Arc<Mutex<HashMap<[u8; 32], usize>>> = Arc::new(Mutex::new(HashMap::new()));
    let got_count = Arc::new(AtomicU64::new(0));
    let expected_total = Arc::new(AtomicU64::new(0));
    let done_publishing = Arc::new(AtomicBool::new(false));
    let drain_deadline = Arc::new(Mutex::new(Instant::now() + Duration::from_secs(duration_s + 10)));
    let lats = Arc::new(Mutex::new(Vec::with_capacity(rate * duration_s as usize * 10)));
    let t_origin = Instant::now();

    let mut sub_tasks = Vec::with_capacity(sub_conns.len());
    for (_, mut c) in sub_conns {
        let lats = lats.clone();
        let got_count = got_count.clone();
        let done_publishing = done_publishing.clone();
        let drain_deadline = drain_deadline.clone();
        let t_origin = t_origin;
        sub_tasks.push(tokio::spawn(async move {
            let mut local_lats = Vec::with_capacity(128);
            loop {
                let dl = *drain_deadline.lock().unwrap();
                let wait = if done_publishing.load(Relaxed) {
                    dl.saturating_duration_since(Instant::now()).min(Duration::from_millis(250))
                } else {
                    Duration::from_millis(250)
                };
                if wait.is_zero() {
                    break;
                }
                match c.recv_text(wait).await {
                    Ok(txt) => {
                        if let Some(pos) = txt.find("__fns:") {
                            let rest = &txt[pos + 6..];
                            if let Some(end) = rest.find(':') {
                                if let Ok(send_ns) = rest[..end].parse::<u64>() {
                                    let now_ns = t_origin.elapsed().as_nanos() as u64;
                                    if now_ns >= send_ns {
                                        local_lats.push(((now_ns - send_ns) as f64) / 1000.0);
                                        got_count.fetch_add(1, Relaxed);
                                    }
                                }
                            }
                        }
                    }
                    Err(crate::ws::RecvError::Timeout) => {
                        if done_publishing.load(Relaxed) && Instant::now() >= dl {
                            break;
                        }
                    }
                    Err(_) => break,
                }
            }
            if !local_lats.is_empty() {
                lats.lock().unwrap().extend(local_lats);
            }
        }));
    }

    let total_pub_events = (rate as u64) * duration_s;
    let pub_workers = publishers.max(1);
    let t_pub0 = Instant::now();
    let mut pub_tasks = Vec::with_capacity(pub_workers);

    for p in 0..pub_workers {
        let signer = Signer::derive(seed, &format!("fan-pub-{domain}"), p as u64);
        let url_s = url.to_owned();
        let dom = domain.to_owned();
        let expected_map = expected_map.clone();
        let expected_total = expected_total.clone();
        let base_ts = now_unix().saturating_sub(50_000);
        let t_origin = t_origin;
        pub_tasks.push(tokio::spawn(async move {
            let Ok(mut c) = WsConn::connect(addr, &url_s, None).await else { return };
            let mine = total_pub_events / (pub_workers as u64) + if p == 0 { total_pub_events % (pub_workers as u64) } else { 0 };
            let interval = Duration::from_secs_f64(1.0 / ((rate as f64) / (pub_workers as f64)).max(1.0));
            let mut next_tick = Instant::now();
            for i in 0..mine {
                let now = Instant::now();
                if next_tick > now {
                    tokio::time::sleep(next_tick - now).await;
                }
                next_tick += interval;
                let global_i = i * (pub_workers as u64) + (p as u64);
                let (tags, exp_deliv) = if wedged_count > 0 && global_i % 4 == 0 {
                    (vec![vec!["t".into(), format!("__wedge_{dom}")]], 0u64)
                } else if global_i % 2 == 0 {
                    let s_idx = (global_i as usize) % subscribers;
                    let target_pk = Signer::derive(seed, &format!("fan-sub-{dom}"), s_idx as u64).pk_hex;
                    (vec![vec!["p".into(), target_pk]], 1u64)
                } else {
                    let ch = (global_i as usize) % n_channels;
                    let cnt = (subscribers / n_channels + usize::from(ch < subscribers % n_channels)) as u64;
                    (vec![vec!["t".into(), format!("__fch_{dom}_{ch}")]], cnt)
                };
                let pad = if wedged_count > 0 { " ".repeat(900) } else { String::new() };
                let send_ns = t_origin.elapsed().as_nanos() as u64;
                let ev = signer.sign(base_ts + global_i, 1, tags, &format!("__fns:{send_ns}:{global_i}{pad}"));
                if c.send_text(&format!("[\"EVENT\",{}]", ev.raw_json)).await.is_err() {
                    break;
                }
                // Non-blocking drain of OKs to keep TCP pipe healthy without stalling send rate.
                let _ = expected_map;
                expected_total.fetch_add(exp_deliv, Relaxed);
                if i % 32 == 31 {
                    while let Ok(_) = c.recv_text(Duration::from_millis(1)).await {}
                }
            }
            while let Ok(_) = c.recv_text(Duration::from_millis(20)).await {}
        }));
    }

    for h in pub_tasks {
        let _ = h.await;
    }
    *drain_deadline.lock().unwrap() = Instant::now() + Duration::from_secs(4);
    done_publishing.store(true, Relaxed);

    // Wait for either 100% deliveries or drain deadline.
    let exp = expected_total.load(Relaxed);
    let poll_end = Instant::now() + Duration::from_secs(4);
    while Instant::now() < poll_end {
        if got_count.load(Relaxed) >= exp && exp > 0 {
            *drain_deadline.lock().unwrap() = Instant::now();
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    for h in sub_tasks {
        let _ = h.await;
    }
    drop(wedged_conns);

    let dt = t_pub0.elapsed().as_secs_f64().max(1e-6);
    let got = got_count.load(Relaxed);
    let missed = exp.saturating_sub(got);
    rep.ops = got;
    rep.duration_s = dt;
    rep.ops_per_s = got as f64 / dt;
    rep.lat_us = std::mem::take(&mut *lats.lock().unwrap());
    rep.detail.insert("expected_deliveries".into(), serde_json::json!(exp));
    rep.detail.insert("deliveries".into(), serde_json::json!(got));
    rep.detail.insert("missed".into(), serde_json::json!(missed));
    rep.detail.insert("wedged_subscribers".into(), serde_json::json!(wedged_count));
    rep.ok = exp > 0 && missed == 0 && rep.errors == 0 && !rep.lat_us.is_empty();
    rep
}

pub async fn run_idle(
    label: &str,
    stage: &str,
    addr: SocketAddr,
    url: &str,
    seed: u64,
    conns_n: usize,
    hold_secs: u64,
) -> RunReport {
    let mut rep = RunReport::new(label, stage, "idle", "idle", conns_n);
    let miss_id = Signer::derive(seed, "idle-miss", 0).pk_hex;
    let t0 = Instant::now();
    let mut live = Vec::with_capacity(conns_n);
    for b in (0..conns_n).step_by(128) {
        let end = (b + 128).min(conns_n);
        let mut futs = Vec::new();
        for _ in b..end {
            let url_s = url.to_owned();
            let mid = miss_id.clone();
            futs.push(tokio::spawn(async move {
                let mut c = WsConn::connect(addr, &url_s, None).await.ok()?;
                c.send_text(&format!("[\"REQ\",\"i\",{{\"ids\":[\"{mid}\"],\"limit\":1}}]")).await.ok()?;
                loop {
                    let t = c.recv_text(Duration::from_secs(5)).await.ok()?;
                    if t.contains("\"EOSE\"") {
                        let _ = c.send_text("[\"CLOSE\",\"i\"]").await;
                        break;
                    }
                }
                Some(c)
            }));
        }
        for f in futs {
            if let Ok(Some(c)) = f.await {
                live.push(c);
            } else {
                rep.errors += 1;
            }
        }
    }
    let dt = t0.elapsed().as_secs_f64().max(1e-6);
    if !live.is_empty() {
        tokio::time::sleep(Duration::from_secs(hold_secs)).await;
    }
    let kept = live.len() as u64;
    drop(live);
    tokio::time::sleep(Duration::from_millis(200)).await;
    rep.ops = kept;
    rep.duration_s = dt;
    rep.ops_per_s = kept as f64 / dt;
    rep.detail.insert("connected".into(), serde_json::json!(kept));
    rep.detail.insert("hold_s".into(), serde_json::json!(hold_secs));
    rep.ok = kept == conns_n as u64 && rep.errors == 0;
    rep
}

pub async fn run_roundtrip_w1(
    label: &str,
    stage: &str,
    workload: &str,
    addr: SocketAddr,
    url: &str,
    seed: u64,
    total_events: usize,
    conns: usize,
    max_secs: u64,
) -> RunReport {
    let base_ts = now_unix().saturating_sub((total_events as u64).saturating_add(100));
    let lines: Vec<String> = (0..total_events)
        .map(|i| {
            let s = Signer::derive(seed, "rt-w1", (i % 64) as u64);
            s.sign(base_ts + i as u64, 1, vec![vec!["t".into(), "__rt_w1".into()]], &format!("rt {i}"))
                .raw_json
        })
        .collect();
    run_load(
        label,
        stage,
        workload,
        addr,
        url,
        Arc::new(lines),
        conns,
        1,
        LoadMode::Normal,
        max_secs,
    )
    .await
}

pub async fn run_nip70_protected(
    label: &str,
    stage: &str,
    addr: SocketAddr,
    url: &str,
    seed: u64,
    events_n: usize,
    max_secs: u64,
) -> RunReport {
    // Step 1: confirm unauthenticated kind 1 with `["-"]` tag is rejected.
    let probe_signer = Signer::derive(seed, "nip70-probe", 0);
    let probe_ev = probe_signer.sign(now_unix(), 1, vec![vec!["-".into()], vec!["t".into(), "__nip70".into()]], "protected");
    let Ok(mut c) = WsConn::connect(addr, url, None).await else {
        return RunReport::unsupported(label, stage, "lifecycle", "nip70_protected", "connect failed");
    };
    if c.send_text(&format!("[\"EVENT\",{}]", probe_ev.raw_json)).await.is_err() {
        return RunReport::unsupported(label, stage, "lifecycle", "nip70_protected", "send failed");
    }
    let mut rejected_unauth = false;
    while let Ok(txt) = c.recv_text(Duration::from_secs(3)).await {
        if let Some(acc) = parse_ok_msg(&txt) {
            if matches!(acc, OkOutcome::True) {
                return RunReport::unsupported(label, stage, "lifecycle", "nip70_protected", "accepted unauthenticated [-] protected event");
            } else {
                rejected_unauth = true;
                break;
            }
        }
    }
    if !rejected_unauth {
        return RunReport::unsupported(label, stage, "lifecycle", "nip70_protected", "no OK on [-] probe");
    }

    // Step 2: open a fresh connection, trigger/capture NIP-42 AUTH challenge (eager on connect or on rejection),
    // authenticate as `signer`, and run protected `[-]` publish + readback roundtrips.
    let signer = Signer::derive(seed, "nip70-auth", 1);
    let Ok(mut c) = WsConn::connect(addr, url, None).await else {
        return RunReport::unsupported(label, stage, "lifecycle", "nip70_protected", "reconnect failed");
    };
    let trig = signer.sign(now_unix(), 1, vec![vec!["-".into()], vec!["t".into(), "__nip70".into()]], "auth-trigger");
    let _ = c.send_text(&format!("[\"EVENT\",{}]", trig.raw_json)).await;
    let mut challenge: Option<String> = None;
    let mut saw_ok = false;
    loop {
        let wait = if saw_ok { Duration::from_millis(300) } else { Duration::from_secs(3) };
        match c.recv_text(wait).await {
            Ok(txt) => {
                if let Ok(v) = serde_json::from_str::<Value>(&txt) {
                    if let Some(arr) = v.as_array() {
                        if arr.first().and_then(Value::as_str) == Some("AUTH") {
                            if let Some(ch) = arr.get(1).and_then(Value::as_str) {
                                challenge = Some(ch.to_owned());
                                if saw_ok { break; }
                            }
                        } else if arr.first().and_then(Value::as_str) == Some("OK") {
                            saw_ok = true;
                            if challenge.is_some() { break; }
                        }
                    }
                }
            }
            Err(_) => break,
        }
    }
    let Some(ch) = challenge else {
        return RunReport::unsupported(label, stage, "lifecycle", "nip70_protected", "did not issue NIP-42 AUTH challenge");
    };
    let auth_ev = sign_nip42_auth(&signer, url, &ch, now_unix());
    if c.send_text(&format!("[\"AUTH\",{}]", auth_ev.raw_json)).await.is_err() {
        return RunReport::unsupported(label, stage, "lifecycle", "nip70_protected", "AUTH send failed");
    }
    let mut auth_ok = false;
    while let Ok(txt) = c.recv_text(Duration::from_secs(3)).await {
        if let Some(res) = parse_ok_msg(&txt) {
            auth_ok = matches!(res, OkOutcome::True);
            break;
        }
    }
    if !auth_ok {
        return RunReport::unsupported(label, stage, "lifecycle", "nip70_protected", "NIP-42 AUTH refused");
    }
    let probe2 = signer.sign(now_unix() + 1, 1, vec![vec!["-".into()], vec!["t".into(), "__nip70".into()]], "authed-protected");
    let _ = c.send_text(&format!("[\"EVENT\",{}]", probe2.raw_json)).await;
    let mut authed_ok = false;
    while let Ok(txt) = c.recv_text(Duration::from_secs(3)).await {
        if let Some(OkOutcome::True) = parse_ok_msg(&txt) {
            authed_ok = true;
            break;
        } else if parse_ok_msg(&txt).is_some() {
            break;
        }
    }
    if !authed_ok {
        return RunReport::unsupported(label, stage, "lifecycle", "nip70_protected", "rejected [-] even after NIP-42 AUTH");
    }

    let mut lats = Vec::with_capacity(events_n);
    let mut errs = 0u64;
    let mut mismatches = 0u64;
    let base_ts = now_unix().saturating_sub((events_n as u64).saturating_add(100));
    let t0 = Instant::now();
    let dl = t0 + Duration::from_secs(max_secs.max(4));
    for i in 0..events_n {
        if Instant::now() >= dl && i >= 16 {
            break;
        }
        let ev = signer.sign(base_ts + i as u64, 1, vec![vec!["-".into()], vec!["t".into(), "__nip70".into()]], &format!("p {i}"));
        let op_t = Instant::now();
        if c.send_text(&format!("[\"EVENT\",{}]", ev.raw_json)).await.is_err() {
            errs += 1;
            break;
        }
        let mut pub_ok = false;
        while let Ok(txt) = c.recv_text(Duration::from_secs(4)).await {
            if let Some(res) = parse_ok_msg(&txt) {
                pub_ok = matches!(res, OkOutcome::True);
                break;
            }
        }
        if !pub_ok {
            errs += 1;
            continue;
        }
        let sub = format!("n70-{i}");
        if c.send_text(&format!("[\"REQ\",\"{sub}\",{{\"ids\":[\"{}\"]}}]", ev.id_hex)).await.is_err() {
            errs += 1;
            break;
        }
        let mut found = false;
        while let Ok(txt) = c.recv_text(Duration::from_secs(4)).await {
            if txt.contains(&ev.id_hex) && txt.contains("\"EVENT\"") {
                found = true;
            } else if txt.contains("\"EOSE\"") {
                let _ = c.send_text(&format!("[\"CLOSE\",\"{sub}\"]")).await;
                break;
            }
        }
        if !found {
            mismatches += 1;
        }
        lats.push(op_t.elapsed().as_micros() as f64);
    }
    let dt = t0.elapsed().as_secs_f64().max(1e-6);
    let mut rep = RunReport::new(label, stage, "lifecycle", "nip70_protected", 1);
    rep.ops = lats.len() as u64;
    rep.duration_s = dt;
    rep.ops_per_s = rep.ops as f64 / dt;
    rep.lat_us = lats;
    rep.errors = errs;
    rep.mismatches = mismatches;
    rep.ok = rep.ops > 0 && errs == 0 && mismatches == 0;
    rep
}

pub async fn run_nip62_vanish(
    label: &str,
    stage: &str,
    addr: SocketAddr,
    url: &str,
    seed: u64,
) -> RunReport {
    let Ok(mut c) = WsConn::connect(addr, url, None).await else {
        return RunReport::unsupported(label, stage, "lifecycle", "nip62_vanish", "connect failed");
    };
    let n_authors = 16usize;
    let base_ts = now_unix() - 200;
    let mut lats = Vec::with_capacity(n_authors);
    let t0 = Instant::now();
    let mut errs = 0u64;
    let mut mismatches = 0u64;

    for a in 0..n_authors {
        let signer = Signer::derive(seed, "vanish-author", a as u64);
        for k in 0..5u64 {
            let ev = signer.sign(base_ts + k, 1, vec![vec!["t".into(), "__vanish".into()]], &format!("vanish {a}-{k}"));
            if c.send_text(&format!("[\"EVENT\",{}]", ev.raw_json)).await.is_err() {
                return RunReport::unsupported(label, stage, "lifecycle", "nip62_vanish", "write refused");
            }
            while let Ok(txt) = c.recv_text(Duration::from_secs(3)).await {
                if let Some(res) = parse_ok_msg(&txt) {
                    if !matches!(res, OkOutcome::True) {
                        return RunReport::unsupported(label, stage, "lifecycle", "nip62_vanish", "initial note refused");
                    }
                    break;
                }
            }
        }
        let vanish = signer.sign(
            base_ts + 50,
            62,
            vec![vec!["relay".into(), "ALL_RELAYS".into()]],
            "erase my history",
        );
        let vt = Instant::now();
        if c.send_text(&format!("[\"EVENT\",{}]", vanish.raw_json)).await.is_err() {
            errs += 1;
            break;
        }
        let mut vanish_ok = false;
        while let Ok(txt) = c.recv_text(Duration::from_secs(3)).await {
            if let Some(res) = parse_ok_msg(&txt) {
                vanish_ok = matches!(res, OkOutcome::True);
                break;
            }
        }
        if !vanish_ok {
            return RunReport::unsupported(label, stage, "lifecycle", "nip62_vanish", "relay rejected kind 62 vanish event");
        }
        lats.push(vt.elapsed().as_micros() as f64);

        let sub = format!("van-{a}");
        let _ = c.send_text(&format!("[\"REQ\",\"{sub}\",{{\"authors\":[\"{}\"],\"kinds\":[1]}}]", signer.pk_hex)).await;
        let mut remaining = 0u64;
        while let Ok(txt) = c.recv_text(Duration::from_secs(3)).await {
            if txt.contains("\"EVENT\"") && txt.contains(&sub) {
                remaining += 1;
            } else if txt.contains("\"EOSE\"") {
                let _ = c.send_text(&format!("[\"CLOSE\",\"{sub}\"]")).await;
                break;
            }
        }
        if remaining == 5 {
            return RunReport::unsupported(label, stage, "lifecycle", "nip62_vanish", "kind 62 did not erase prior events");
        } else if remaining > 0 {
            mismatches += remaining;
        }
    }
    let dt = t0.elapsed().as_secs_f64().max(1e-6);
    let mut rep = RunReport::new(label, stage, "lifecycle", "nip62_vanish", 1);
    rep.ops = lats.len() as u64;
    rep.duration_s = dt;
    rep.ops_per_s = rep.ops as f64 / dt;
    rep.lat_us = lats;
    rep.errors = errs;
    rep.mismatches = mismatches;
    rep.ok = rep.ops == n_authors as u64 && errs == 0 && mismatches == 0;
    rep
}

pub async fn run_replaceable_churn(
    label: &str,
    stage: &str,
    addr: SocketAddr,
    url: &str,
    seed: u64,
    conns: usize,
    revs_per_worker: usize,
) -> RunReport {
    let base_ts = now_unix().saturating_sub(5_000);
    let p_tags: Vec<Vec<String>> = (0..100)
        .map(|i| vec!["p".into(), Signer::derive(seed, "churn-p", i).pk_hex])
        .collect();
    let lats = Arc::new(Mutex::new(Vec::with_capacity(conns * revs_per_worker)));
    let errs = Arc::new(AtomicU64::new(0));
    let mismatches = Arc::new(AtomicU64::new(0));
    let t0 = Instant::now();

    let mut handles = Vec::with_capacity(conns);
    for w in 0..conns {
        let signer = Signer::derive(seed, "churn-author", w as u64);
        let p_tags = p_tags.clone();
        let lats = lats.clone();
        let errs = errs.clone();
        let mismatches = mismatches.clone();
        let url_s = url.to_owned();
        handles.push(tokio::spawn(async move {
            let Ok(mut c) = WsConn::connect(addr, &url_s, None).await else { errs.fetch_add(1, Relaxed); return; };
            let mut local = Vec::with_capacity(revs_per_worker);
            for rev in 0..revs_per_worker {
                let mut tags = p_tags.clone();
                tags.push(vec!["d".into(), "churn-doc".into()]);
                tags.push(vec!["t".into(), format!("__churn_{w}_{rev}")]);
                let ev = signer.sign(base_ts + (rev as u64) * 2, 30023, tags, &format!("rev {rev}"));
                let rt = Instant::now();
                if c.send_text(&format!("[\"EVENT\",{}]", ev.raw_json)).await.is_err() {
                    errs.fetch_add(1, Relaxed);
                    return;
                }
                while let Ok(txt) = c.recv_text(Duration::from_secs(4)).await {
                    if let Some(res) = parse_ok_msg(&txt) {
                        if !matches!(res, OkOutcome::True) {
                            errs.fetch_add(1, Relaxed);
                        }
                        local.push(rt.elapsed().as_micros() as f64);
                        break;
                    }
                }
            }
            // Verify only 1 revision survives and rev 0 tag is purged.
            let _ = c.send_text(&format!("[\"REQ\",\"ch-a\",{{\"authors\":[\"{}\"],\"kinds\":[30023],\"#d\":[\"churn-doc\"],\"limit\":10}}]", signer.pk_hex)).await;
            let mut count_doc = 0u64;
            while let Ok(txt) = c.recv_text(Duration::from_secs(4)).await {
                if txt.contains("\"EVENT\"") && txt.contains("ch-a") { count_doc += 1; }
                else if txt.contains("\"EOSE\"") { let _ = c.send_text("[\"CLOSE\",\"ch-a\"]").await; break; }
            }
            if count_doc != 1 {
                mismatches.fetch_add(1, Relaxed);
            }
            let _ = c.send_text(&format!("[\"REQ\",\"ch-t\",{{\"kinds\":[30023],\"#t\":[\"__churn_{w}_0\"],\"limit\":10}}]")).await;
            let mut stale_tag = 0u64;
            while let Ok(txt) = c.recv_text(Duration::from_secs(4)).await {
                if txt.contains("\"EVENT\"") && txt.contains("ch-t") { stale_tag += 1; }
                else if txt.contains("\"EOSE\"") { let _ = c.send_text("[\"CLOSE\",\"ch-t\"]").await; break; }
            }
            if stale_tag > 0 {
                mismatches.fetch_add(stale_tag, Relaxed);
            }
            lats.lock().unwrap().extend(local);
        }));
    }
    for h in handles {
        let _ = h.await;
    }
    let dt = t0.elapsed().as_secs_f64().max(1e-6);
    let mut rep = RunReport::new(label, stage, "lifecycle", "replaceable_churn", conns);
    rep.lat_us = std::mem::take(&mut *lats.lock().unwrap());
    rep.ops = rep.lat_us.len() as u64;
    rep.duration_s = dt;
    rep.ops_per_s = rep.ops as f64 / dt;
    rep.errors = errs.load(Relaxed);
    rep.mismatches = mismatches.load(Relaxed);
    rep.ok = rep.ops > 0 && rep.errors == 0 && rep.mismatches == 0;
    rep
}

pub async fn run_ephemeral_fanout(
    label: &str,
    stage: &str,
    addr: SocketAddr,
    url: &str,
    seed: u64,
) -> RunReport {
    let subs_n = 100usize;
    let pub_events = 400u64;
    let mut subs = Vec::with_capacity(subs_n);
    for _s in 0..subs_n {
        if let Ok(mut c) = WsConn::connect(addr, url, None).await {
            if c.send_text("[\"REQ\",\"eph\",{\"kinds\":[20001],\"#t\":[\"__eph_only\"]}]").await.is_ok() {
                while let Ok(t) = c.recv_text(Duration::from_secs(3)).await {
                    if t.contains("\"EOSE\"") { break; }
                }
                subs.push(c);
            }
        }
    }
    let mut rep = RunReport::new(label, stage, "lifecycle", "ephemeral_fanout", subs_n + 4);
    if subs.is_empty() {
        rep.ok = false;
        return rep;
    }
    let got = Arc::new(AtomicU64::new(0));
    let done = Arc::new(AtomicBool::new(false));
    let dl = Arc::new(Mutex::new(Instant::now() + Duration::from_secs(10)));
    let lats = Arc::new(Mutex::new(Vec::new()));
    let t_origin = Instant::now();

    let mut sub_tasks = Vec::with_capacity(subs.len());
    for mut c in subs {
        let got = got.clone();
        let done = done.clone();
        let dl = dl.clone();
        let lats = lats.clone();
        sub_tasks.push(tokio::spawn(async move {
            let mut local = Vec::new();
            loop {
                let d = *dl.lock().unwrap();
                if done.load(Relaxed) && Instant::now() >= d {
                    break;
                }
                match c.recv_text(Duration::from_millis(200)).await {
                    Ok(txt) => {
                        if let Some(pos) = txt.find("__ephns:") {
                            let rest = &txt[pos + 8..];
                            if let Some(e) = rest.find('"') {
                                if let Ok(ns) = rest[..e].parse::<u64>() {
                                    let now_ns = t_origin.elapsed().as_nanos() as u64;
                                    if now_ns >= ns {
                                        local.push(((now_ns - ns) as f64) / 1000.0);
                                        got.fetch_add(1, Relaxed);
                                    }
                                }
                            }
                        }
                    }
                    Err(crate::ws::RecvError::Timeout) => {}
                    Err(_) => break,
                }
            }
            lats.lock().unwrap().extend(local);
        }));
    }

    let t0 = Instant::now();
    let signer = Signer::derive(seed, "eph-pub", 0);
    let mut p_ok = 0u64;
    if let Ok(mut pc) = WsConn::connect(addr, url, None).await {
        for i in 0..pub_events {
            let ns = t_origin.elapsed().as_nanos() as u64;
            let ev = signer.sign(now_unix(), 20001, vec![vec!["t".into(), "__eph_only".into()]], &format!("__ephns:{ns}"));
            let _ = pc.send_text(&format!("[\"EVENT\",{}]", ev.raw_json)).await;
            if i % 16 == 15 {
                while let Ok(t) = pc.recv_text(Duration::from_millis(20)).await {
                    if let Some(OkOutcome::True) = parse_ok_msg(&t) { p_ok += 1; }
                }
            }
        }
        while let Ok(t) = pc.recv_text(Duration::from_millis(80)).await {
            if let Some(OkOutcome::True) = parse_ok_msg(&t) { p_ok += 1; }
        }
    }
    *dl.lock().unwrap() = Instant::now() + Duration::from_secs(2);
    done.store(true, Relaxed);
    let expected = (subs_n as u64) * pub_events;
    let poll_end = Instant::now() + Duration::from_secs(2);
    while Instant::now() < poll_end {
        if got.load(Relaxed) >= expected {
            *dl.lock().unwrap() = Instant::now();
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    for h in sub_tasks {
        let _ = h.await;
    }
    let dt = t0.elapsed().as_secs_f64().max(1e-6);

    // Ensure zero ephemeral events were persisted!
    let mut stored = 0u64;
    if let Ok(mut vc) = WsConn::connect(addr, url, None).await {
        let _ = vc.send_text("[\"REQ\",\"eph-chk\",{\"kinds\":[20001],\"#t\":[\"__eph_only\"],\"limit\":10}]").await;
        while let Ok(t) = vc.recv_text(Duration::from_secs(3)).await {
            if t.contains("\"EVENT\"") && t.contains("eph-chk") { stored += 1; }
            else if t.contains("\"EOSE\"") { break; }
        }
    }

    let delivered = got.load(Relaxed);
    rep.ops = delivered;
    rep.duration_s = dt;
    rep.ops_per_s = delivered as f64 / dt;
    rep.lat_us = std::mem::take(&mut *lats.lock().unwrap());
    rep.mismatches = stored;
    rep.detail.insert("delivered".into(), serde_json::json!(delivered));
    rep.detail.insert("expected".into(), serde_json::json!(expected));
    rep.detail.insert("persisted_leaks".into(), serde_json::json!(stored));
    rep.detail.insert("pub_acks".into(), serde_json::json!(p_ok));
    if stored > 0 {
        rep.ok = false;
    } else if delivered == 0 && p_ok == 0 {
        return RunReport::unsupported(label, stage, "lifecycle", "ephemeral_fanout", "ephemeral events rejected or unsupported");
    } else {
        rep.ok = delivered >= (expected * 9 / 10);
    }
    rep
}

pub async fn run_nip09_delete(
    label: &str,
    stage: &str,
    addr: SocketAddr,
    url: &str,
    seed: u64,
) -> RunReport {
    let workers = 8usize;
    let per_worker = 20usize;
    let signer_tag = |w: usize| format!("__del_{w}");
    let mut notes_by_w: Vec<(Signer, Vec<SignedEvent>)> = Vec::with_capacity(workers);
    let base_ts = now_unix() - 600;
    for w in 0..workers {
        let s = Signer::derive(seed, "nip09", w as u64);
        let mut evs = Vec::with_capacity(per_worker);
        for i in 0..per_worker {
            evs.push(s.sign(base_ts + (i as u64), 1, vec![vec!["t".into(), signer_tag(w)]], &format!("to delete {w}-{i}")));
        }
        notes_by_w.push((s, evs));
    }

    let Ok(mut c) = WsConn::connect(addr, url, None).await else {
        return RunReport::unsupported(label, stage, "lifecycle", "nip09_delete", "connect failed");
    };
    let mut all_ids = Vec::with_capacity(workers * per_worker);
    for (_, evs) in &notes_by_w {
        for ev in evs {
            all_ids.push(ev.id_hex.clone());
            if c.send_text(&format!("[\"EVENT\",{}]", ev.raw_json)).await.is_err() {
                return RunReport::unsupported(label, stage, "lifecycle", "nip09_delete", "publish failed");
            }
            while let Ok(t) = c.recv_text(Duration::from_secs(3)).await {
                if let Some(res) = parse_ok_msg(&t) {
                    if !matches!(res, OkOutcome::True) {
                        return RunReport::unsupported(label, stage, "lifecycle", "nip09_delete", "note publish refused");
                    }
                    break;
                }
            }
        }
    }

    // Now time the NIP-09 kind 5 deletion events!
    let mut lats = Vec::with_capacity(workers * per_worker);
    let t0 = Instant::now();
    let mut errs = 0u64;
    for (w, (signer, evs)) in notes_by_w.iter().enumerate() {
        for (i, ev) in evs.iter().enumerate() {
            let del = signer.sign(base_ts + 200 + (i as u64), 5, vec![vec!["e".into(), ev.id_hex.clone()]], &format!("del {w}-{i}"));
            let dt_op = Instant::now();
            if c.send_text(&format!("[\"EVENT\",{}]", del.raw_json)).await.is_err() {
                errs += 1;
                break;
            }
            while let Ok(t) = c.recv_text(Duration::from_secs(3)).await {
                if let Some(res) = parse_ok_msg(&t) {
                    if !matches!(res, OkOutcome::True) {
                        errs += 1;
                    }
                    lats.push(dt_op.elapsed().as_micros() as f64);
                    break;
                }
            }
        }
    }
    let dt = t0.elapsed().as_secs_f64().max(1e-6);

    tokio::time::sleep(Duration::from_millis(100)).await;
    let ids_json = serde_json::to_string(&all_ids).unwrap();
    let _ = c.send_text(&format!("[\"REQ\",\"del-chk\",{{\"ids\":{ids_json}}}]")).await;
    let mut remaining_ids = 0u64;
    while let Ok(t) = c.recv_text(Duration::from_secs(4)).await {
        if t.contains("\"EVENT\"") && t.contains("del-chk") { remaining_ids += 1; }
        else if t.contains("\"EOSE\"") { let _ = c.send_text("[\"CLOSE\",\"del-chk\"]").await; break; }
    }
    let _ = c.send_text("[\"REQ\",\"del-tag\",{\"kinds\":[1],\"#t\":[\"__del_0\"],\"limit\":20}]").await;
    let mut remaining_tags = 0u64;
    while let Ok(t) = c.recv_text(Duration::from_secs(4)).await {
        if t.contains("\"EVENT\"") && t.contains("del-tag") { remaining_tags += 1; }
        else if t.contains("\"EOSE\"") { let _ = c.send_text("[\"CLOSE\",\"del-tag\"]").await; break; }
    }

    if remaining_ids == all_ids.len() as u64 {
        return RunReport::unsupported(label, stage, "lifecycle", "nip09_delete", "kind 5 did not delete notes");
    }
    let mut rep = RunReport::new(label, stage, "lifecycle", "nip09_delete", 1);
    rep.ops = lats.len() as u64;
    rep.duration_s = dt;
    rep.ops_per_s = rep.ops as f64 / dt;
    rep.lat_us = lats;
    rep.errors = errs;
    rep.mismatches = remaining_ids + remaining_tags;
    rep.detail.insert("remaining_ids".into(), serde_json::json!(remaining_ids));
    rep.detail.insert("remaining_tags".into(), serde_json::json!(remaining_tags));
    rep.ok = rep.ops > 0 && errs == 0 && rep.mismatches == 0;
    rep
}

pub async fn run_nip40_expiry(
    label: &str,
    stage: &str,
    addr: SocketAddr,
    url: &str,
    seed: u64,
) -> RunReport {
    let n = 128usize;
    let exp_ts = now_unix().saturating_sub(3600).to_string();
    let signer = Signer::derive(seed, "nip40", 0);
    let Ok(mut c) = WsConn::connect(addr, url, None).await else {
        return RunReport::unsupported(label, stage, "lifecycle", "nip40_expiry", "connect failed");
    };
    let mut ids = Vec::with_capacity(n);
    let mut accepted = 0u64;
    let mut rejected = 0u64;
    let t0 = Instant::now();
    for i in 0..n {
        let ev = signer.sign(
            now_unix() - 7200 + i as u64,
            1,
            vec![vec!["expiration".into(), exp_ts.clone()], vec!["t".into(), "__nip40_exp".into()]],
            &format!("expired note {i}"),
        );
        ids.push(ev.id_hex.clone());
        if c.send_text(&format!("[\"EVENT\",{}]", ev.raw_json)).await.is_err() {
            return RunReport::unsupported(label, stage, "lifecycle", "nip40_expiry", "send failed");
        }
        while let Ok(t) = c.recv_text(Duration::from_secs(3)).await {
            if let Some(res) = parse_ok_msg(&t) {
                match res {
                    OkOutcome::True => accepted += 1,
                    _ => rejected += 1,
                }
                break;
            }
        }
    }
    tokio::time::sleep(Duration::from_millis(100)).await;
    let ids_json = serde_json::to_string(&ids).unwrap();
    let _ = c.send_text(&format!("[\"REQ\",\"n40\",{{\"ids\":{ids_json}}}]")).await;
    let mut returned = 0u64;
    while let Ok(t) = c.recv_text(Duration::from_secs(4)).await {
        if t.contains("\"EVENT\"") && t.contains("n40") { returned += 1; }
        else if t.contains("\"EOSE\"") { let _ = c.send_text("[\"CLOSE\",\"n40\"]").await; break; }
    }
    let dt = t0.elapsed().as_secs_f64().max(1e-6);

    if returned == n as u64 {
        return RunReport::unsupported(label, stage, "lifecycle", "nip40_expiry", "expired events returned");
    }
    let mut rep = RunReport::new(label, stage, "lifecycle", "nip40_expiry", 1);
    rep.ops = n as u64;
    rep.duration_s = dt;
    rep.ops_per_s = (n as f64) / dt;
    rep.mismatches = returned;
    rep.detail.insert("accepted".into(), serde_json::json!(accepted));
    rep.detail.insert("rejected".into(), serde_json::json!(rejected));
    rep.detail.insert("returned".into(), serde_json::json!(returned));
    rep.ok = returned == 0;
    rep
}

pub async fn run_social_storm(
    label: &str,
    stage: &str,
    addr: SocketAddr,
    url: &str,
    ds: &Dataset,
    seed: u64,
    duration_s: u64,
) -> (RunReport, RunReport) {
    let subs_n = 200usize;
    let mut subs = Vec::with_capacity(subs_n);
    for b in (0..subs_n).step_by(50) {
        let end = (b + 50).min(subs_n);
        let mut futs = Vec::new();
        for s in b..end {
            let url_s = url.to_owned();
            futs.push(tokio::spawn(async move {
                let mut c = WsConn::connect(addr, &url_s, None).await.ok()?;
                c.send_text(&format!("[\"REQ\",\"st-{s}\",{{\"kinds\":[1],\"#t\":[\"__storm\"]}}]")).await.ok()?;
                while let Ok(t) = c.recv_text(Duration::from_secs(4)).await {
                    if t.contains("\"EOSE\"") { break; }
                }
                Some(c)
            }));
        }
        for f in futs {
            if let Ok(Some(c)) = f.await { subs.push(c); }
        }
    }

    let got = Arc::new(AtomicU64::new(0));
    let expected = Arc::new(AtomicU64::new(0));
    let done_pub = Arc::new(AtomicBool::new(false));
    let dl = Arc::new(Mutex::new(Instant::now() + Duration::from_secs(duration_s + 5)));
    let sub_lats = Arc::new(Mutex::new(Vec::with_capacity(10_000)));
    let t_origin = Instant::now();

    let mut sub_tasks = Vec::with_capacity(subs.len());
    let live_subs = subs.len() as u64;
    for mut c in subs {
        let got = got.clone();
        let done_pub = done_pub.clone();
        let dl = dl.clone();
        let sub_lats = sub_lats.clone();
        sub_tasks.push(tokio::spawn(async move {
            let mut local = Vec::with_capacity(64);
            loop {
                let d = *dl.lock().unwrap();
                if done_pub.load(Relaxed) && Instant::now() >= d { break; }
                match c.recv_text(Duration::from_millis(200)).await {
                    Ok(txt) => {
                        if let Some(pos) = txt.find("__stns:") {
                            let rest = &txt[pos + 7..];
                            if let Some(e) = rest.find('"') {
                                if let Ok(ns) = rest[..e].parse::<u64>() {
                                    let now_ns = t_origin.elapsed().as_nanos() as u64;
                                    if now_ns >= ns {
                                        local.push(((now_ns - ns) as f64) / 1000.0);
                                        got.fetch_add(1, Relaxed);
                                    }
                                }
                            }
                        }
                    }
                    Err(crate::ws::RecvError::Timeout) => {}
                    Err(_) => break,
                }
            }
            sub_lats.lock().unwrap().extend(local);
        }));
    }

    let t_start = Instant::now();
    // 4 writers @ 400 ev/s total during storm
    let mut pub_tasks = Vec::with_capacity(4);
    for w in 0..4usize {
        let url_s = url.to_owned();
        let signer = Signer::derive(seed, "storm-pub", w as u64);
        let expected = expected.clone();
        let base_ts = now_unix().saturating_sub(50_000);
        pub_tasks.push(tokio::spawn(async move {
            let Ok(mut c) = WsConn::connect(addr, &url_s, None).await else { return };
            let end = Instant::now() + Duration::from_secs(duration_s);
            let mut i = 0u64;
            let interval = Duration::from_millis(10); // 100 ev/s per writer = 400 ev/s total
            let mut next = Instant::now();
            while Instant::now() < end {
                let now = Instant::now();
                if next > now { tokio::time::sleep(next - now).await; }
                next += interval;
                let ns = t_origin.elapsed().as_nanos() as u64;
                let ev = signer.sign(base_ts + i * 4 + w as u64, 1, vec![vec!["t".into(), "__storm".into()]], &format!("__stns:{ns}"));
                if c.send_text(&format!("[\"EVENT\",{}]", ev.raw_json)).await.is_err() { break; }
                expected.fetch_add(live_subs, Relaxed);
                if i % 16 == 15 {
                    while let Ok(_) = c.recv_text(Duration::from_millis(1)).await {}
                }
                i += 1;
            }
            while let Ok(_) = c.recv_text(Duration::from_millis(30)).await {}
        }));
    }

    // Simultaneous 8 readers running validated home_feed + thread queries on dataset!
    let mut storm_pool = build_query_pool(ds, "home_feed", 24, seed + 70);
    storm_pool.extend(build_query_pool(ds, "thread", 24, seed + 71));
    let mut q_rep = run_query_workload(
        label,
        stage,
        "social_storm_qps",
        addr,
        url,
        storm_pool,
        8,
        10_000,
        duration_s,
        None,
        0,
    )
    .await;
    q_rep.command = "mixed".into();

    for h in pub_tasks {
        let _ = h.await;
    }
    *dl.lock().unwrap() = Instant::now() + Duration::from_secs(2);
    done_pub.store(true, Relaxed);
    let exp = expected.load(Relaxed);
    let poll_end = Instant::now() + Duration::from_secs(2);
    while Instant::now() < poll_end {
        if got.load(Relaxed) >= exp && exp > 0 {
            *dl.lock().unwrap() = Instant::now();
            break;
        }
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
    for h in sub_tasks {
        let _ = h.await;
    }
    let dt = t_start.elapsed().as_secs_f64().max(1e-6);

    let mut lats = std::mem::take(&mut *sub_lats.lock().unwrap());
    lats.sort_by(|a, b| a.total_cmp(b));
    let p99_ms = if lats.is_empty() {
        None
    } else {
        let idx = ((lats.len() - 1) as f64 * 0.99).round() as usize;
        Some(lats[idx] / 1000.0)
    };
    let mut p_rep = RunReport::new(label, stage, "mixed", "social_storm_p99", subs_n + 12);
    p_rep.ops = got.load(Relaxed);
    p_rep.duration_s = dt;
    p_rep.ops_per_s = p99_ms.unwrap_or(0.0);
    p_rep.lat_us = lats;
    p_rep.detail.insert("expected_deliveries".into(), serde_json::json!(exp));
    p_rep.detail.insert("deliveries".into(), serde_json::json!(p_rep.ops));
    p_rep.detail.insert("missed".into(), serde_json::json!(exp.saturating_sub(p_rep.ops)));
    p_rep.ok = p99_ms.is_some() && p_rep.ops >= (exp * 95 / 100);
    (q_rep, p_rep)
}

pub async fn run_http_nip11_under_load(
    label: &str,
    stage: &str,
    addr: SocketAddr,
    ws_url: &str,
    http_url: &str,
    ds: &Dataset,
    seed: u64,
    total_reqs: usize,
    max_secs: u64,
) -> RunReport {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(4))
        .build()
        .unwrap();
    // Stop flag for background WS pressure while HTTP NIP-11 runs.
    let stop_ws = Arc::new(AtomicBool::new(false));
    let bg_pool = Arc::new(build_query_pool(ds, "latest_100", 4, seed + 88));
    let mut bg_tasks = Vec::with_capacity(4);
    for _ in 0..4 {
        let stop = stop_ws.clone();
        let url_s = ws_url.to_owned();
        let bg = bg_pool.clone();
        bg_tasks.push(tokio::spawn(async move {
            let Ok(mut c) = WsConn::connect(addr, &url_s, None).await else { return };
            let mut seq = 0u64;
            while !stop.load(Relaxed) {
                seq += 1;
                if let Some(op) = bg.first() {
                    if let Some(step) = op.steps.first() {
                        if exec_step(&mut c, &format!("bg-{seq}"), step).await.is_err() {
                            break;
                        }
                    }
                }
            }
        }));
    }

    let next = Arc::new(AtomicUsize::new(0));
    let ok_n = Arc::new(AtomicU64::new(0));
    let errs = Arc::new(AtomicU64::new(0));
    let lats = Arc::new(Mutex::new(Vec::with_capacity(total_reqs)));
    let t0 = Instant::now();
    let dl = t0 + Duration::from_secs(max_secs.max(4));
    let mut http_tasks = Vec::with_capacity(8);

    for _ in 0..8 {
        let client = client.clone();
        let next = next.clone();
        let ok_n = ok_n.clone();
        let errs = errs.clone();
        let lats = lats.clone();
        let hurl = http_url.to_owned();
        http_tasks.push(tokio::spawn(async move {
            let mut local = Vec::with_capacity(64);
            loop {
                if Instant::now() >= dl && ok_n.load(Relaxed) >= 16 { break; }
                if next.fetch_add(1, Relaxed) >= total_reqs { break; }
                let rt = Instant::now();
                match client.get(&hurl).header("Accept", "application/nostr+json").send().await {
                    Ok(resp) if resp.status().is_success() => {
                        if let Ok(v) = resp.json::<Value>().await {
                            if v.is_object() {
                                ok_n.fetch_add(1, Relaxed);
                                local.push(rt.elapsed().as_micros() as f64);
                                continue;
                            }
                        }
                        errs.fetch_add(1, Relaxed);
                    }
                    _ => { errs.fetch_add(1, Relaxed); }
                }
            }
            lats.lock().unwrap().extend(local);
        }));
    }
    for h in http_tasks {
        let _ = h.await;
    }
    stop_ws.store(true, Relaxed);
    for h in bg_tasks {
        let _ = h.await;
    }
    let dt = t0.elapsed().as_secs_f64().max(1e-6);
    let mut rep = RunReport::new(label, stage, "http", "http_nip11_under_load", 12);
    rep.ops = ok_n.load(Relaxed);
    rep.duration_s = dt;
    rep.ops_per_s = rep.ops as f64 / dt;
    rep.lat_us = std::mem::take(&mut *lats.lock().unwrap());
    rep.errors = errs.load(Relaxed);
    rep.ok = rep.ops > 0 && rep.errors == 0;
    rep
}

pub async fn run_blossom_roundtrip(
    label: &str,
    stage: &str,
    http_url: &str,
    seed: u64,
    total_blobs: usize,
    max_secs: u64,
) -> RunReport {
    let origin = http_url.trim_end_matches('/').to_owned();
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .build()
        .unwrap();
    let signer = Signer::derive(seed, "blossom", 0);

    // Probe standard `/upload` first, then `/blossom/upload`.
    let probe_bytes = vec![0xA5u8; 2048];
    let probe_sha = hex::encode(Sha256::digest(&probe_bytes));
    let auth_hdr = blossom_auth_header(&signer, "upload", &probe_sha, now_unix());

    let mut chosen_prefix: Option<&'static str> = None;
    for prefix in ["", "/blossom"] {
        let up_url = format!("{origin}{prefix}/upload");
        if let Ok(resp) = client
            .put(&up_url)
            .header("Authorization", &auth_hdr)
            .header("Content-Type", "application/octet-stream")
            .body(probe_bytes.clone())
            .send()
            .await
        {
            if resp.status().is_success() {
                if let Ok(v) = resp.json::<Value>().await {
                    if v.get("sha256").and_then(Value::as_str) == Some(probe_sha.as_str()) {
                        // Verify GET works on descriptor url path or fallback prefix/<sha>.
                        let get_path = v
                            .get("url")
                            .and_then(Value::as_str)
                            .and_then(|u| u.find(&probe_sha).map(|_| {
                                if prefix.is_empty() { format!("/{probe_sha}") } else { format!("{prefix}/{probe_sha}") }
                            }))
                            .unwrap_or_else(|| format!("{prefix}/{probe_sha}"));
                        if let Ok(gr) = client.get(format!("{origin}{get_path}")).send().await {
                            if gr.status().is_success() {
                                if let Ok(bytes) = gr.bytes().await {
                                    if hex::encode(Sha256::digest(&bytes)) == probe_sha {
                                        chosen_prefix = Some(prefix);
                                        break;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    let Some(prefix) = chosen_prefix else {
        return RunReport::unsupported(label, stage, "http", "blossom_roundtrip", "no Blossom BUD-01/02 endpoint");
    };

    let next = Arc::new(AtomicUsize::new(0));
    let ok_n = Arc::new(AtomicU64::new(0));
    let errs = Arc::new(AtomicU64::new(0));
    let lats = Arc::new(Mutex::new(Vec::with_capacity(total_blobs)));
    let t0 = Instant::now();
    let dl = t0 + Duration::from_secs(max_secs.max(5));
    let mut handles = Vec::with_capacity(8);

    for w in 0..8 {
        let client = client.clone();
        let next = next.clone();
        let ok_n = ok_n.clone();
        let errs = errs.clone();
        let lats = lats.clone();
        let origin = origin.clone();
        let wsigner = Signer::derive(seed, "blossom", (w + 1) as u64);
        handles.push(tokio::spawn(async move {
            let mut local = Vec::with_capacity(16);
            loop {
                if Instant::now() >= dl && ok_n.load(Relaxed) >= 8 { break; }
                let idx = next.fetch_add(1, Relaxed);
                if idx >= total_blobs { break; }
                let mut data = vec![(idx & 0xff) as u8; 4096];
                data[..8].copy_from_slice(&(idx as u64).to_le_bytes());
                let sha = hex::encode(Sha256::digest(&data));
                let hdr = blossom_auth_header(&wsigner, "upload", &sha, now_unix());
                let rt = Instant::now();
                let up_res = client
                    .put(format!("{origin}{prefix}/upload"))
                    .header("Authorization", hdr)
                    .header("Content-Type", "application/octet-stream")
                    .body(data)
                    .send()
                    .await;
                let Ok(up) = up_res else { errs.fetch_add(1, Relaxed); continue; };
                if !up.status().is_success() { errs.fetch_add(1, Relaxed); continue; }
                let get_res = client.get(format!("{origin}{prefix}/{sha}")).send().await;
                let Ok(gr) = get_res else { errs.fetch_add(1, Relaxed); continue; };
                if !gr.status().is_success() { errs.fetch_add(1, Relaxed); continue; }
                if let Ok(b) = gr.bytes().await {
                    if hex::encode(Sha256::digest(&b)) == sha {
                        ok_n.fetch_add(1, Relaxed);
                        local.push(rt.elapsed().as_micros() as f64);
                        continue;
                    }
                }
                errs.fetch_add(1, Relaxed);
            }
            lats.lock().unwrap().extend(local);
        }));
    }
    for h in handles {
        let _ = h.await;
    }
    let dt = t0.elapsed().as_secs_f64().max(1e-6);
    let mut rep = RunReport::new(label, stage, "http", "blossom_roundtrip", 8);
    rep.ops = ok_n.load(Relaxed);
    rep.duration_s = dt;
    rep.ops_per_s = rep.ops as f64 / dt;
    rep.lat_us = std::mem::take(&mut *lats.lock().unwrap());
    rep.errors = errs.load(Relaxed);
    rep.detail.insert("endpoint_prefix".into(), serde_json::json!(if prefix.is_empty() { "/" } else { prefix }));
    rep.ok = rep.ops > 0 && rep.errors == 0;
    rep
}

// --- Top-Level Stage Orchestrators --------------------------------------------------------

pub struct StageArgs {
    pub label: String,
    pub ws_url: String,
    pub http_url: String,
    pub data_dir: std::path::PathBuf,
    pub manifest: Manifest,
    pub out_path: std::path::PathBuf,
    pub queries: u64,
    pub dup_count: usize,
    pub forged_count: usize,
    pub neg_sessions: usize,
    pub fanout_seconds: u64,
    pub idle_conns: usize,
    pub roundtrip_events: usize,
    pub workload_max_secs: u64,
    pub stage3_timeout_secs: u64,
}

fn load_manifest(data_dir: &Path, tag: &str) -> Result<Manifest, String> {
    let p = data_dir.join(format!("manifest-{tag}.json"));
    let txt = std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?;
    serde_json::from_str(&txt).map_err(|e| e.to_string())
}

pub fn load_manifest_by_tag(data_dir: &Path, tag: &str) -> Result<Manifest, String> {
    load_manifest(data_dir, tag)
}

pub async fn exec_stage1(a: StageArgs) -> Result<(), String> {
    File::create(&a.out_path).map_err(|e| format!("{}: {e}", a.out_path.display()))?;
    let (addr, _) = resolve_target(&a.ws_url).await?;
    let s1_path = a.data_dir.join(&a.manifest.stage1_file);
    let s1_lines = Arc::new(crate::dataset::load_jsonl_lines(&s1_path)?);
    let r_load = run_load(
        &a.label,
        "stage1",
        "ingest_10k",
        addr,
        &a.ws_url,
        s1_lines,
        8,
        64,
        LoadMode::Normal,
        a.stage3_timeout_secs.max(120),
    )
    .await;
    r_load.write_jsonl(&a.out_path)?;

    if r_load.ok {
        let ds = Dataset::from_files(&[s1_path])?;
        let pool = build_query_pool(&ds, "sentinel_read", 64, a.manifest.opts.seed + 100);
        let rq = run_query_workload(
            &a.label,
            "stage1",
            "qps_10k",
            addr,
            &a.ws_url,
            pool,
            8,
            a.queries,
            a.workload_max_secs,
            None,
            16,
        )
        .await;
        rq.write_jsonl(&a.out_path)?;
    }
    Ok(())
}

pub async fn exec_stage2(a: StageArgs) -> Result<(), String> {
    let (addr, _) = resolve_target(&a.ws_url).await?;
    let s1_path = a.data_dir.join(&a.manifest.stage1_file);
    let s2_bulk_path = a.data_dir.join(&a.manifest.stage2_bulk_file);
    let s2_burst_path = a.data_dir.join(&a.manifest.stage2_burst_file);
    let wraps_path = a.data_dir.join(&a.manifest.wraps_file);

    let s2_bulk_lines = Arc::new(crate::dataset::load_jsonl_lines(&s2_bulk_path)?);
    let s2_burst_lines = Arc::new(crate::dataset::load_jsonl_lines(&s2_burst_path)?);

    // 1. Public bulk ingest + burst ingest + duplicates + forged dup
    let r_ingest = run_load(
        &a.label,
        "stage2",
        "ingest",
        addr,
        &a.ws_url,
        s2_bulk_lines.clone(),
        8,
        64,
        LoadMode::Normal,
        600,
    )
    .await;
    r_ingest.write_jsonl(&a.out_path)?;

    let accepted_any_public = r_ingest
        .detail
        .get("ok_true")
        .and_then(Value::as_u64)
        .unwrap_or(0)
        > 0;

    let r_burst = if accepted_any_public {
        run_load(
            &a.label,
            "stage2",
            "ingest_burst",
            addr,
            &a.ws_url,
            s2_burst_lines.clone(),
            8,
            64,
            LoadMode::BurstAck,
            600,
        )
        .await
    } else {
        RunReport::unsupported(&a.label, "stage2", "load", "ingest_burst", "public ingest refused")
    };
    r_burst.write_jsonl(&a.out_path)?;

    let s1_lines = Arc::new(crate::dataset::load_jsonl_lines(&s1_path)?);
    let dup_n = a.dup_count.min(s2_bulk_lines.len());
    let dup_lines = Arc::new(s2_bulk_lines[..dup_n].to_vec());
    let r_dup = if accepted_any_public {
        run_load(
            &a.label,
            "stage2",
            "ingest_dup",
            addr,
            &a.ws_url,
            dup_lines,
            8,
            64,
            LoadMode::Duplicates,
            300,
        )
        .await
    } else {
        RunReport::unsupported(&a.label, "stage2", "load", "ingest_dup", "public ingest refused")
    };
    r_dup.write_jsonl(&a.out_path)?;

    let forged_vec: Vec<String> = s1_lines
        .iter()
        .filter(|l| {
            serde_json::from_str::<Value>(l)
                .ok()
                .and_then(|v| v.get("kind").and_then(Value::as_u64))
                .is_some_and(|k| k == 1 || k == 7)
        })
        .take(a.forged_count)
        .cloned()
        .collect();
    let forged_lines = Arc::new(if forged_vec.is_empty() {
        s1_lines[..a.forged_count.min(s1_lines.len())].to_vec()
    } else {
        forged_vec
    });
    let r_forged = if accepted_any_public {
        run_forged_dup(&a.label, "stage2", addr, &a.ws_url, forged_lines, 4, 120).await
    } else {
        let mut r = RunReport::new(&a.label, "stage2", "load", "forged_dup", 4);
        r.ok = false;
        r.detail.insert("sent".into(), serde_json::json!(0));
        r.detail.insert("acked".into(), serde_json::json!(0));
        r.detail.insert("accepted_forged".into(), serde_json::json!(0));
        r
    };
    r_forged.write_jsonl(&a.out_path)?;

    // Build 40k public ground-truth Dataset (even if partial refusal like wisp, so reads expose mismatches!).
    let ds_pub = Dataset::from_files(&[&s1_path, &s2_bulk_path, &s2_burst_path])?;

    if accepted_any_public {
        for w in [
            "latest_1", "latest_100", "latest_500", "home_feed", "mentions", "thread",
            "author", "kind", "author_kind", "tag", "time_window",
            "exact_id", "exact_ids_100", "miss", "multi_filter",
        ] {
            let pool = build_query_pool(&ds_pub, w, 64, a.manifest.opts.seed);
            let mut rq = run_query_workload(
                &a.label,
                "stage2",
                w,
                addr,
                &a.ws_url,
                pool,
                8,
                a.queries,
                a.workload_max_secs,
                None,
                16,
            )
            .await;
            rq.command = "query".into();
            rq.write_jsonl(&a.out_path)?;
        }

        // 50k sentinel read + wide_filter
        let s50_pool = build_query_pool(&ds_pub, "sentinel_read", 64, a.manifest.opts.seed + 200);
        let r50 = run_query_workload(
            &a.label,
            "stage2",
            "qps_50k",
            addr,
            &a.ws_url,
            s50_pool,
            8,
            a.queries,
            a.workload_max_secs,
            None,
            16,
        )
        .await;
        r50.write_jsonl(&a.out_path)?;

        let wf_pool = build_query_pool(&ds_pub, "wide_filter", 1, a.manifest.opts.seed);
        let rwf = run_query_workload(
            &a.label,
            "stage2",
            "wide_filter",
            addr,
            &a.ws_url,
            wf_pool,
            8,
            100.min(a.queries),
            a.workload_max_secs,
            None,
            4,
        )
        .await;
        rwf.write_jsonl(&a.out_path)?;

        // NIP-50 Search probe + 3 search workloads
        match probe_search_support(addr, &a.ws_url).await {
            Err(why) => {
                for sw in ["search_term", "search_phrase", "search_scoped"] {
                    RunReport::unsupported(&a.label, "stage2", "search", sw, &why)
                        .write_jsonl(&a.out_path)?;
                }
            }
            Ok(()) => {
                for sw in ["search_term", "search_phrase", "search_scoped"] {
                    let sp = build_query_pool(&ds_pub, sw, 64, a.manifest.opts.seed);
                    let mut rs = run_query_workload(
                        &a.label,
                        "stage2",
                        sw,
                        addr,
                        &a.ws_url,
                        sp,
                        8,
                        a.queries,
                        a.workload_max_secs,
                        None,
                        8,
                    )
                    .await;
                    rs.command = "search".into();
                    rs.write_jsonl(&a.out_path)?;
                }
            }
        }
    }

    // 2. Gift wraps + NIP-42 mailbox reads
    let wraps_lines = Arc::new(crate::dataset::load_jsonl_lines(&wraps_path)?);
    let r_wraps = run_load(
        &a.label,
        "stage2",
        "ingest_wraps",
        addr,
        &a.ws_url,
        wraps_lines,
        8,
        64,
        LoadMode::Normal,
        300,
    )
    .await;
    r_wraps.write_jsonl(&a.out_path)?;

    let ds_all = Dataset::from_files(&[&s1_path, &s2_bulk_path, &s2_burst_path, &wraps_path])?;
    let mut recip_keys = HashMap::new();
    for i in 0..a.manifest.opts.recipients {
        let s = Signer::derive(a.manifest.opts.seed, "recipient", i as u64);
        recip_keys.insert(s.pk, s);
    }
    if r_wraps.detail.get("ok_true").and_then(Value::as_u64).unwrap_or(0) > 0 {
        for pw in ["dm_inbox", "dm_catchup", "dm_ids", "concord_page", "concord_paging", "count"] {
            let pp = build_query_pool(&ds_all, pw, 64, a.manifest.opts.seed);
            let mut rp = run_query_workload(
                &a.label,
                "stage2",
                pw,
                addr,
                &a.ws_url,
                pp,
                8,
                a.queries,
                a.workload_max_secs,
                Some(&recip_keys),
                8,
            )
            .await;
            rp.command = "private".into();
            rp.write_jsonl(&a.out_path)?;
        }
    }

    // NIP-70 & NIP-62 (isolated synthetic keys!)
    run_nip70_protected(&a.label, "stage2", addr, &a.ws_url, a.manifest.opts.seed, 100, a.workload_max_secs)
        .await
        .write_jsonl(&a.out_path)?;
    run_nip62_vanish(&a.label, "stage2", addr, &a.ws_url, a.manifest.opts.seed)
        .await
        .write_jsonl(&a.out_path)?;

    // 3. NIP-77 Negentropy & Stage 2B Lifecycle/Contention/Live (only when public events exist)
    if accepted_any_public {
        run_negentropy(
            &a.label,
            "stage2",
            "neg_light_90",
            addr,
            &a.ws_url,
            &ds_pub,
            false,
            a.neg_sessions,
            8,
            a.workload_max_secs * 2,
        )
        .await
        .write_jsonl(&a.out_path)?;

        run_negentropy(
            &a.label,
            "stage2",
            "neg_heavy_90",
            addr,
            &a.ws_url,
            &ds_pub,
            true,
            (a.neg_sessions / 5).max(2),
            4,
            a.workload_max_secs * 2,
        )
        .await
        .write_jsonl(&a.out_path)?;

        run_replaceable_churn(&a.label, "stage2", addr, &a.ws_url, a.manifest.opts.seed, 8, 25)
            .await
            .write_jsonl(&a.out_path)?;
        run_ephemeral_fanout(&a.label, "stage2", addr, &a.ws_url, a.manifest.opts.seed)
            .await
            .write_jsonl(&a.out_path)?;
        run_nip09_delete(&a.label, "stage2", addr, &a.ws_url, a.manifest.opts.seed)
            .await
            .write_jsonl(&a.out_path)?;
        run_nip40_expiry(&a.label, "stage2", addr, &a.ws_url, a.manifest.opts.seed)
            .await
            .write_jsonl(&a.out_path)?;

        let (sq, sp) = run_social_storm(
            &a.label,
            "stage2",
            addr,
            &a.ws_url,
            &ds_pub,
            a.manifest.opts.seed,
            a.fanout_seconds,
        )
        .await;
        sq.write_jsonl(&a.out_path)?;
        sp.write_jsonl(&a.out_path)?;

        run_fanout(
            &a.label,
            "stage2",
            "fanout",
            addr,
            &a.ws_url,
            a.manifest.opts.seed,
            1000,
            4,
            2000,
            a.fanout_seconds,
            0,
            "main",
        )
        .await
        .write_jsonl(&a.out_path)?;

        run_fanout(
            &a.label,
            "stage2",
            "slow_consumer_p99",
            addr,
            &a.ws_url,
            a.manifest.opts.seed,
            200,
            4,
            1500,
            a.fanout_seconds.min(4).max(3),
            50,
            "sc",
        )
        .await
        .write_jsonl(&a.out_path)?;

        run_roundtrip_w1(
            &a.label,
            "stage2",
            "write_roundtrip",
            addr,
            &a.ws_url,
            a.manifest.opts.seed,
            a.roundtrip_events,
            8,
            a.workload_max_secs * 2,
        )
        .await
        .write_jsonl(&a.out_path)?;
    }

    // 4. Universal Connection Resilience + HTTP / Blossom Co-Tenancy
    run_idle(&a.label, "stage2", addr, &a.ws_url, a.manifest.opts.seed, a.idle_conns, 10)
        .await
        .write_jsonl(&a.out_path)?;
    run_http_nip11_under_load(
        &a.label,
        "stage2",
        addr,
        &a.ws_url,
        &a.http_url,
        &ds_pub,
        a.manifest.opts.seed,
        400,
        a.workload_max_secs,
    )
    .await
    .write_jsonl(&a.out_path)?;
    run_blossom_roundtrip(
        &a.label,
        "stage2",
        &a.http_url,
        a.manifest.opts.seed,
        100,
        a.workload_max_secs * 2,
    )
    .await
    .write_jsonl(&a.out_path)?;

    Ok(())
}

pub async fn exec_stage3(a: StageArgs) -> Result<(), String> {
    let (addr, _) = resolve_target(&a.ws_url).await?;
    let s1_path = a.data_dir.join(&a.manifest.stage1_file);
    let s2_bulk_path = a.data_dir.join(&a.manifest.stage2_bulk_file);
    let s2_burst_path = a.data_dir.join(&a.manifest.stage2_burst_file);
    let s3_path = a.data_dir.join(&a.manifest.stage3_file);

    let s3_lines = Arc::new(crate::dataset::load_jsonl_lines(&s3_path)?);
    let r_load = run_load(
        &a.label,
        "stage3",
        "scale_ingest_200k",
        addr,
        &a.ws_url,
        s3_lines,
        8,
        64,
        LoadMode::Normal,
        a.stage3_timeout_secs,
    )
    .await;
    r_load.write_jsonl(&a.out_path)?;

    if !r_load.ok {
        let mut skip_q = RunReport::new(&a.label, "stage3", "scale", "scale_read_200k", 8);
        skip_q.ok = false;
        skip_q.detail.insert(
            "reason".into(),
            Value::String(if r_load.detail.get("timeout").is_some() {
                "stage3_timeout".into()
            } else {
                "stage3_refused".into()
            }),
        );
        skip_q.write_jsonl(&a.out_path)?;
        return Ok(());
    }

    let ds_200k = Dataset::from_files(&[&s1_path, &s2_bulk_path, &s2_burst_path, &s3_path])?;
    let pool = build_query_pool(&ds_200k, "sentinel_read", 64, a.manifest.opts.seed + 300);
    let mut rq = run_query_workload(
        &a.label,
        "stage3",
        "scale_read_200k",
        addr,
        &a.ws_url,
        pool,
        8,
        a.queries,
        a.workload_max_secs,
        None,
        16,
    )
    .await;
    rq.command = "scale".into();
    rq.write_jsonl(&a.out_path)?;
    Ok(())
}

pub async fn exec_crash_load(
    label: &str,
    ws_url: &str,
    crash_file: &Path,
    out_path: &Path,
) -> Result<(), String> {
    let (addr, _) = resolve_target(ws_url).await?;
    let lines = Arc::new(crate::dataset::load_jsonl_lines(crash_file)?);
    let r = run_load(label, "crash", "crash_load", addr, ws_url, lines, 1, 1, LoadMode::Normal, 30).await;
    r.write_jsonl(out_path)
}

pub async fn exec_crash_verify(
    label: &str,
    ws_url: &str,
    crash_file: &Path,
    out_path: &Path,
) -> Result<(), String> {
    let (addr, _) = resolve_target(ws_url).await?;
    let ds = Dataset::from_files(&[crash_file])?;
    let ids: Vec<[u8; 32]> = ds.events.iter().map(|e| e.id).collect();
    let mut c = WsConn::connect(addr, ws_url, None).await?;
    let f = FilterSpec { ids: ids.clone(), limit: Some(ids.len()), ..Default::default() };
    let msg = format!("[\"REQ\",\"cp\",{}]", f.to_json());
    let t0 = Instant::now();
    c.send_text(&msg).await?;
    let mut got = Vec::new();
    loop {
        let txt = c.recv_text(Duration::from_secs(5)).await.map_err(|e| e.to_string())?;
        let v: Value = serde_json::from_str(&txt).map_err(|_| "bad json".to_owned())?;
        let Some(arr) = v.as_array() else { continue };
        match arr.first().and_then(Value::as_str) {
            Some("EVENT") if arr.get(1).and_then(Value::as_str) == Some("cp") => {
                if let Some(id_hex) = arr.get(2).and_then(|o| o.get("id")).and_then(Value::as_str) {
                    if id_hex.len() == 64 {
                        let mut b = [0u8; 32];
                        if hex::decode_to_slice(id_hex, &mut b).is_ok() {
                            got.push(b);
                        }
                    }
                }
            }
            Some("EOSE") if arr.get(1).and_then(Value::as_str) == Some("cp") => break,
            Some("CLOSED") => return Err("crash verify closed".into()),
            _ => {}
        }
    }
    let dt = t0.elapsed();
    let exp_set: HashSet<[u8; 32]> = ids.iter().copied().collect();
    let got_set: HashSet<[u8; 32]> = got.iter().copied().collect();
    let set_mis = if exp_set != got_set { 1 } else { 0 };
    let mut rep = RunReport::new(label, "crash", "crash", "crash_verify", 1);
    rep.ops = 1;
    rep.duration_s = dt.as_secs_f64();
    rep.ops_per_s = 1.0 / dt.as_secs_f64().max(1e-6);
    rep.mismatches = set_mis;
    rep.detail.insert("events_expected".into(), serde_json::json!(ids.len()));
    rep.detail.insert("events_returned".into(), serde_json::json!(got_set.len()));
    rep.detail.insert("set_mismatch".into(), serde_json::json!(set_mis));
    rep.ok = set_mis == 0 && got_set.len() == ids.len();
    rep.write_jsonl(out_path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dataset::{generate_all, GenOpts, BASE_TS};

    #[test]
    fn exact_ids_100_asks_for_all_32_events_in_small_dataset() {
        let dir = std::env::temp_dir().join("nostr_bench_rs_test_exact32");
        let _ = std::fs::remove_dir_all(&dir);
        let opts = GenOpts {
            seed: 42,
            base_ts: BASE_TS,
            stage1_public: 32,
            stage2_public: 32,
            wraps: 0,
            stage3_public_delta: 0,
            recipients: 4,
            planes: 2,
            authors: 8,
            crash_events: 32,
            tag: "cp32".into(),
        };
        let m = generate_all(&dir, &opts).unwrap();
        let ds = Dataset::from_files(&[dir.join(&m.crash_file)]).unwrap();
        assert_eq!(ds.public_indices.len(), 32);

        let pool = build_query_pool(&ds, "exact_ids_100", 4, 99);
        assert_eq!(pool.len(), 4);
        match &pool[0].steps[0] {
            StepKind::Req { filter_json, expected_ids, .. } => {
                assert_eq!(expected_ids.len(), 32);
                let v: Value = serde_json::from_str(filter_json).unwrap();
                assert_eq!(v["ids"].as_array().unwrap().len(), 32);
                assert_eq!(v["limit"].as_u64(), Some(100));
            }
            _ => panic!("expected Req step"),
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn forged_dup_sig_checker_detects_tampered_stored_signature() {
        let s = Signer::derive(7, "forged_test", 1);
        let ev = s.sign(BASE_TS, 1, vec![], "hello");
        let forged = corrupt_sig_line(&ev.raw_json);
        let (targets, ids) = extract_forged_targets(std::slice::from_ref(&ev.raw_json));
        assert_eq!(ids, vec![ev.id]);

        let mut ok_returned = HashMap::new();
        ok_returned.insert(ev.id_hex.clone(), ev.sig_hex.clone());
        assert_eq!(evaluate_forged_stored_sigs(&targets, &ok_returned), (0, 0));

        let forged_val: Value = serde_json::from_str(&forged).unwrap();
        let mut tampered_returned = HashMap::new();
        tampered_returned.insert(
            ev.id_hex.clone(),
            forged_val["sig"].as_str().unwrap().to_owned(),
        );
        assert_eq!(evaluate_forged_stored_sigs(&targets, &tampered_returned), (1, 0));
    }
}
