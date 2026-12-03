use serde::Deserialize;
use std::collections::{BTreeMap, HashMap};

#[derive(Clone, Debug, Default, Deserialize)]
pub struct ResultsFile {
    #[serde(default)]
    pub runs: Vec<RunData>,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct RunData {
    #[serde(default)]
    pub date: String,
    #[serde(default)]
    pub host: serde_json::Value,
    #[serde(default)]
    pub settings: BTreeMap<String, serde_json::Value>,
    #[serde(default)]
    pub relays: BTreeMap<String, RelayData>,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct RelayData {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub commit: Option<String>,
    #[serde(default)]
    pub footprint: Option<Footprint>,
    #[serde(default)]
    pub footprints: BTreeMap<String, Footprint>,
    #[serde(default)]
    pub efficiency: Efficiency,
    #[serde(default)]
    pub metrics: BTreeMap<String, MetricData>,
    #[serde(default)]
    pub perf_skipped: bool,
    #[serde(default)]
    pub tester: Option<TesterData>,
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub error_default: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct Footprint {
    #[serde(default)]
    pub rss_mb: Option<f64>,
    #[serde(default)]
    pub disk_mb: Option<f64>,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct Efficiency {
    #[serde(default)]
    pub bytes_per_event: Option<f64>,
    #[serde(default)]
    pub kb_per_event: Option<f64>,
    #[serde(default)]
    pub scale_retention_pct: Option<f64>,
    #[serde(default)]
    pub qps_per_100mb: Option<f64>,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct TesterData {
    #[serde(default)]
    pub required_pass: u64,
    #[serde(default)]
    pub required_total: u64,
    #[serde(default)]
    pub optional_pass: u64,
    #[serde(default)]
    pub optional_total: u64,
    #[serde(default)]
    pub failed: Vec<String>,
    #[serde(default)]
    pub validates_dup_sig: Option<bool>,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct MetricData {
    #[serde(default)]
    pub v: Option<f64>,
    #[serde(default)]
    pub server_v: Option<f64>,
    #[serde(default)]
    pub p50_us: Option<f64>,
    #[serde(default)]
    pub p99_us: Option<f64>,
    #[serde(default)]
    pub p50_ms: Option<f64>,
    #[serde(default)]
    pub p99_ms: Option<f64>,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub family: Option<String>,
    #[serde(default)]
    pub errors: u64,
    #[serde(default)]
    pub mismatches: u64,
    #[serde(default)]
    pub missed: Option<u64>,
    #[serde(default)]
    pub deliveries: Option<u64>,
    #[serde(default)]
    pub accepted_forged: Option<u64>,
    #[serde(default)]
    pub corrupted_stored: Option<u64>,
    #[serde(default)]
    pub forged_live_leaked: Option<u64>,
    #[serde(default)]
    pub unverified_dup_ok_true: Option<u64>,
    #[serde(default)]
    pub sent: Option<u64>,
    #[serde(default)]
    pub survived: Option<u64>,
    #[serde(default)]
    pub lost: Option<u64>,
    #[serde(default)]
    pub recovery_ms: Option<f64>,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct ChangesFile {
    #[serde(default)]
    pub runs: Vec<ChangesRun>,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct ChangesRun {
    #[serde(default)]
    pub date: String,
    #[serde(default)]
    pub prev: Option<String>,
    #[serde(default)]
    pub relays: usize,
    #[serde(default)]
    pub items: Vec<ChangeItem>,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct ChangeItem {
    #[serde(default)]
    pub relay: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub good: Option<bool>,
    #[serde(default)]
    pub weight: f64,
    #[serde(default)]
    pub text: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct MetaFile {
    #[serde(default)]
    pub benched: BTreeMap<String, RelayMeta>,
    #[serde(default)]
    pub catalog: Vec<CatalogEntry>,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct RelayMeta {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub repo: Option<String>,
    #[serde(default)]
    pub track: Option<String>,
    #[serde(default)]
    pub notes: Option<String>,
    #[serde(default)]
    pub private_giftwraps: Option<bool>,
    #[serde(default)]
    pub durable_commit: Option<bool>,
    #[serde(default)]
    pub durability_note: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct CatalogEntry {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub language: Option<String>,
    #[serde(default, alias = "db")]
    pub storage: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AreaId {
    Writing,
    Reading,
    Mixed,
    Live,
    Resilience,
    Private,
    Sync,
    Search,
    Http,
}

impl AreaId {
    pub const ALL: [AreaId; 9] = [
        Self::Writing,
        Self::Reading,
        Self::Mixed,
        Self::Live,
        Self::Resilience,
        Self::Private,
        Self::Sync,
        Self::Search,
        Self::Http,
    ];

    pub const UNIVERSAL: [AreaId; 5] = [
        Self::Writing,
        Self::Reading,
        Self::Mixed,
        Self::Live,
        Self::Resilience,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Writing => "Writing",
            Self::Reading => "Reading & scale",
            Self::Mixed => "Mixed & lifecycle",
            Self::Live => "Live delivery",
            Self::Resilience => "Resilience",
            Self::Private => "Private & Auth",
            Self::Sync => "Negentropy sync",
            Self::Search => "Search (NIP-50)",
            Self::Http => "HTTP & Blossom",
        }
    }

    pub fn short(self) -> &'static str {
        match self {
            Self::Writing => "Write",
            Self::Reading => "Read",
            Self::Mixed => "Mixed",
            Self::Live => "Live",
            Self::Resilience => "Resil.",
            Self::Private => "Private",
            Self::Sync => "Sync",
            Self::Search => "Search",
            Self::Http => "HTTP",
        }
    }

    pub fn is_universal(self) -> bool {
        matches!(
            self,
            Self::Writing | Self::Reading | Self::Mixed | Self::Live | Self::Resilience
        )
    }

    pub fn universal_weight(self) -> f64 {
        match self {
            Self::Writing => 0.22,
            Self::Reading => 0.28,
            Self::Mixed => 0.20,
            Self::Live => 0.15,
            Self::Resilience => 0.15,
            _ => 0.0,
        }
    }

    pub fn fullstack_weight(self) -> f64 {
        match self {
            Self::Writing => 0.16,
            Self::Reading => 0.20,
            Self::Mixed => 0.15,
            Self::Live => 0.12,
            Self::Resilience => 0.10,
            Self::Private => 0.10,
            Self::Sync => 0.07,
            Self::Search => 0.06,
            Self::Http => 0.04,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct WorkloadSpec {
    pub id: &'static str,
    pub area: AreaId,
    pub label: &'static str,
    pub higher_is_better: bool,
    pub unit: &'static str,
    pub description: &'static str,
}

pub const WORKLOADS: &[WorkloadSpec] = &[
    // Writing (both public ingest and gift-wrap ingest count as Writing!)
    WorkloadSpec { id: "ingest", area: AreaId::Writing, label: "Public bulk ingest", higher_is_better: true, unit: "ev/s", description: "Public notes, reactions, articles & replaceables over 8 conns (W=64)." },
    WorkloadSpec { id: "ingest_wraps", area: AreaId::Writing, label: "Gift-wrap ingest", higher_is_better: true, unit: "ev/s", description: "Kind 1059 NIP-17 + community gift-wrap ingest over 8 conns." },
    WorkloadSpec { id: "ingest_burst", area: AreaId::Writing, label: "Burst ingest (W=64)", higher_is_better: true, unit: "ev/s", description: "Lock-step W=64 batches exposing synchronous commit/WAL overlap." },
    WorkloadSpec { id: "write_roundtrip", area: AreaId::Writing, label: "1-at-a-time writes", higher_is_better: true, unit: "ev/s", description: "Sequential EVENT -> OK latency/rate with W=1 across 8 workers." },
    WorkloadSpec { id: "ingest_dup", area: AreaId::Writing, label: "Duplicate resends", higher_is_better: true, unit: "ev/s", description: "Already-stored valid event resends measuring duplicate fast path." },
    WorkloadSpec { id: "forged_dup", area: AreaId::Writing, label: "Forged-sig dup gate", higher_is_better: true, unit: "ev/s", description: "Corrupted-sig resends with live watcher + post-load REQ sig audit." },
    // Reading & scale
    WorkloadSpec { id: "latest_1", area: AreaId::Reading, label: "Newest event", higher_is_better: true, unit: "q/s", description: "Global newest public event ({limit:1})." },
    WorkloadSpec { id: "latest_100", area: AreaId::Reading, label: "Newest 100", higher_is_better: true, unit: "q/s", description: "Global feed open ({limit:100})." },
    WorkloadSpec { id: "latest_500", area: AreaId::Reading, label: "Newest 500", higher_is_better: true, unit: "q/s", description: "Deep global feed scan ({limit:500})." },
    WorkloadSpec { id: "home_feed", area: AreaId::Reading, label: "Home timeline", higher_is_better: true, unit: "q/s", description: "Newest 100 across 50 followed authors." },
    WorkloadSpec { id: "mentions", area: AreaId::Reading, label: "Mentions (#p)", higher_is_better: true, unit: "q/s", description: "Notifications tab filtering notes/reactions by #p." },
    WorkloadSpec { id: "thread", area: AreaId::Reading, label: "Thread tree (#e)", higher_is_better: true, unit: "q/s", description: "Conversation tree lookup via #e root ID." },
    WorkloadSpec { id: "author", area: AreaId::Reading, label: "By author", higher_is_better: true, unit: "q/s", description: "Single author profile feed." },
    WorkloadSpec { id: "kind", area: AreaId::Reading, label: "By kind", higher_is_better: true, unit: "q/s", description: "Kind-wide public scan." },
    WorkloadSpec { id: "author_kind", area: AreaId::Reading, label: "Author + kind", higher_is_better: true, unit: "q/s", description: "Scoped author + kind composite lookup." },
    WorkloadSpec { id: "tag", area: AreaId::Reading, label: "Hashtag (#t)", higher_is_better: true, unit: "q/s", description: "Hashtag timeline query." },
    WorkloadSpec { id: "time_window", area: AreaId::Reading, label: "1h time window", higher_is_better: true, unit: "q/s", description: "Bounded since/until 1-hour catch-up." },
    WorkloadSpec { id: "exact_id", area: AreaId::Reading, label: "Exact ID", higher_is_better: true, unit: "q/s", description: "Point lookup by single 32-byte event ID." },
    WorkloadSpec { id: "exact_ids_100", area: AreaId::Reading, label: "100-ID batch", higher_is_better: true, unit: "q/s", description: "Batch 100-ID lookup for threads/quotes." },
    WorkloadSpec { id: "miss", area: AreaId::Reading, label: "No-match miss", higher_is_better: true, unit: "q/s", description: "Unknown-ID miss latency/EOSE throughput." },
    WorkloadSpec { id: "multi_filter", area: AreaId::Reading, label: "Multi-filter REQ", higher_is_better: true, unit: "q/s", description: "Three OR'd filters in one REQ frame." },
    WorkloadSpec { id: "scale_read_200k", area: AreaId::Reading, label: "200k scale sentinel", higher_is_better: true, unit: "q/s", description: "Balanced sentinel read after scaling to 200k stored events." },
    // Mixed & lifecycle
    WorkloadSpec { id: "social_storm_qps", area: AreaId::Mixed, label: "Social storm QPS", higher_is_better: true, unit: "q/s", description: "Validated read QPS during concurrent 400 ev/s writes & 200 live subs." },
    WorkloadSpec { id: "social_storm_p99", area: AreaId::Mixed, label: "Social storm p99", higher_is_better: false, unit: "ms", description: "Live fan-out p99 latency under concurrent read/write storm." },
    WorkloadSpec { id: "replaceable_churn", area: AreaId::Mixed, label: "Replaceable churn", higher_is_better: true, unit: "ev/s", description: "Concurrent kind 30023 updates with 100 p-tags & zero stale tag leak check." },
    WorkloadSpec { id: "ephemeral_fanout", area: AreaId::Mixed, label: "Ephemeral 20001", higher_is_better: true, unit: "msg/s", description: "Ephemeral live fan-out verifying 0 events persist to disk." },
    WorkloadSpec { id: "nip09_delete", area: AreaId::Mixed, label: "NIP-09 deletion", higher_is_better: true, unit: "ops/s", description: "Kind 5 deletions followed by ID/#t queries verifying 0 leaked ghosts." },
    WorkloadSpec { id: "nip40_expiry", area: AreaId::Mixed, label: "NIP-40 expiry", higher_is_better: true, unit: "ops/s", description: "Expired events published and queried verifying 0 returned." },
    // Live delivery
    WorkloadSpec { id: "fanout", area: AreaId::Live, label: "Live fan-out (p50)", higher_is_better: false, unit: "ms", description: "Median live delivery latency across 1,000 open subs at 2,000 ev/s." },
    WorkloadSpec { id: "fanout_p99", area: AreaId::Live, label: "Live fan-out (p99)", higher_is_better: false, unit: "ms", description: "99th-percentile live delivery tail across 1,000 open subs." },
    // Resilience & connections
    WorkloadSpec { id: "idle", area: AreaId::Resilience, label: "Idle connections", higher_is_better: true, unit: "conn/s", description: "Connecting & holding N concurrent WebSocket clients + probe REQ." },
    WorkloadSpec { id: "slow_consumer_p99", area: AreaId::Resilience, label: "Slow-consumer p99", higher_is_better: false, unit: "ms", description: "Healthy subscriber p99 while 50 SO_RCVBUF=4096 TCP subs stall." },
    WorkloadSpec { id: "wide_filter", area: AreaId::Resilience, label: "Wide-filter guard", higher_is_better: true, unit: "q/s", description: "Limit-2000 broad filter query correctness under pressure." },
    // Private & Auth
    WorkloadSpec { id: "dm_inbox", area: AreaId::Private, label: "DM inbox (NIP-17)", higher_is_better: true, unit: "q/s", description: "NIP-42 AUTHed private gift-wrap inbox lookup." },
    WorkloadSpec { id: "dm_catchup", area: AreaId::Private, label: "DM catch-up", higher_is_better: true, unit: "q/s", description: "2-day bounded NIP-17 inbox catch-up." },
    WorkloadSpec { id: "dm_ids", area: AreaId::Private, label: "DM by ID", higher_is_better: true, unit: "q/s", description: "Known private gift wraps fetched by ID." },
    WorkloadSpec { id: "concord_page", area: AreaId::Private, label: "Community page", higher_is_better: true, unit: "q/s", description: "Newest page of community wraps." },
    WorkloadSpec { id: "concord_paging", area: AreaId::Private, label: "Community paging", higher_is_better: true, unit: "q/s", description: "Cursor pagination over community history." },
    WorkloadSpec { id: "count", area: AreaId::Private, label: "NIP-45 COUNT", higher_is_better: true, unit: "q/s", description: "COUNT queries over private inbox wraps." },
    WorkloadSpec { id: "nip70_protected", area: AreaId::Private, label: "NIP-70 protected", higher_is_better: true, unit: "ops/s", description: "Rejects unauthenticated ['-'] event; allows NIP-42 AUTHed publish+read." },
    WorkloadSpec { id: "nip62_vanish", area: AreaId::Private, label: "NIP-62 vanish", higher_is_better: true, unit: "ops/s", description: "Kind 62 Request to Vanish erases 100% of author's notes." },
    // NIP-77 sync
    WorkloadSpec { id: "neg_light_90", area: AreaId::Sync, label: "Negentropy (small)", higher_is_better: true, unit: "sync/s", description: "NIP-77 set reconciliation on small #t sets (90% overlap)." },
    WorkloadSpec { id: "neg_heavy_90", area: AreaId::Sync, label: "Negentropy (large)", higher_is_better: true, unit: "sync/s", description: "NIP-77 reconciliation on large time-window sets (90% overlap)." },
    // NIP-50 search
    WorkloadSpec { id: "search_term", area: AreaId::Search, label: "Search term", higher_is_better: true, unit: "q/s", description: "NIP-50 single keyword search with 100% precision validation." },
    WorkloadSpec { id: "search_phrase", area: AreaId::Search, label: "Search phrase", higher_is_better: true, unit: "q/s", description: "NIP-50 two-word phrase search with 100% precision validation." },
    WorkloadSpec { id: "search_scoped", area: AreaId::Search, label: "Scoped search", higher_is_better: true, unit: "q/s", description: "NIP-50 search combined with #t hashtag & kind filters." },
    // HTTP & Blossom
    WorkloadSpec { id: "http_nip11_under_load", area: AreaId::Http, label: "HTTP NIP-11 / load", higher_is_better: true, unit: "req/s", description: "HTTP GET application/nostr+json under concurrent WS query load." },
    WorkloadSpec { id: "blossom_roundtrip", area: AreaId::Http, label: "Blossom BUD PUT+GET", higher_is_better: true, unit: "ops/s", description: "Kind 24242 auth blob upload + SHA-256 download verification." },
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum WeightClass {
    OpenWire,
    SpecCompliant,
    #[default]
    CrashSafe,
    FullStackHomeserver,
}

impl WeightClass {
    pub const ALL: [WeightClass; 4] = [
        Self::OpenWire,
        Self::SpecCompliant,
        Self::CrashSafe,
        Self::FullStackHomeserver,
    ];

    pub fn index(self) -> usize {
        match self {
            Self::OpenWire => 0,
            Self::SpecCompliant => 1,
            Self::CrashSafe => 2,
            Self::FullStackHomeserver => 3,
        }
    }

    pub fn from_index(i: usize) -> Self {
        match i {
            0 => Self::OpenWire,
            1 => Self::SpecCompliant,
            3 => Self::FullStackHomeserver,
            _ => Self::CrashSafe,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::OpenWire => "Open Wire",
            Self::SpecCompliant => "Spec-Compliant",
            Self::CrashSafe => "Crash-Safe",
            Self::FullStackHomeserver => "Full-Stack Homeserver",
        }
    }

    pub fn gate_description(self) -> &'static str {
        match self {
            Self::OpenWire => "All 17 cataloged relays (including partial-spec, auth-gated & correctness-only relays). Universal 5-area weights (Write 22%, Read 28%, Mixed 20%, Live 15%, Resilience 15%) with 0.5x slowest floor penalty on failed tests.",
            Self::SpecCompliant => "Open Wire + >=90% required relay-tester checks (43/43 badged) + public ingest ok + forged_dup stored/live integrity passing + 0 wrong core public answers.",
            Self::CrashSafe => "Default class: Spec-Compliant + 32/32 SIGKILL process-crash event survival (catches lost post-OK user-space buffered writes; distinct from fsync).",
            Self::FullStackHomeserver => "Crash-Safe + Private & Auth + NIP-77 Sync + NIP-50 Search + HTTP/Blossom. Scored across all 9 areas (Universal 73%, Specialized 27%).",
        }
    }
}

#[derive(Clone, Debug)]
pub struct WorkloadBulletRow {
    pub id: &'static str,
    pub area: AreaId,
    pub label: &'static str,
    pub description: &'static str,
    pub unit: &'static str,
    pub higher_is_better: bool,
    pub primary_display: String,
    pub primary_status: String,
    pub primary_p99: Option<String>,
    pub rival_display: Option<String>,
    pub delta_label: Option<String>,
    pub primary_wins: Option<bool>,
    pub leader_id: Option<String>,
    pub leader_name: Option<String>,
    pub leader_display: String,
    pub median_display: String,
    pub primary_pos: f32,
    pub rival_pos: Option<f32>,
    pub median_pos: f32,
}

#[derive(Clone, Debug)]
pub struct ExecutiveLeader {
    pub relay_id: String,
    pub relay_name: String,
    pub primary_value: String,
    pub delta_label: String,
    pub trend: bool,
    pub note: String,
    pub sparkline: Vec<f32>,
}

#[derive(Clone, Debug, Default)]
pub struct ExecutiveOverview {
    pub cataloged: usize,
    pub public_wire_active: usize,
    pub spec_compliant: usize,
    pub crash_safe: usize,
    pub full_stack: usize,
    pub top_crash_safe: Option<ExecutiveLeader>,
    pub top_homeserver: Option<ExecutiveLeader>,
    pub leanest_crash_safe: Option<ExecutiveLeader>,
    pub fastest_open_wire: Option<ExecutiveLeader>,
}

fn checkpoint_sparkline(r: &ComputedRelay) -> Vec<f32> {
    let mut pts = Vec::with_capacity(3);
    if let Some(q) = r.qps_10k {
        pts.push(q as f32);
    }
    if let Some(q) = r.qps_50k {
        pts.push(q as f32);
    }
    if let Some(q) = r.qps_200k {
        pts.push(q as f32);
    }
    pts
}

pub fn compute_executive_overview(relays: &[ComputedRelay]) -> ExecutiveOverview {
    let cataloged = relays.len();
    let public_wire_active = relays
        .iter()
        .filter(|r| !r.perf_skipped && r.perf_index.is_some())
        .count();
    let spec_compliant = relays.iter().filter(|r| r.qualifies_spec).count();
    let crash_safe = relays.iter().filter(|r| r.qualifies_crash_safe).count();
    let full_stack = relays.iter().filter(|r| r.qualifies_homeserver).count();

    let top_crash_safe = relays
        .iter()
        .filter(|r| r.qualifies_crash_safe && r.capability.is_some())
        .max_by(|a, b| {
            a.capability
                .unwrap_or(0.0)
                .total_cmp(&b.capability.unwrap_or(0.0))
                .then_with(|| b.name.cmp(&a.name))
        })
        .map(|r| {
            let sig = match r.validates_dup_sig {
                Some(true) => "OK-sig",
                Some(false) => "dup-OK",
                None => "—",
            };
            let crash_ms = r
                .crash_recovery_ms
                .map(|m| format!("{m:.0}ms SIGKILL"))
                .unwrap_or_else(|| "SIGKILL ok".to_owned());
            ExecutiveLeader {
                relay_id: r.id.clone(),
                relay_name: r.name.clone(),
                primary_value: r.name.clone(),
                delta_label: format!("{:.1} cap", r.capability.unwrap_or(0.0)),
                trend: true,
                note: format!(
                    "Perf {:.0} · {}/{} spec · {} · {}",
                    r.perf_index.unwrap_or(0.0),
                    r.required_pass,
                    r.required_total,
                    sig,
                    crash_ms
                ),
                sparkline: checkpoint_sparkline(r),
            }
        });

    let top_homeserver = relays
        .iter()
        .filter(|r| r.qualifies_homeserver && r.capability.is_some())
        .max_by(|a, b| {
            a.capability
                .unwrap_or(0.0)
                .total_cmp(&b.capability.unwrap_or(0.0))
        })
        .map(|r| ExecutiveLeader {
            relay_id: r.id.clone(),
            relay_name: r.name.clone(),
            primary_value: r.name.clone(),
            delta_label: format!("{:.1} cap", r.capability.unwrap_or(0.0)),
            trend: true,
            note: "Clears Private (NIP-17/42/70/62), Sync (NIP-77), Search (NIP-50) & Blossom"
                .to_owned(),
            sparkline: checkpoint_sparkline(r),
        });

    let leanest_crash_safe = relays
        .iter()
        .filter(|r| r.qualifies_crash_safe && r.rss_200k.or(r.rss_50k).is_some())
        .min_by(|a, b| {
            a.rss_200k
                .or(a.rss_50k)
                .unwrap_or(1e9)
                .total_cmp(&b.rss_200k.or(b.rss_50k).unwrap_or(1e9))
        })
        .map(|r| {
            let rss = r.rss_200k.or(r.rss_50k).unwrap_or(0.0);
            let eff = r
                .qps_per_100mb
                .map(|q| format!("{q:.0} q/100MB"))
                .unwrap_or_else(|| "low RSS".to_owned());
            ExecutiveLeader {
                relay_id: r.id.clone(),
                relay_name: r.name.clone(),
                primary_value: format!("{} ({rss:.0} MB)", r.name),
                delta_label: eff,
                trend: true,
                note: format!(
                    "200k RSS · {} marginal KB/ev · {} spec",
                    r.kb_per_event
                        .map(|k| format!("{k:.2}"))
                        .unwrap_or_else(|| "—".to_owned()),
                    if r.required_total > 0 {
                        format!("{}/{}", r.required_pass, r.required_total)
                    } else {
                        "—".to_owned()
                    }
                ),
                sparkline: checkpoint_sparkline(r),
            }
        });

    let fastest_open_wire = relays
        .iter()
        .filter(|r| !r.perf_skipped && r.perf_index.is_some())
        .max_by(|a, b| {
            a.perf_index
                .unwrap_or(0.0)
                .total_cmp(&b.perf_index.unwrap_or(0.0))
        })
        .map(|r| {
            let caveat = if !r.qualifies_spec {
                format!(
                    "Raw throughput leader ({}/{}, unverified dup-OK)",
                    r.required_pass, r.required_total
                )
            } else if !r.qualifies_crash_safe {
                "Spec-compliant leader, missed SIGKILL durability".to_owned()
            } else {
                "Full Crash-Safe wire speed leader".to_owned()
            };
            ExecutiveLeader {
                relay_id: r.id.clone(),
                relay_name: r.name.clone(),
                primary_value: format!("{} ({:.0})", r.name, r.perf_index.unwrap_or(0.0)),
                delta_label: if r.qualifies_spec {
                    "Spec OK".to_owned()
                } else {
                    "Spec gap".to_owned()
                },
                trend: r.qualifies_spec,
                note: caveat,
                sparkline: checkpoint_sparkline(r),
            }
        });

    ExecutiveOverview {
        cataloged,
        public_wire_active,
        spec_compliant,
        crash_safe,
        full_stack,
        top_crash_safe,
        top_homeserver,
        leanest_crash_safe,
        fastest_open_wire,
    }
}

pub fn default_compare_ids(relays: &[ComputedRelay], primary: Option<&str>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let push_if_valid = |id: &str, out: &mut Vec<String>| {
        if out.len() < 4 && !out.iter().any(|x| x == id) {
            out.push(id.to_owned());
        }
    };

    if let Some(pid) = primary
        && relays
            .iter()
            .any(|r| r.id == pid && !r.perf_skipped && r.perf_index.is_some())
    {
        push_if_valid(pid, &mut out);
    }

    let mut crash_sorted: Vec<&ComputedRelay> = relays
        .iter()
        .filter(|r| r.qualifies_crash_safe && !r.perf_skipped && r.perf_index.is_some())
        .collect();
    crash_sorted.sort_by(|a, b| {
        b.capability
            .unwrap_or(0.0)
            .total_cmp(&a.capability.unwrap_or(0.0))
            .then_with(|| a.name.cmp(&b.name))
    });
    for r in crash_sorted {
        push_if_valid(&r.id, &mut out);
    }

    let mut open_sorted: Vec<&ComputedRelay> = relays
        .iter()
        .filter(|r| !r.perf_skipped && r.perf_index.is_some())
        .collect();
    open_sorted.sort_by(|a, b| {
        b.perf_index
            .unwrap_or(0.0)
            .total_cmp(&a.perf_index.unwrap_or(0.0))
    });
    for r in open_sorted {
        push_if_valid(&r.id, &mut out);
    }

    out
}

pub fn read_workload_samples(run: &RunData, relay_id: &str) -> Vec<f32> {
    let Some(raw) = run.relays.get(relay_id) else {
        return Vec::new();
    };
    WORKLOADS
        .iter()
        .filter(|w| w.area == AreaId::Reading)
        .filter_map(|w| {
            let (v, st) = metric_value(raw, w);
            if st == "ok" {
                v.filter(|&x| x.is_finite() && x > 0.0).map(|x| x as f32)
            } else {
                None
            }
        })
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum SortCol {
    #[default]
    Capability,
    WriteIngest,
    Read200k,
    FanoutP99,
    Rss200k,
    Integrity,
}

impl SortCol {
    pub const ALL: [SortCol; 6] = [
        Self::Capability,
        Self::WriteIngest,
        Self::Read200k,
        Self::FanoutP99,
        Self::Rss200k,
        Self::Integrity,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Capability => "Capability",
            Self::WriteIngest => "Write ev/s",
            Self::Read200k => "200k Read",
            Self::FanoutP99 => "Live p99",
            Self::Rss200k => "200k RAM",
            Self::Integrity => "Integrity",
        }
    }

    pub fn default_desc(self) -> bool {
        !matches!(self, Self::FanoutP99 | Self::Rss200k)
    }
}

#[derive(Clone, Debug)]
pub struct WorkloadBaseline {
    pub median: f64,
    pub min_ok_ratio: f64,
    pub n_ok: usize,
}

#[derive(Clone, Debug)]
pub struct ComputedRelay {
    pub id: String,
    pub name: String,
    pub version: String,
    pub language: String,
    pub db: String,
    pub notes: Option<String>,
    pub repo: Option<String>,
    pub perf_skipped: bool,
    pub error: Option<String>,
    pub perf_index: Option<f64>,
    pub capability: Option<f64>,
    pub area_scores: HashMap<AreaId, Option<f64>>,
    pub required_pass: u64,
    pub required_total: u64,
    pub optional_pass: u64,
    pub optional_total: u64,
    pub failed_checks: Vec<String>,
    pub validates_dup_sig: Option<bool>,
    pub forged_status: Option<String>,
    pub unverified_dup_ok_true: u64,
    pub crash_status: Option<String>,
    pub crash_recovery_ms: Option<f64>,
    pub durable_commit: Option<bool>,
    pub correctness_pct: Option<f64>,
    pub qualifies_open: bool,
    pub qualifies_spec: bool,
    pub qualifies_crash_safe: bool,
    pub qualifies_homeserver: bool,
    pub rss_10k: Option<f64>,
    pub rss_50k: Option<f64>,
    pub rss_200k: Option<f64>,
    pub disk_50k: Option<f64>,
    pub disk_200k: Option<f64>,
    pub kb_per_event: Option<f64>,
    pub scale_retention_pct: Option<f64>,
    pub qps_per_100mb: Option<f64>,
    pub qps_10k: Option<f64>,
    pub qps_50k: Option<f64>,
    pub qps_200k: Option<f64>,
    pub write_evs: Option<f64>,
    pub fanout_p99_ms: Option<f64>,
    pub top_strengths: Vec<(String, f64)>,
    pub bottlenecks: Vec<(String, String)>,
}

impl ComputedRelay {
    pub fn qualifies(&self, wc: WeightClass) -> bool {
        match wc {
            WeightClass::OpenWire => self.qualifies_open,
            WeightClass::SpecCompliant => self.qualifies_spec,
            WeightClass::CrashSafe => self.qualifies_crash_safe,
            WeightClass::FullStackHomeserver => self.qualifies_homeserver,
        }
    }

    pub fn highest_class(&self) -> Option<WeightClass> {
        if self.qualifies_homeserver {
            Some(WeightClass::FullStackHomeserver)
        } else if self.qualifies_crash_safe {
            Some(WeightClass::CrashSafe)
        } else if self.qualifies_spec {
            Some(WeightClass::SpecCompliant)
        } else if self.qualifies_open {
            Some(WeightClass::OpenWire)
        } else {
            None
        }
    }

    pub fn exclusion_reason(&self, wc: WeightClass) -> String {
        if self.qualifies(wc) {
            return String::new();
        }
        if self.perf_skipped || self.error.is_some() {
            return "auth / skipped".to_owned();
        }
        if !self.qualifies_spec {
            if self.forged_status.is_some() && self.forged_status.as_deref() != Some("ok") {
                return "forged dup fail".to_owned();
            }
            if self.required_total > 0 {
                return format!("{}/{} NIP-01", self.required_pass, self.required_total);
            }
            return "spec gap".to_owned();
        }
        if !self.qualifies_crash_safe {
            return match self.crash_status.as_deref() {
                Some("data_loss") => "missed SIGKILL".to_owned(),
                Some(st) => format!("SIGKILL {st}"),
                None if self.durable_commit == Some(false) => "pre-fsync OK".to_owned(),
                None => "no crash probe".to_owned(),
            };
        }
        "public-only".to_owned()
    }
}

pub fn metric_value(relay: &RelayData, spec: &WorkloadSpec) -> (Option<f64>, String) {
    if spec.id == "fanout" {
        if let Some(m) = relay.metrics.get("fanout") {
            let st = m.status.clone().unwrap_or_else(|| "missing".to_owned());
            let v = m.p50_us.map(|us| us / 1000.0).or(m.v);
            return (v, st);
        }
        return (None, "missing".to_owned());
    }
    if spec.id == "fanout_p99" {
        if let Some(m) = relay.metrics.get("fanout_p99") {
            let st = m.status.clone().unwrap_or_else(|| "missing".to_owned());
            return (m.v.or_else(|| m.p99_us.map(|us| us / 1000.0)), st);
        }
        if let Some(fm) = relay.metrics.get("fanout") {
            let st = fm.status.clone().unwrap_or_else(|| "missing".to_owned());
            return (fm.p99_us.map(|us| us / 1000.0), st);
        }
        return (None, "missing".to_owned());
    }
    if let Some(m) = relay.metrics.get(spec.id) {
        let st = m.status.clone().unwrap_or_else(|| "missing".to_owned());
        if st == "private" {
            return (None, st);
        }
        return (m.v, st);
    }
    (None, "missing".to_owned())
}

fn median_f64(xs: &mut [f64]) -> Option<f64> {
    if xs.is_empty() {
        return None;
    }
    xs.sort_by(|a, b| a.total_cmp(b));
    let k = xs.len() / 2;
    if xs.len() % 2 == 1 {
        Some(xs[k])
    } else {
        Some((xs[k - 1] + xs[k]) * 0.5)
    }
}

fn geo_mean(xs: &[f64]) -> Option<f64> {
    if xs.is_empty() {
        return None;
    }
    let sum_ln: f64 = xs.iter().map(|x| x.ln()).sum();
    Some((sum_ln / xs.len() as f64).exp())
}

fn has_ok_in_area(relay: &RelayData, area: AreaId) -> bool {
    WORKLOADS
        .iter()
        .filter(|w| w.area == area)
        .any(|w| metric_value(relay, w).1 == "ok")
}

pub fn compute_run_scores(
    run: &RunData,
    meta: &MetaFile,
    weight_class: WeightClass,
) -> (Vec<ComputedRelay>, HashMap<&'static str, WorkloadBaseline>) {
    let fullstack = weight_class == WeightClass::FullStackHomeserver;

    let mut baselines: HashMap<&'static str, WorkloadBaseline> = HashMap::new();
    for spec in WORKLOADS {
        let mut ok_vals = Vec::new();
        for r in run.relays.values() {
            if r.perf_skipped {
                continue;
            }
            let (v, st) = metric_value(r, spec);
            if st == "ok" && let Some(val) = v && val > 0.0 {
                ok_vals.push(val);
            }
        }
        if let Some(med) = median_f64(&mut ok_vals) {
            let min_ok = ok_vals
                .iter()
                .map(|&v| if spec.higher_is_better { v / med } else { med / v })
                .fold(f64::INFINITY, f64::min);
            baselines.insert(
                spec.id,
                WorkloadBaseline {
                    median: med,
                    min_ok_ratio: min_ok.max(1e-4),
                    n_ok: ok_vals.len(),
                },
            );
        }
    }

    let catalog_map: HashMap<&str, &CatalogEntry> =
        meta.catalog.iter().map(|c| (c.id.as_str(), c)).collect();

    let run_has_forged = run.relays.values().any(|r| r.metrics.contains_key("forged_dup"));
    let run_has_crash = run.relays.values().any(|r| r.metrics.contains_key("crash_probe"));
    let run_has_search = WORKLOADS
        .iter()
        .filter(|w| w.area == AreaId::Search)
        .any(|w| baselines.contains_key(w.id));
    let run_has_http = WORKLOADS
        .iter()
        .filter(|w| w.area == AreaId::Http)
        .any(|w| baselines.contains_key(w.id));

    let mut rows: Vec<ComputedRelay> = Vec::with_capacity(run.relays.len());
    let mut max_perf = 0.0_f64;

    for (id, r) in &run.relays {
        let cat = catalog_map.get(id.as_str()).copied();
        let rm = meta.benched.get(id.as_str());
        let ingest_ok = r.metrics.get("ingest").and_then(|m| m.status.as_deref()) == Some("ok");

        let mut area_scores = HashMap::new();
        let mut workload_ratios: Vec<(String, f64, String)> = Vec::new();

        for &area in &AreaId::ALL {
            let mut ratios = Vec::new();
            for spec in WORKLOADS.iter().filter(|w| w.area == area) {
                let Some(bl) = baselines.get(spec.id) else {
                    continue;
                };
                let (v, st) = metric_value(r, spec);
                let floor = 0.5 * bl.min_ok_ratio;
                let ratio_opt = if st == "ok" && let Some(val) = v && val > 0.0 {
                    Some(if spec.higher_is_better {
                        val / bl.median
                    } else {
                        bl.median / val
                    })
                } else if matches!(
                    st.as_str(),
                    "wrong" | "unverified" | "data_loss" | "failed" | "timeout"
                ) {
                    Some(floor)
                } else if st == "refused" && ingest_ok && area.is_universal() {
                    Some(floor)
                } else if fullstack
                    && !area.is_universal()
                    && matches!(st.as_str(), "unsupported" | "missing" | "refused")
                {
                    Some(floor)
                } else {
                    None
                };

                if let Some(rat) = ratio_opt {
                    ratios.push(rat);
                    workload_ratios.push((spec.label.to_owned(), rat * 100.0, st));
                }
            }
            area_scores.insert(area, geo_mean(&ratios).map(|g| g * 100.0));
        }

        let perf_index = if r.perf_skipped {
            None
        } else {
            let mut w_sum = 0.0;
            let mut ln_sum = 0.0;
            let areas: &[AreaId] = if fullstack { &AreaId::ALL } else { &AreaId::UNIVERSAL };
            for &area in areas {
                let w = if fullstack {
                    area.fullstack_weight()
                } else {
                    area.universal_weight()
                };
                if w > 0.0 && let Some(Some(sc)) = area_scores.get(&area) && *sc > 0.0 {
                    w_sum += w;
                    ln_sum += w * (*sc / 100.0).ln();
                }
            }
            if w_sum > 0.0 {
                let val = 100.0 * (ln_sum / w_sum).exp();
                if val > max_perf {
                    max_perf = val;
                }
                Some(val)
            } else {
                None
            }
        };

        let tester = r.tester.as_ref();
        let required_pass = tester.map(|t| t.required_pass).unwrap_or(0);
        let required_total = tester.map(|t| t.required_total).unwrap_or(0);
        let optional_pass = tester.map(|t| t.optional_pass).unwrap_or(0);
        let optional_total = tester.map(|t| t.optional_total).unwrap_or(0);
        let failed_checks = tester.map(|t| t.failed.clone()).unwrap_or_default();
        let validates_dup_sig = tester.and_then(|t| t.validates_dup_sig);

        let forged_m = r.metrics.get("forged_dup");
        let forged_status = forged_m.and_then(|m| m.status.clone());
        let unverified_dup_ok_true = forged_m.and_then(|m| m.unverified_dup_ok_true).unwrap_or(0);

        let cp_m = r.metrics.get("crash_probe");
        let crash_status = cp_m.and_then(|m| m.status.clone());
        let crash_recovery_ms = cp_m.and_then(|m| m.recovery_ms.or(m.v));

        let correctness_pct = if required_total > 0 {
            let bonus_tot = if validates_dup_sig.is_some() { 1 } else { 0 };
            let bonus_pass = if validates_dup_sig == Some(true) { 1 } else { 0 };
            Some(100.0 * (required_pass + bonus_pass) as f64 / (required_total + bonus_tot) as f64)
        } else {
            None
        };

        let core_read_ids = [
            "latest_1", "latest_100", "home_feed", "mentions", "thread",
            "author", "kind", "tag", "exact_id", "miss",
        ];
        let has_core_wrong = core_read_ids.iter().any(|k| {
            r.metrics.get(*k).and_then(|m| m.status.as_deref()) == Some("wrong")
        });
        let durable_commit = rm.and_then(|x| x.durable_commit);
        let forged_ok = if run_has_forged {
            forged_status.as_deref() == Some("ok")
        } else {
            true
        };
        let crash_ok = if run_has_crash {
            crash_status.as_deref() == Some("ok")
        } else {
            durable_commit != Some(false)
        };
        let qualifies_open = true;
        let qualifies_spec = !r.perf_skipped
            && r.error.is_none()
            && perf_index.is_some()
            && ingest_ok
            && !has_core_wrong
            && required_total > 0
            && required_pass * 10 >= required_total * 9
            && forged_ok;
        let qualifies_crash_safe = qualifies_spec && crash_ok;
        let qualifies_homeserver = qualifies_crash_safe
            && has_ok_in_area(r, AreaId::Private)
            && has_ok_in_area(r, AreaId::Sync)
            && (!run_has_search || has_ok_in_area(r, AreaId::Search))
            && (!run_has_http || has_ok_in_area(r, AreaId::Http));

        let mut strengths: Vec<(String, f64)> = workload_ratios
            .iter()
            .filter(|(_, _, st)| st == "ok")
            .map(|(l, v, _)| (l.clone(), *v))
            .collect();
        strengths.sort_by(|a, b| b.1.total_cmp(&a.1));
        strengths.truncate(4);

        let mut bottlenecks: Vec<(String, String)> = workload_ratios
            .iter()
            .filter(|(_, _, st)| st != "ok")
            .map(|(l, _, st)| (l.clone(), st.clone()))
            .take(3)
            .collect();
        if bottlenecks.is_empty() {
            let mut low: Vec<_> = workload_ratios.iter().map(|(l, v, _)| (l.clone(), *v)).collect();
            low.sort_by(|a, b| a.1.total_cmp(&b.1));
            for (l, v) in low.into_iter().take(2) {
                bottlenecks.push((l, format!("{v:.0} index")));
            }
        }

        let fp10 = r.footprints.get("10k");
        let fp50 = r.footprints.get("50k").or(r.footprint.as_ref());
        let fp200 = r.footprints.get("200k");

        rows.push(ComputedRelay {
            id: id.clone(),
            name: if r.name.is_empty() { id.clone() } else { r.name.clone() },
            version: r.version.clone().unwrap_or_else(|| "—".to_owned()),
            language: cat.and_then(|c| c.language.clone()).unwrap_or_else(|| "—".to_owned()),
            db: cat.and_then(|c| c.storage.clone()).unwrap_or_else(|| "—".to_owned()),
            notes: rm.and_then(|x| x.notes.clone()),
            repo: rm.and_then(|x| x.repo.clone()),
            perf_skipped: r.perf_skipped,
            error: r.error.clone(),
            perf_index,
            capability: None,
            area_scores,
            required_pass,
            required_total,
            optional_pass,
            optional_total,
            failed_checks,
            validates_dup_sig,
            forged_status,
            unverified_dup_ok_true,
            crash_status,
            crash_recovery_ms,
            durable_commit,
            correctness_pct,
            qualifies_open,
            qualifies_spec,
            qualifies_crash_safe,
            qualifies_homeserver,
            rss_10k: fp10.and_then(|f| f.rss_mb),
            rss_50k: fp50.and_then(|f| f.rss_mb),
            rss_200k: fp200.and_then(|f| f.rss_mb),
            disk_50k: fp50.and_then(|f| f.disk_mb),
            disk_200k: fp200.and_then(|f| f.disk_mb),
            kb_per_event: r.efficiency.kb_per_event,
            scale_retention_pct: r.efficiency.scale_retention_pct,
            qps_per_100mb: r.efficiency.qps_per_100mb,
            qps_10k: r.metrics.get("qps_10k").and_then(|m| m.v),
            qps_50k: r.metrics.get("qps_50k").and_then(|m| m.v),
            qps_200k: r.metrics.get("scale_read_200k").and_then(|m| m.v),
            write_evs: {
                let spec = WORKLOADS.iter().find(|w| w.id == "ingest");
                spec.and_then(|s| {
                    let (v, st) = metric_value(r, s);
                    (st == "ok").then_some(v).flatten()
                })
            },
            fanout_p99_ms: {
                let spec = WORKLOADS.iter().find(|w| w.id == "fanout_p99");
                spec.and_then(|s| {
                    let (v, st) = metric_value(r, s);
                    (st == "ok").then_some(v).flatten()
                })
            },
            top_strengths: strengths,
            bottlenecks,
        });
    }

    let denom = max_perf.max(1.0);
    for row in &mut rows {
        row.capability = match (row.perf_index, row.correctness_pct) {
            (Some(p), Some(c)) => Some(0.65 * (100.0 * p / denom) + 0.35 * c),
            (Some(p), None) => Some(100.0 * p / denom),
            _ => None,
        };
    }

    (rows, baselines)
}

pub fn parse_hash(hash: &str) -> (bool, Option<String>) {
    let h = hash.trim().trim_start_matches('#');
    if h.is_empty() {
        return (false, None);
    }
    match h {
        "overview" | "board" | "workloads" | "tests" | "every-test" | "compare" | "duel"
        | "dossier" | "areas" | "analytics" | "charts" | "scale" | "matrix" | "audit" | "spec" => {
            (false, None)
        }
        "method" | "how-it-runs" | "changes" | "what-changed" => (true, None),
        relay_id => (false, Some(relay_id.to_owned())),
    }
}

pub fn default_rival_id(
    relays: &[ComputedRelay],
    active_class: WeightClass,
    primary: Option<&str>,
) -> Option<String> {
    let mut qualifying: Vec<&ComputedRelay> = relays
        .iter()
        .filter(|r| {
            r.qualifies(active_class)
                && !r.perf_skipped
                && r.perf_index.is_some()
                && primary != Some(r.id.as_str())
        })
        .collect();
    qualifying.sort_by(|a, b| {
        b.capability
            .unwrap_or(0.0)
            .total_cmp(&a.capability.unwrap_or(0.0))
            .then_with(|| a.name.cmp(&b.name))
    });
    if let Some(first) = qualifying.first() {
        return Some(first.id.clone());
    }

    let mut fallback: Vec<&ComputedRelay> = relays
        .iter()
        .filter(|r| !r.perf_skipped && r.perf_index.is_some() && primary != Some(r.id.as_str()))
        .collect();
    fallback.sort_by(|a, b| {
        b.capability
            .unwrap_or(0.0)
            .total_cmp(&a.capability.unwrap_or(0.0))
            .then_with(|| a.name.cmp(&b.name))
    });
    fallback.first().map(|r| r.id.clone())
}

pub fn compute_workload_bullets(
    run: &RunData,
    relays: &[ComputedRelay],
    baselines: &HashMap<&'static str, WorkloadBaseline>,
    primary: &ComputedRelay,
    rival: Option<&ComputedRelay>,
    area_filter: Option<AreaId>,
    search: &str,
) -> Vec<WorkloadBulletRow> {
    let q_low = search.trim().to_ascii_lowercase();
    let mut rows = Vec::new();

    for spec in WORKLOADS {
        if let Some(area) = area_filter
            && spec.area != area
        {
            continue;
        }
        if !q_low.is_empty()
            && !spec.label.to_ascii_lowercase().contains(&q_low)
            && !spec.id.to_ascii_lowercase().contains(&q_low)
            && !spec.description.to_ascii_lowercase().contains(&q_low)
            && !spec.area.label().to_ascii_lowercase().contains(&q_low)
        {
            continue;
        }

        let mut best_val: Option<f64> = None;
        let mut leader_id: Option<String> = None;
        let mut leader_name: Option<String> = None;
        for r in relays {
            if r.perf_skipped {
                continue;
            }
            if let Some(raw_r) = run.relays.get(&r.id) {
                let (v, st) = metric_value(raw_r, spec);
                if st == "ok" && let Some(val) = v && val > 0.0 {
                    let better = match best_val {
                        None => true,
                        Some(cur) => {
                            if spec.higher_is_better {
                                val > cur
                            } else {
                                val < cur
                            }
                        }
                    };
                    if better {
                        best_val = Some(val);
                        leader_id = Some(r.id.clone());
                        leader_name = Some(compact_relay_label(r));
                    }
                }
            }
        }

        let bl = baselines.get(spec.id);
        let median_val = bl.map(|b| b.median);
        let to_pos = |val: Option<f64>| -> f32 {
            let (Some(v), Some(b)) = (val, best_val) else {
                return 0.0;
            };
            if v <= 0.0 || b <= 0.0 {
                return 0.0;
            }
            let r = if spec.higher_is_better {
                (v / b).powf(0.60)
            } else {
                (b / v).powf(0.60)
            };
            (r as f32).clamp(0.04, 1.0)
        };

        let p_raw = run.relays.get(&primary.id);
        let (p_val, p_st) = p_raw
            .map(|r| metric_value(r, spec))
            .unwrap_or((None, "missing".to_owned()));
        let p_p99 = p_raw
            .and_then(|r| r.metrics.get(spec.id))
            .and_then(|m| m.p99_ms.or_else(|| m.p99_us.map(|us| us / 1000.0)))
            .map(|ms| format!("p99 {ms:.1}ms"));

        let r_info = rival.map(|riv| {
            let (rv, rst) = run
                .relays
                .get(&riv.id)
                .map(|raw| metric_value(raw, spec))
                .unwrap_or((None, "missing".to_owned()));
            (rv, rst)
        });

        let (rival_display, delta_label, primary_wins, rival_pos) = match r_info {
            Some((Some(rv), ref rst)) if rst == "ok" => {
                let disp = format_rate(Some(rv), spec.unit);
                let pos = Some(to_pos(Some(rv)));
                if p_st == "ok" && let Some(pv) = p_val && pv > 0.0 && rv > 0.0 {
                    let ratio = if spec.higher_is_better {
                        pv / rv
                    } else {
                        rv / pv
                    };
                    let wins = ratio >= 1.0;
                    let delta = if (ratio - 1.0).abs() < 0.03 {
                        "even".to_owned()
                    } else if ratio >= 2.0 {
                        format!("{ratio:.1}x ahead")
                    } else if ratio > 1.0 {
                        format!("+{:.0}%", (ratio - 1.0) * 100.0)
                    } else if 1.0 / ratio >= 2.0 {
                        format!("{:.1}x behind", 1.0 / ratio)
                    } else {
                        format!("-{:.0}%", (1.0 - ratio) * 100.0)
                    };
                    (Some(disp), Some(delta), Some(wins), pos)
                } else {
                    (Some(disp), None, Some(false), pos)
                }
            }
            Some((_, rst)) => (Some(rst), None, (p_st == "ok").then_some(true), None),
            None => (None, None, None, None),
        };

        rows.push(WorkloadBulletRow {
            id: spec.id,
            area: spec.area,
            label: spec.label,
            description: spec.description,
            unit: spec.unit,
            higher_is_better: spec.higher_is_better,
            primary_display: if p_st == "ok" {
                format_rate(p_val, spec.unit)
            } else {
                p_st.clone()
            },
            primary_status: p_st.clone(),
            primary_p99: p_p99,
            rival_display,
            delta_label,
            primary_wins,
            leader_id,
            leader_name,
            leader_display: format_rate(best_val, spec.unit),
            median_display: format_rate(median_val, spec.unit),
            primary_pos: if p_st == "ok" { to_pos(p_val) } else { 0.0 },
            rival_pos,
            median_pos: to_pos(median_val),
        });
    }

    rows
}

pub fn sort_relays(rows: &mut [&ComputedRelay], col: SortCol, desc: bool) {
    let key_val = |r: &ComputedRelay| -> f64 {
        let raw = sort_metric_value(r, col);
        match raw {
            Some(v) => v,
            None => if desc { -1.0e12 } else { 1.0e12 },
        }
    };
    rows.sort_by(|a, b| {
        let va = key_val(a);
        let vb = key_val(b);
        if desc {
            vb.total_cmp(&va).then_with(|| a.name.cmp(&b.name))
        } else {
            va.total_cmp(&vb).then_with(|| a.name.cmp(&b.name))
        }
    });
}

pub fn sort_metric_value(r: &ComputedRelay, col: SortCol) -> Option<f64> {
    match col {
        SortCol::Capability => r.capability,
        SortCol::WriteIngest => r.write_evs,
        SortCol::Read200k => r.qps_200k.or(r.qps_50k),
        SortCol::FanoutP99 => r.fanout_p99_ms,
        SortCol::Rss200k => r.rss_200k.or(r.rss_50k),
        SortCol::Integrity => r.correctness_pct,
    }
}

pub fn compact_relay_label(r: &ComputedRelay) -> String {
    match r.id.as_str() {
        "nostr-rs-relay" => "nostr-rs".to_owned(),
        "mattn-nostr-relay" => "mattn-relay".to_owned(),
        "ditto-relay" => "ditto".to_owned(),
        _ => r.name.clone(),
    }
}

pub fn format_opt(v: Option<f64>, decimals: usize) -> String {
    match v {
        Some(x) if decimals == 0 => format!("{x:.0}"),
        Some(x) => format!("{x:.1}"),
        None => "—".to_owned(),
    }
}

pub fn format_rate(v: Option<f64>, unit: &str) -> String {
    match v {
        None => "—".to_owned(),
        Some(x) if unit == "ms" => {
            if x >= 100.0 {
                format!("{x:.0} ms")
            } else if x >= 10.0 {
                format!("{x:.1} ms")
            } else {
                format!("{x:.2} ms")
            }
        }
        Some(x) => {
            if x >= 10_000.0 {
                format!("{:.1}k {}", x / 1000.0, unit)
            } else if x >= 100.0 {
                format!("{x:.0} {unit}")
            } else {
                format!("{x:.1} {unit}")
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_live_site_data_and_checks_all_weight_classes() {
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../site/data/results.json");
        let meta_path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../site/data/meta.json");
        let txt = std::fs::read_to_string(&path).expect("site/data/results.json exists");
        let meta_txt = std::fs::read_to_string(&meta_path).expect("site/data/meta.json exists");
        let results: ResultsFile = serde_json::from_str(&txt).expect("valid results json");
        let meta: MetaFile = serde_json::from_str(&meta_txt).expect("valid meta json");
        let run = results.runs.last().expect("at least one run");
        assert!(run.relays.len() >= 16);

        let (rows, baselines) = compute_run_scores(run, &meta, WeightClass::CrashSafe);
        assert!(!rows.is_empty());
        assert!(baselines.contains_key("ingest"));
        assert!(baselines.contains_key("ingest_wraps"));
        let run_has_forged = run.relays.values().any(|r| r.metrics.contains_key("forged_dup"));
        if run_has_forged {
            assert!(baselines.contains_key("forged_dup"));
        }

        let grain = rows.iter().find(|r| r.id == "grain").expect("grain");
        if run_has_forged {
            assert_eq!(grain.forged_status.as_deref(), Some("ok"));
            assert_eq!(grain.validates_dup_sig, Some(false));
        }
        assert!(grain.qualifies_crash_safe);

        let mag = rows.iter().find(|r| r.id == "magnitude").expect("magnitude");
        if run_has_forged {
            assert_eq!(mag.forged_status.as_deref(), Some("ok"));
            assert_eq!(mag.validates_dup_sig, Some(false));
        }
        assert!(!mag.qualifies_spec);

        let strfry = rows.iter().find(|r| r.id == "strfry").expect("strfry");
        assert!(strfry.qualifies_spec);
        assert!(strfry.qualifies_crash_safe);

        let ov = compute_executive_overview(&rows);
        assert_eq!(ov.cataloged, rows.len());
        assert!(ov.crash_safe >= 2);
        assert!(ov.top_crash_safe.is_some());
        assert!(ov.leanest_crash_safe.is_some());
        assert!(ov.fastest_open_wire.is_some());

        let peers = default_compare_ids(&rows, Some("strfry"));
        assert_eq!(peers.first().map(String::as_str), Some("strfry"));
        assert_eq!(peers.len(), 4);

        let strfry_reads = read_workload_samples(run, "strfry");
        assert!(strfry_reads.len() >= 10);

        assert!(strfry.exclusion_reason(WeightClass::CrashSafe).is_empty());
        assert_eq!(mag.exclusion_reason(WeightClass::CrashSafe), "13/43 NIP-01");

        let mut crash_rows: Vec<&ComputedRelay> = rows
            .iter()
            .filter(|r| r.qualifies(WeightClass::CrashSafe))
            .collect();
        sort_relays(&mut crash_rows, SortCol::Rss200k, false);
        assert!(crash_rows[0].rss_200k.or(crash_rows[0].rss_50k).unwrap() <= crash_rows[1].rss_200k.or(crash_rows[1].rss_50k).unwrap());

        sort_relays(&mut crash_rows, SortCol::FanoutP99, false);
        assert!(crash_rows[0].fanout_p99_ms.is_some());

        let rival = default_rival_id(&rows, WeightClass::CrashSafe, Some("strfry"));
        assert!(rival.is_some());
        assert_ne!(rival.as_deref(), Some("strfry"));

        let bullets = compute_workload_bullets(
            run,
            &rows,
            &baselines,
            strfry,
            Some(grain),
            None,
            "",
        );
        assert!(bullets.len() >= 25);

        assert_eq!(parse_hash(""), (false, None));
        assert_eq!(parse_hash("#overview"), (false, None));
        assert_eq!(parse_hash("#strfry"), (false, Some("strfry".to_owned())));
        assert_eq!(parse_hash("#method"), (true, None));
        assert_eq!(parse_hash("#changes"), (true, None));
    }
}
