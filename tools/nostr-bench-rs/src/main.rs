mod crypto;
mod dataset;
mod negentropy;
mod rng;
mod workloads;
mod ws;

use dataset::{generate_all, GenOpts};
use std::collections::HashMap;
use std::path::PathBuf;
use workloads::{
    exec_crash_load, exec_crash_verify, exec_stage1, exec_stage2, exec_stage3, load_manifest_by_tag,
    StageArgs,
};

fn parse_args(args: &[String]) -> (Vec<String>, HashMap<String, String>) {
    let mut pos = Vec::new();
    let mut kv = HashMap::new();
    let mut i = 0;
    while i < args.len() {
        if let Some(k) = args[i].strip_prefix("--") {
            let v = args.get(i + 1).cloned().unwrap_or_default();
            kv.insert(k.to_owned(), v);
            i += 2;
        } else {
            pos.push(args[i].clone());
            i += 1;
        }
    }
    (pos, kv)
}

fn get_u64(kv: &HashMap<String, String>, k: &str, def: u64) -> u64 {
    kv.get(k).and_then(|v| v.parse().ok()).unwrap_or(def)
}

fn get_usize(kv: &HashMap<String, String>, k: &str, def: usize) -> usize {
    kv.get(k).and_then(|v| v.parse().ok()).unwrap_or(def)
}

fn build_stage_args(kv: &HashMap<String, String>) -> Result<StageArgs, String> {
    let data_dir = PathBuf::from(kv.get("data-dir").map(String::as_str).unwrap_or("/data"));
    let tag = kv.get("tag").ok_or("missing --tag")?;
    let manifest = load_manifest_by_tag(&data_dir, tag)?;
    let ws_url = kv.get("url").ok_or("missing --url")?.clone();
    let http_url = kv
        .get("http-url")
        .cloned()
        .unwrap_or_else(|| ws_url.replacen("ws://", "http://", 1));
    Ok(StageArgs {
        label: kv.get("label").cloned().unwrap_or_else(|| "relay".into()),
        ws_url,
        http_url,
        data_dir,
        manifest,
        out_path: PathBuf::from(kv.get("out").map(String::as_str).unwrap_or("/out/bench.jsonl")),
        queries: get_u64(kv, "queries", 400),
        dup_count: get_usize(kv, "dup-count", 5000),
        forged_count: get_usize(kv, "forged-count", 64),
        neg_sessions: get_usize(kv, "neg-sessions", 40),
        fanout_seconds: get_u64(kv, "fanout-seconds", 5),
        idle_conns: get_usize(kv, "idle-conns", 1000),
        roundtrip_events: get_usize(kv, "roundtrip-events", 2000),
        workload_max_secs: get_u64(kv, "workload-max-secs", 8),
        stage3_timeout_secs: get_u64(kv, "load-timeout-secs", 90),
    })
}

#[tokio::main]
async fn main() {
    let raw: Vec<String> = std::env::args().skip(1).collect();
    if raw.is_empty() {
        eprintln!("usage: nostr-bench-rs <gen|run-stage1|run-stage2|run-stage3|crash-load|crash-verify> ...");
        std::process::exit(2);
    }
    let cmd = raw[0].as_str();
    let (_, kv) = parse_args(&raw[1..]);

    let res = match cmd {
        "gen" => {
            let out_dir = PathBuf::from(kv.get("out-dir").map(String::as_str).unwrap_or("/data"));
            let tag = kv.get("tag").cloned().unwrap_or_else(|| "v3".into());
            let default_base = ws::now_unix().saturating_sub(3_000_000) / 86_400 * 86_400;
            let opts = GenOpts {
                seed: get_u64(&kv, "seed", 1),
                base_ts: get_u64(&kv, "base-ts", default_base),
                stage1_public: get_u64(&kv, "stage1-public", 10_000),
                stage2_public: get_u64(&kv, "stage2-public", 40_000),
                wraps: get_u64(&kv, "wraps", 10_000),
                stage3_public_delta: get_u64(&kv, "stage3-public-delta", 150_000),
                recipients: get_usize(&kv, "recipients", 2000),
                planes: get_usize(&kv, "planes", 400),
                authors: get_usize(&kv, "authors", 2500),
                crash_events: get_usize(&kv, "crash-events", 32),
                tag,
            };
            generate_all(&out_dir, &opts).map(|m| {
                println!("generated manifest-{}", m.opts.tag);
            })
        }
        "run-stage1" => match build_stage_args(&kv) {
            Ok(a) => exec_stage1(a).await,
            Err(e) => Err(e),
        },
        "run-stage2" => match build_stage_args(&kv) {
            Ok(a) => exec_stage2(a).await,
            Err(e) => Err(e),
        },
        "run-stage3" => match build_stage_args(&kv) {
            Ok(a) => exec_stage3(a).await,
            Err(e) => Err(e),
        },
        "crash-load" => {
            let data_dir = PathBuf::from(kv.get("data-dir").map(String::as_str).unwrap_or("/data"));
            let tag = kv.get("tag").map(String::as_str).unwrap_or("v3");
            let label = kv.get("label").map(String::as_str).unwrap_or("relay");
            let url = kv.get("url").map(String::as_str).unwrap_or("ws://relay:7777/");
            let out = PathBuf::from(kv.get("out").map(String::as_str).unwrap_or("/out/crash-load.jsonl"));
            match load_manifest_by_tag(&data_dir, tag) {
                Ok(m) => exec_crash_load(label, url, &data_dir.join(m.crash_file), &out).await,
                Err(e) => Err(e),
            }
        }
        "crash-verify" => {
            let data_dir = PathBuf::from(kv.get("data-dir").map(String::as_str).unwrap_or("/data"));
            let tag = kv.get("tag").map(String::as_str).unwrap_or("v3");
            let label = kv.get("label").map(String::as_str).unwrap_or("relay");
            let url = kv.get("url").map(String::as_str).unwrap_or("ws://relay:7777/");
            let out = PathBuf::from(kv.get("out").map(String::as_str).unwrap_or("/out/crash-query.jsonl"));
            match load_manifest_by_tag(&data_dir, tag) {
                Ok(m) => exec_crash_verify(label, url, &data_dir.join(m.crash_file), &out).await,
                Err(e) => Err(e),
            }
        }
        other => Err(format!("unknown subcommand: {other}")),
    };

    if let Err(e) = res {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}
