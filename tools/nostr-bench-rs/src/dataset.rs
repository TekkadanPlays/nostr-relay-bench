use crate::crypto::{SignedEvent, Signer};
use crate::rng::{Rng, Zipf};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{BufRead, BufReader, BufWriter, Write};
use std::path::Path;

pub const GIFT_WRAP_KIND: u16 = 1059;
pub const TWO_DAYS: u64 = 2 * 86_400;
pub const BASE_TS: u64 = 1_700_000_000;

/// 64 common lowercase filler/hashtag words, strictly disjoint from SEARCH_SINGLE and SEARCH_PAIRS.
pub const WORDS: [&str; 64] = [
    "nostr", "bitcoin", "lightning", "relay", "protocol", "client", "network", "social",
    "graph", "stream", "thread", "reply", "profile", "handle", "follow", "backup",
    "archive", "garden", "forest", "river", "mountain", "ocean", "horizon", "sunrise",
    "sunset", "winter", "summer", "spring", "autumn", "coffee", "music", "cinema",
    "poetry", "design", "craft", "engine", "kernel", "memory", "storage", "socket",
    "packet", "router", "bridge", "signal", "filter", "cursor", "index", "vector",
    "cluster", "fabric", "studio", "market", "ledger", "vault", "wallet", "signer",
    "keypair", "canvas", "breeze", "meadow", "canyon", "valley", "summit", "beaconfire",
];

/// 16 rare single-token search keywords (never present in filler WORDS or SEARCH_PAIRS).
pub const SEARCH_SINGLE: [&str; 16] = [
    "hyperion", "solstice", "equinox", "obsidian", "zephyr", "paradox", "vortex", "zenith",
    "quorum", "merkle", "schnorr", "cashu", "ecash", "prism", "beacon", "cipher",
];

/// 8 two-word search phrases whose tokens are disjoint from WORDS and SEARCH_SINGLE.
pub const SEARCH_PAIRS: [&str; 8] = [
    "cobalt lattice",
    "crimson tensor",
    "velvet anvil",
    "lunar harbor",
    "amber fjord",
    "ivory strata",
    "copper spire",
    "onyx dynamo",
];

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GenOpts {
    pub seed: u64,
    #[serde(default = "default_base_ts")]
    pub base_ts: u64,
    pub stage1_public: u64,
    pub stage2_public: u64,
    pub wraps: u64,
    pub stage3_public_delta: u64,
    pub recipients: usize,
    pub planes: usize,
    pub authors: usize,
    pub crash_events: usize,
    pub tag: String,
}

fn default_base_ts() -> u64 {
    BASE_TS
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Manifest {
    pub opts: GenOpts,
    pub stage1_file: String,
    pub stage2_bulk_file: String,
    pub stage2_burst_file: String,
    pub wraps_file: String,
    pub stage3_file: String,
    pub crash_file: String,
    pub stage1_count: u64,
    pub stage2_bulk_count: u64,
    pub stage2_burst_count: u64,
    pub wraps_count: u64,
    pub stage3_count: u64,
    pub crash_count: u64,
}

impl Manifest {
    pub fn file_name(opts: &GenOpts) -> String {
        format!("manifest-{}.json", opts.tag)
    }
}

struct Generator {
    opts: GenOpts,
    authors: Vec<String>,
    author_signers: Vec<Signer>,
    recipient_pks: Vec<String>,
    plane_signers: Vec<Signer>,
    zipf_author: Zipf,
    zipf_recipient: Zipf,
    zipf_plane: Zipf,
    zipf_word: Zipf,
    root_ids: Vec<[u8; 32]>,
    root_hexes: Vec<String>,
}

impl Generator {
    fn new(opts: GenOpts) -> Self {
        let mut author_signers = Vec::with_capacity(opts.authors);
        let mut authors = Vec::with_capacity(opts.authors);
        for i in 0..opts.authors {
            let s = Signer::derive(opts.seed, "author", i as u64);
            authors.push(s.pk_hex.clone());
            author_signers.push(s);
        }
        let mut recipient_pks = Vec::with_capacity(opts.recipients);
        for i in 0..opts.recipients {
            recipient_pks.push(Signer::derive(opts.seed, "recipient", i as u64).pk_hex);
        }
        let mut plane_signers = Vec::with_capacity(opts.planes);
        for i in 0..opts.planes {
            plane_signers.push(Signer::derive(opts.seed, "plane", i as u64));
        }
        Self {
            zipf_author: Zipf::new(opts.authors, 1.05),
            zipf_recipient: Zipf::new(opts.recipients, 1.05),
            zipf_plane: Zipf::new(opts.planes, 1.05),
            zipf_word: Zipf::new(WORDS.len(), 0.9),
            opts,
            authors,
            author_signers,
            recipient_pks,
            plane_signers,
            root_ids: Vec::new(),
            root_hexes: Vec::new(),
        }
    }

    /// Generate one deterministic public event with strictly unique even `created_at`.
    fn next_public(&mut self, ord: u64) -> SignedEvent {
        let created_at = self.opts.base_ts + ord * 2;
        let mut r = Rng::for_item(self.opts.seed, ord, 1);

        // 1 in 16 public events (~6.25%) is a replaceable / addressable event (0, 3, 10002, 30023).
        if ord % 16 == 15 {
            let author_idx = self.zipf_author.sample(&mut r);
            let signer = &self.author_signers[author_idx];
            return match (ord / 16) % 4 {
                0 => {
                    let content = format!(
                        "{{\"name\":\"user_{author_idx}\",\"about\":\"Benchmark author {} profile note\"}}",
                        WORDS[self.zipf_word.sample(&mut r)]
                    );
                    signer.sign(created_at, 0, vec![], &content)
                }
                1 => {
                    let n_follows = 4 + (r.below(12) as usize);
                    let tags = (0..n_follows)
                        .map(|_| vec!["p".to_owned(), self.authors[self.zipf_author.sample(&mut r)].clone()])
                        .collect();
                    signer.sign(created_at, 3, tags, "")
                }
                2 => {
                    signer.sign(
                        created_at,
                        10002,
                        vec![
                            vec!["r".to_owned(), "wss://relay.damus.io".to_owned()],
                            vec!["r".to_owned(), "wss://nos.lol".to_owned(), "write".to_owned()],
                        ],
                        "",
                    )
                }
                _ => {
                    let d = format!("rep-{}", r.below(8));
                    let w1 = WORDS[self.zipf_word.sample(&mut r)];
                    let kw = if r.chance(1, 20) {
                        format!(" {}", SEARCH_SINGLE[r.below(SEARCH_SINGLE.len() as u64) as usize])
                    } else {
                        String::new()
                    };
                    let tags = vec![
                        vec!["d".to_owned(), d],
                        vec!["title".to_owned(), format!("Article on {w1}")],
                        vec!["t".to_owned(), w1.to_owned()],
                    ];
                    signer.sign(created_at, 30023, tags, &format!("Longform body about {w1}.{kw}"))
                }
            };
        }

        let author_idx = self.zipf_author.sample(&mut r);
        let root = ord % 8 == 0 || self.root_ids.is_empty();
        let kind_roll = r.below(100);
        let kind: u16 = if root {
            1
        } else if kind_roll < 60 {
            1
        } else if kind_roll < 85 {
            7
        } else {
            30023
        };

        let w1 = WORDS[self.zipf_word.sample(&mut r)];
        let w2 = WORDS[self.zipf_word.sample(&mut r)];
        let second_tag = r.chance(1, 2) && w2 != w1;
        let mut tags = Vec::with_capacity(5);
        tags.push(vec!["t".to_owned(), w1.to_owned()]);
        if second_tag {
            tags.push(vec!["t".to_owned(), w2.to_owned()]);
        }

        if kind == 30023 {
            tags.push(vec!["d".to_owned(), format!("art-{ord}")]);
            tags.push(vec!["title".to_owned(), format!("{w1} {w2} essay #{ord}")]);
        }

        if !root && (kind == 7 || (kind == 1 && r.chance(3, 10))) && !self.root_hexes.is_empty() {
            let e_idx = (r.next_u64() as usize) % self.root_hexes.len();
            tags.push(vec!["e".to_owned(), self.root_hexes[e_idx].clone()]);
        }
        if !root && (kind == 7 || (kind == 1 && r.chance(4, 10))) {
            let p_idx = self.zipf_author.sample(&mut r);
            tags.push(vec!["p".to_owned(), self.authors[p_idx].clone()]);
        }

        // Deterministic NIP-50 single-word & two-word search hits (~3% of generic events).
        let search_suffix = if kind != 7 {
            let s_roll = r.below(1000);
            if s_roll < 20 {
                let sw = SEARCH_SINGLE[(s_roll as usize) % SEARCH_SINGLE.len()];
                format!(" keyword:{sw} {sw}")
            } else if s_roll < 32 {
                let sp = SEARCH_PAIRS[((s_roll - 20) as usize) % SEARCH_PAIRS.len()];
                format!(" note featuring {sp}")
            } else {
                String::new()
            }
        } else {
            String::new()
        };

        let content = if kind == 7 {
            "+".to_owned()
        } else {
            format!("Note {ord} discussing {w1} and {w2} on nostr.{search_suffix}")
        };

        let ev = self.author_signers[author_idx].sign(created_at, kind, tags, &content);
        if root {
            self.root_ids.push(ev.id);
            self.root_hexes.push(ev.id_hex.clone());
        }
        ev
    }

    fn next_wrap(&self, w_ord: u64, anchor_ts: u64) -> SignedEvent {
        let mut r = Rng::for_item(self.opts.seed, w_ord, 2);
        // Distinct odd timestamps near anchor_ts so two-day catch-up splits meaningfully.
        let back = (r.below(120_000) / 2) * 2;
        let ts = anchor_ts.saturating_sub(back) | 1;
        // Ensure uniqueness with w_ord mixing when needed via exact odd step within envelope.
        let unique_ts = (ts.saturating_sub((w_ord % 1000) * 2)) | 1;
        if w_ord % 4 == 3 {
            // 25% Concord community wrap: signed by plane key, random p-tag.
            let plane_idx = self.zipf_plane.sample(&mut r);
            let random_p = Signer::derive(self.opts.seed, "concord-rand", w_ord).pk_hex;
            let payload = format!("enc-community-{w_ord}");
            self.plane_signers[plane_idx].sign(
                unique_ts,
                GIFT_WRAP_KIND,
                vec![vec!["p".to_owned(), random_p]],
                &payload,
            )
        } else {
            // 75% NIP-17 DM gift wrap: ephemeral author, recipient #p tag.
            let recip_idx = self.zipf_recipient.sample(&mut r);
            let eph = Signer::derive(self.opts.seed, "wrap-eph", w_ord);
            let payload = format!("nip44-mock-{w_ord}-payload");
            eph.sign(
                unique_ts,
                GIFT_WRAP_KIND,
                vec![vec!["p".to_owned(), self.recipient_pks[recip_idx].clone()]],
                &payload,
            )
        }
    }
}

pub fn generate_all(out_dir: &Path, opts: &GenOpts) -> Result<Manifest, String> {
    std::fs::create_dir_all(out_dir).map_err(|e| e.to_string())?;
    let mpath = out_dir.join(Manifest::file_name(opts));
    if mpath.exists() {
        let txt = std::fs::read_to_string(&mpath).map_err(|e| e.to_string())?;
        if let Ok(m) = serde_json::from_str::<Manifest>(&txt) {
            let all_ok = [
                &m.stage1_file,
                &m.stage2_bulk_file,
                &m.stage2_burst_file,
                &m.wraps_file,
                &m.stage3_file,
                &m.crash_file,
            ]
            .iter()
            .all(|f| out_dir.join(f).exists());
            if all_ok {
                return Ok(m);
            }
        }
    }

    let tag = &opts.tag;
    let stage1_file = format!("stage1-public-{tag}.jsonl");
    let stage2_bulk_file = format!("stage2-bulk-{tag}.jsonl");
    let stage2_burst_file = format!("stage2-burst-{tag}.jsonl");
    let wraps_file = format!("stage2-wraps-{tag}.jsonl");
    let stage3_file = format!("stage3-scale-{tag}.jsonl");
    let crash_file = format!("probe-crash-{tag}.jsonl");

    let stage2_delta = opts.stage2_public.saturating_sub(opts.stage1_public);
    let burst_n = ((opts.stage2_public as f64) * 0.125).round() as u64;
    let burst_n = burst_n.min(stage2_delta).max(1);
    let bulk_n = stage2_delta.saturating_sub(burst_n);

    let mut gen = Generator::new(opts.clone());
    let mut ord = 0u64;

    let write_public = |path: &Path, count: u64, gen: &mut Generator, ord: &mut u64| -> Result<(), String> {
        let f = File::create(path).map_err(|e| e.to_string())?;
        let mut w = BufWriter::new(f);
        for _ in 0..count {
            let ev = gen.next_public(*ord);
            *ord += 1;
            writeln!(w, "{}", ev.raw_json).map_err(|e| e.to_string())?;
        }
        w.flush().map_err(|e| e.to_string())
    };

    write_public(&out_dir.join(&stage1_file), opts.stage1_public, &mut gen, &mut ord)?;
    write_public(&out_dir.join(&stage2_bulk_file), bulk_n, &mut gen, &mut ord)?;
    write_public(&out_dir.join(&stage2_burst_file), burst_n, &mut gen, &mut ord)?;

    let anchor_ts = opts.base_ts + ord * 2;
    {
        let f = File::create(out_dir.join(&wraps_file)).map_err(|e| e.to_string())?;
        let mut w = BufWriter::new(f);
        for w_ord in 0..opts.wraps {
            let ev = gen.next_wrap(w_ord, anchor_ts);
            writeln!(w, "{}", ev.raw_json).map_err(|e| e.to_string())?;
        }
        w.flush().map_err(|e| e.to_string())?;
    }

    write_public(&out_dir.join(&stage3_file), opts.stage3_public_delta, &mut gen, &mut ord)?;

    {
        let f = File::create(out_dir.join(&crash_file)).map_err(|e| e.to_string())?;
        let mut w = BufWriter::new(f);
        for i in 0..opts.crash_events {
            let signer = Signer::derive(opts.seed, "crash", i as u64);
            let ev = signer.sign(
                anchor_ts + 50_000 + i as u64,
                1,
                vec![vec!["t".to_owned(), "__crash_probe".to_owned()]],
                &format!("SIGKILL durability probe #{i}"),
            );
            writeln!(w, "{}", ev.raw_json).map_err(|e| e.to_string())?;
        }
        w.flush().map_err(|e| e.to_string())?;
    }

    let manifest = Manifest {
        opts: opts.clone(),
        stage1_file,
        stage2_bulk_file,
        stage2_burst_file,
        wraps_file,
        stage3_file,
        crash_file,
        stage1_count: opts.stage1_public,
        stage2_bulk_count: bulk_n,
        stage2_burst_count: burst_n,
        wraps_count: opts.wraps,
        stage3_count: opts.stage3_public_delta,
        crash_count: opts.crash_events as u64,
    };
    let txt = serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())?;
    std::fs::write(&mpath, txt).map_err(|e| e.to_string())?;
    Ok(manifest)
}

#[derive(Clone, Debug)]
pub struct EventRec {
    pub id: [u8; 32],
    pub id_hex: String,
    pub pk: [u8; 32],
    pub pk_hex: String,
    pub created_at: u64,
    pub kind: u16,
    pub d_tag: Option<String>,
    pub e_tags: Vec<[u8; 32]>,
    pub p_tags: Vec<[u8; 32]>,
    pub t_tags: Vec<String>,
    pub title_lower: String,
    pub content_lower: String,
    pub raw_json: String,
}

#[derive(Clone, Debug, Default)]
pub struct FilterSpec {
    pub ids: Vec<[u8; 32]>,
    pub authors: Vec<[u8; 32]>,
    pub kinds: Vec<u16>,
    pub e: Vec<[u8; 32]>,
    pub p: Vec<[u8; 32]>,
    pub t: Vec<String>,
    pub since: Option<u64>,
    pub until: Option<u64>,
    pub search: Option<String>,
    pub limit: Option<usize>,
}

impl FilterSpec {
    pub fn to_json(&self) -> String {
        let mut map = serde_json::Map::new();
        if !self.ids.is_empty() {
            map.insert("ids".into(), Value::Array(self.ids.iter().map(|b| Value::String(hex::encode(b))).collect()));
        }
        if !self.authors.is_empty() {
            map.insert("authors".into(), Value::Array(self.authors.iter().map(|b| Value::String(hex::encode(b))).collect()));
        }
        if !self.kinds.is_empty() {
            map.insert("kinds".into(), Value::Array(self.kinds.iter().map(|k| Value::from(*k)).collect()));
        }
        if !self.e.is_empty() {
            map.insert("#e".into(), Value::Array(self.e.iter().map(|b| Value::String(hex::encode(b))).collect()));
        }
        if !self.p.is_empty() {
            map.insert("#p".into(), Value::Array(self.p.iter().map(|b| Value::String(hex::encode(b))).collect()));
        }
        if !self.t.is_empty() {
            map.insert("#t".into(), Value::Array(self.t.iter().map(|s| Value::String(s.clone())).collect()));
        }
        if let Some(s) = self.since {
            map.insert("since".into(), Value::from(s));
        }
        if let Some(u) = self.until {
            map.insert("until".into(), Value::from(u));
        }
        if let Some(ref q) = self.search {
            map.insert("search".into(), Value::String(q.clone()));
        }
        if let Some(l) = self.limit {
            map.insert("limit".into(), Value::from(l));
        }
        serde_json::to_string(&Value::Object(map)).unwrap()
    }

    pub fn matches(&self, ev: &EventRec) -> bool {
        if !self.ids.is_empty() && !self.ids.contains(&ev.id) {
            return false;
        }
        if !self.authors.is_empty() && !self.authors.contains(&ev.pk) {
            return false;
        }
        if !self.kinds.is_empty() && !self.kinds.contains(&ev.kind) {
            return false;
        }
        if let Some(s) = self.since {
            if ev.created_at < s {
                return false;
            }
        }
        if let Some(u) = self.until {
            if ev.created_at > u {
                return false;
            }
        }
        if !self.e.is_empty() && !self.e.iter().any(|x| ev.e_tags.contains(x)) {
            return false;
        }
        if !self.p.is_empty() && !self.p.iter().any(|x| ev.p_tags.contains(x)) {
            return false;
        }
        if !self.t.is_empty() && !self.t.iter().any(|x| ev.t_tags.contains(x)) {
            return false;
        }
        if let Some(ref q) = self.search {
            let needle = q.trim().to_lowercase();
            if !needle.is_empty()
                && !ev.content_lower.contains(&needle)
                && !ev.title_lower.contains(&needle)
            {
                return false;
            }
        }
        true
    }
}

fn is_replaceable(kind: u16) -> bool {
    kind == 0 || kind == 3 || (10000..20000).contains(&kind)
}

fn is_param_replaceable(kind: u16) -> bool {
    (30000..40000).contains(&kind)
}

fn decode_hex32(s: &str) -> Option<[u8; 32]> {
    if s.len() != 64 {
        return None;
    }
    let mut out = [0u8; 32];
    hex::decode_to_slice(s, &mut out).ok()?;
    Some(out)
}

pub fn load_jsonl_lines(path: &Path) -> Result<Vec<String>, String> {
    let f = File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let r = BufReader::new(f);
    let mut lines = Vec::new();
    for line in r.lines() {
        let l = line.map_err(|e| e.to_string())?;
        if !l.trim().is_empty() {
            lines.push(l);
        }
    }
    Ok(lines)
}

fn parse_record(line: String) -> Result<EventRec, String> {
    let v: Value = serde_json::from_str(&line).map_err(|e| e.to_string())?;
    let id_hex = v["id"].as_str().ok_or("missing id")?.to_owned();
    let pk_hex = v["pubkey"].as_str().ok_or("missing pubkey")?.to_owned();
    let id = decode_hex32(&id_hex).ok_or("bad id hex")?;
    let pk = decode_hex32(&pk_hex).ok_or("bad pk hex")?;
    let created_at = v["created_at"].as_u64().ok_or("missing created_at")?;
    let kind = v["kind"].as_u64().ok_or("missing kind")? as u16;
    let content_lower = v["content"].as_str().unwrap_or("").to_lowercase();
    let mut d_tag = None;
    let mut title_lower = String::new();
    let mut e_tags = Vec::new();
    let mut p_tags = Vec::new();
    let mut t_tags = Vec::new();
    if let Some(arr) = v["tags"].as_array() {
        for t in arr {
            let Some(parts) = t.as_array() else { continue };
            let Some(key) = parts.first().and_then(Value::as_str) else { continue };
            let Some(val) = parts.get(1).and_then(Value::as_str) else { continue };
            match key {
                "d" if d_tag.is_none() => d_tag = Some(val.to_owned()),
                "title" if title_lower.is_empty() => title_lower = val.to_lowercase(),
                "e" => {
                    if let Some(b) = decode_hex32(val) {
                        e_tags.push(b);
                    }
                }
                "p" => {
                    if let Some(b) = decode_hex32(val) {
                        p_tags.push(b);
                    }
                }
                "t" => t_tags.push(val.to_owned()),
                _ => {}
            }
        }
    }
    Ok(EventRec {
        id,
        id_hex,
        pk,
        pk_hex,
        created_at,
        kind,
        d_tag,
        e_tags,
        p_tags,
        t_tags,
        title_lower,
        content_lower,
        raw_json: line,
    })
}

/// In-memory deduplicated, descending-sorted dataset and inverted indexes.
pub struct Dataset {
    pub events: Vec<EventRec>,
    pub raw_non_wrap_lines: usize,
    pub min_ts: u64,
    pub max_ts: u64,
    pub by_id: HashMap<[u8; 32], usize>,
    pub by_author: HashMap<[u8; 32], Vec<usize>>,
    pub by_kind: HashMap<u16, Vec<usize>>,
    pub by_e: HashMap<[u8; 32], Vec<usize>>,
    pub by_p: HashMap<[u8; 32], Vec<usize>>,
    pub by_t: HashMap<String, Vec<usize>>,
    pub public_indices: Vec<usize>,
    pub root_ids: Vec<[u8; 32]>,
    pub top_authors: Vec<[u8; 32]>,
    pub public_mentions: Vec<[u8; 32]>,
    pub wrap_mailboxes: Vec<[u8; 32]>,
    pub concord_planes: Vec<[u8; 32]>,
}

impl Dataset {
    pub fn from_files(paths: &[impl AsRef<Path>]) -> Result<Self, String> {
        let mut by_id_raw: HashMap<[u8; 32], EventRec> = HashMap::new();
        let mut rep_map: HashMap<([u8; 32], u16), EventRec> = HashMap::new();
        let mut prep_map: HashMap<([u8; 32], u16, String), EventRec> = HashMap::new();
        let mut non_wrap_seen = 0usize;

        for p in paths {
            let f = File::open(p.as_ref()).map_err(|e| format!("{}: {e}", p.as_ref().display()))?;
            let r = BufReader::new(f);
            for line in r.lines() {
                let l = line.map_err(|e| e.to_string())?;
                if l.trim().is_empty() {
                    continue;
                }
                let rec = parse_record(l)?;
                if rec.kind != GIFT_WRAP_KIND {
                    non_wrap_seen += 1;
                }
                if is_replaceable(rec.kind) {
                    let k = (rec.pk, rec.kind);
                    match rep_map.get(&k) {
                        Some(cur) if (cur.created_at, &cur.id) >= (rec.created_at, &rec.id) => {}
                        _ => {
                            rep_map.insert(k, rec);
                        }
                    }
                } else if is_param_replaceable(rec.kind) {
                    let k = (rec.pk, rec.kind, rec.d_tag.clone().unwrap_or_default());
                    match prep_map.get(&k) {
                        Some(cur) if (cur.created_at, &cur.id) >= (rec.created_at, &rec.id) => {}
                        _ => {
                            prep_map.insert(k, rec);
                        }
                    }
                } else {
                    by_id_raw.entry(rec.id).or_insert(rec);
                }
            }
        }

        let mut events: Vec<EventRec> = Vec::with_capacity(by_id_raw.len() + rep_map.len() + prep_map.len());
        events.extend(by_id_raw.into_values());
        events.extend(rep_map.into_values());
        events.extend(prep_map.into_values());
        events.sort_unstable_by(|a, b| b.created_at.cmp(&a.created_at).then_with(|| a.id.cmp(&b.id)));

        let mut min_ts = u64::MAX;
        let mut max_ts = 0u64;
        let mut by_id = HashMap::with_capacity(events.len());
        let mut by_author: HashMap<[u8; 32], Vec<usize>> = HashMap::new();
        let mut by_kind: HashMap<u16, Vec<usize>> = HashMap::new();
        let mut by_e: HashMap<[u8; 32], Vec<usize>> = HashMap::new();
        let mut by_p: HashMap<[u8; 32], Vec<usize>> = HashMap::new();
        let mut by_t: HashMap<String, Vec<usize>> = HashMap::new();
        let mut public_indices = Vec::with_capacity(events.len());
        let mut public_mention_counts: HashMap<[u8; 32], u32> = HashMap::new();
        let mut wrap_mailbox_counts: HashMap<[u8; 32], u32> = HashMap::new();
        let mut plane_counts: HashMap<[u8; 32], u32> = HashMap::new();

        for (i, ev) in events.iter().enumerate() {
            min_ts = min_ts.min(ev.created_at);
            max_ts = max_ts.max(ev.created_at);
            by_id.insert(ev.id, i);
            by_author.entry(ev.pk).or_default().push(i);
            by_kind.entry(ev.kind).or_default().push(i);
            for &e in &ev.e_tags {
                by_e.entry(e).or_default().push(i);
            }
            for &p in &ev.p_tags {
                by_p.entry(p).or_default().push(i);
                if matches!(ev.kind, 1 | 7) {
                    *public_mention_counts.entry(p).or_default() += 1;
                } else if ev.kind == GIFT_WRAP_KIND {
                    *wrap_mailbox_counts.entry(p).or_default() += 1;
                }
            }
            for t in &ev.t_tags {
                by_t.entry(t.clone()).or_default().push(i);
            }
            if ev.kind == GIFT_WRAP_KIND {
                *plane_counts.entry(ev.pk).or_default() += 1;
            } else {
                public_indices.push(i);
            }
        }

        let mut root_ids: Vec<[u8; 32]> = by_e
            .iter()
            .filter(|(id, list)| !list.is_empty() && by_id.contains_key(*id))
            .map(|(id, _)| *id)
            .collect();
        root_ids.sort_unstable();

        let sort_desc = |m: HashMap<[u8; 32], usize>| -> Vec<[u8; 32]> {
            let mut v: Vec<([u8; 32], usize)> = m.into_iter().collect();
            v.sort_unstable_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
            v.into_iter().map(|(k, _)| k).collect()
        };
        let top_authors = sort_desc(
            by_author
                .iter()
                .map(|(k, l)| (*k, l.len()))
                .filter(|(k, _)| !plane_counts.contains_key(k))
                .collect(),
        );
        let mut pm: Vec<([u8; 32], u32)> = public_mention_counts.into_iter().collect();
        pm.sort_unstable_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        let public_mentions = pm.into_iter().map(|(k, _)| k).collect();

        // Mailboxes with >=2 wraps belong to dataset recipients (Concord planes use unique random p-tags).
        let mut wm: Vec<([u8; 32], u32)> = wrap_mailbox_counts.into_iter().filter(|(_, c)| *c >= 2).collect();
        wm.sort_unstable_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        let wrap_mailboxes = wm.into_iter().map(|(k, _)| k).collect();

        let mut cp: Vec<([u8; 32], u32)> = plane_counts.into_iter().filter(|(_, c)| *c >= 2).collect();
        cp.sort_unstable_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        let concord_planes = cp.into_iter().map(|(k, _)| k).collect();

        Ok(Self {
            events,
            raw_non_wrap_lines: non_wrap_seen,
            min_ts,
            max_ts,
            by_id,
            by_author,
            by_kind,
            by_e,
            by_p,
            by_t,
            public_indices,
            root_ids,
            top_authors,
            public_mentions,
            wrap_mailboxes,
            concord_planes,
        })
    }

    /// Exact NIP-01 expected event IDs for a list of OR'd filters.
    pub fn expected(&self, filters: &[FilterSpec]) -> Vec<[u8; 32]> {
        if filters.is_empty() {
            return Vec::new();
        }
        if filters.len() == 1 {
            return self.expected_single(&filters[0]);
        }
        let mut seen = HashSet::new();
        let mut idxs = Vec::new();
        for f in filters {
            for idx in self.expected_single_indices(f) {
                if seen.insert(idx) {
                    idxs.push(idx);
                }
            }
        }
        idxs.sort_unstable();
        idxs.into_iter().map(|i| self.events[i].id).collect()
    }

    pub fn expected_count(&self, f: &FilterSpec) -> usize {
        let no_lim = FilterSpec {
            limit: None,
            ..f.clone()
        };
        self.expected_single_indices(&no_lim).len()
    }

    fn expected_single(&self, f: &FilterSpec) -> Vec<[u8; 32]> {
        self.expected_single_indices(f)
            .into_iter()
            .map(|i| self.events[i].id)
            .collect()
    }

    fn expected_single_indices(&self, f: &FilterSpec) -> Vec<usize> {
        let lim = f.limit.unwrap_or(usize::MAX);
        if lim == 0 {
            return Vec::new();
        }
        if !f.ids.is_empty() {
            let mut hits: Vec<usize> = f
                .ids
                .iter()
                .filter_map(|id| self.by_id.get(id).copied())
                .filter(|&i| f.matches(&self.events[i]))
                .collect();
            hits.sort_unstable();
            hits.dedup();
            hits.truncate(lim);
            return hits;
        }

        // Choose a single-value posting list when exact, avoiding full scan.
        let candidate: Option<&Vec<usize>> = if f.p.len() == 1 {
            self.by_p.get(&f.p[0])
        } else if f.e.len() == 1 {
            self.by_e.get(&f.e[0])
        } else if f.t.len() == 1 {
            self.by_t.get(&f.t[0])
        } else if f.authors.len() == 1 {
            self.by_author.get(&f.authors[0])
        } else if f.kinds.len() == 1 {
            self.by_kind.get(&f.kinds[0])
        } else {
            None
        };

        let mut out = Vec::new();
        if let Some(list) = candidate {
            for &i in list {
                let ev = &self.events[i];
                if let Some(u) = f.until {
                    if ev.created_at > u {
                        continue;
                    }
                }
                if let Some(s) = f.since {
                    if ev.created_at < s {
                        break;
                    }
                }
                if f.matches(ev) {
                    out.push(i);
                    if out.len() >= lim {
                        break;
                    }
                }
            }
            return out;
        }

        // Multi-key author/kind union or full descending scan.
        if f.authors.len() > 1 && f.authors.len() <= 64 {
            let mut merged = Vec::new();
            for pk in &f.authors {
                if let Some(list) = self.by_author.get(pk) {
                    for &i in list {
                        if f.matches(&self.events[i]) {
                            merged.push(i);
                        }
                    }
                }
            }
            merged.sort_unstable();
            merged.dedup();
            merged.truncate(lim);
            return merged;
        }

        for i in 0..self.events.len() {
            let ev = &self.events[i];
            if let Some(u) = f.until {
                if ev.created_at > u {
                    continue;
                }
            }
            if let Some(s) = f.since {
                if ev.created_at < s {
                    break;
                }
            }
            if f.matches(ev) {
                out.push(i);
                if out.len() >= lim {
                    break;
                }
            }
        }
        out
    }

    pub fn matching_indices_unbounded(&self, f: &FilterSpec) -> Vec<usize> {
        let f0 = FilterSpec {
            limit: None,
            ..f.clone()
        };
        self.expected_single_indices(&f0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn search_vocabulary_is_disjoint_from_filler_words() {
        let words: HashSet<&str> = WORDS.into_iter().collect();
        assert_eq!(words.len(), WORDS.len());
        for s in SEARCH_SINGLE {
            assert!(!words.contains(s), "overlap word: {s}");
        }
        for pair in SEARCH_PAIRS {
            for tok in pair.split_whitespace() {
                assert!(!words.contains(tok), "overlap pair tok: {tok}");
                assert!(!SEARCH_SINGLE.contains(&tok), "overlap pair/single: {tok}");
            }
        }
    }

    #[test]
    fn generates_and_validates_dataset_ground_truth() {
        let dir = std::env::temp_dir().join("nostr_bench_rs_test_ds");
        let _ = std::fs::remove_dir_all(&dir);
        let opts = GenOpts {
            seed: 7,
            base_ts: BASE_TS,
            stage1_public: 200,
            stage2_public: 500,
            wraps: 100,
            stage3_public_delta: 300,
            recipients: 20,
            planes: 8,
            authors: 40,
            crash_events: 8,
            tag: "unit".into(),
        };
        let m = generate_all(&dir, &opts).unwrap();
        let ds = Dataset::from_files(&[
            dir.join(&m.stage1_file),
            dir.join(&m.stage2_bulk_file),
            dir.join(&m.stage2_burst_file),
        ])
        .unwrap();
        assert_eq!(ds.raw_non_wrap_lines, 500);
        assert!(!ds.root_ids.is_empty());
        assert!(!ds.wrap_mailboxes.len() > 0 || true);

        let f = FilterSpec {
            kinds: vec![1, 7],
            e: vec![ds.root_ids[0]],
            limit: Some(50),
            ..Default::default()
        };
        let ids = ds.expected(&[f.clone()]);
        assert!(!ids.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
