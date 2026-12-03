#!/usr/bin/env python3
"""Run-to-run headlines: Field-Median = 100 normalization + 0.5x slowest anti-survivorship floor."""
import json, math, sys, tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

AREAS = {
    "Writing": [("ingest", 1), ("ingest_wraps", 1), ("ingest_burst", 1), ("write_roundtrip", 1), ("ingest_dup", 1), ("forged_dup", 1)],
    "Reading & scale": [
        *[(t, 1) for t in ("latest_1", "latest_100", "latest_500", "home_feed", "mentions", "thread",
                           "author", "kind", "author_kind", "tag", "time_window", "exact_id",
                           "exact_ids_100", "miss", "multi_filter", "scale_read_200k")]
    ],
    "Mixed & lifecycle": [
        ("social_storm_qps", 1), ("social_storm_p99", 0), ("replaceable_churn", 1),
        ("ephemeral_fanout", 1), ("nip09_delete", 1), ("nip40_expiry", 1),
    ],
    "Live delivery": [("fanout", 0), ("fanout_p99", 0)],
    "Resilience & connections": [("idle", 1), ("slow_consumer_p99", 0), ("wide_filter", 1)],
    "Private auth & vanish": [
        ("dm_inbox", 1), ("dm_catchup", 1), ("dm_ids", 1),
        ("concord_page", 1), ("concord_paging", 1), ("count", 1), ("nip70_protected", 1), ("nip62_vanish", 1),
    ],
    "NIP-77 sync": [("neg_light_90", 1), ("neg_heavy_90", 1)],
    "NIP-50 search": [("search_term", 1), ("search_phrase", 1), ("search_scoped", 1)],
    "HTTP & Blossom": [("http_nip11_under_load", 1), ("blossom_roundtrip", 1)],
}
UNIVERSAL_WEIGHTS = {
    "Writing": 0.22,
    "Reading & scale": 0.28,
    "Mixed & lifecycle": 0.20,
    "Live delivery": 0.15,
    "Resilience & connections": 0.15,
}
FULLSTACK_WEIGHTS = {
    "Writing": 0.16,
    "Reading & scale": 0.20,
    "Mixed & lifecycle": 0.15,
    "Live delivery": 0.12,
    "Resilience & connections": 0.10,
    "Private auth & vanish": 0.10,
    "NIP-77 sync": 0.07,
    "NIP-50 search": 0.06,
    "HTTP & Blossom": 0.04,
}
CORE_PENALIZED_AREAS = {"Writing", "Reading & scale", "Mixed & lifecycle", "Live delivery", "Resilience & connections"}
NAMES = {
    "ingest": "public bulk ingest", "ingest_burst": "burst ingest (lock-step)", "ingest_dup": "duplicate resends",
    "forged_dup": "forged-sig duplicate reject", "write_roundtrip": "one-at-a-time writes",
    "latest_1": "newest event", "latest_100": "newest 100", "latest_500": "newest 500",
    "home_feed": "home timeline (50 authors)", "mentions": "mentions & replies (#p)", "thread": "thread tree (#e)",
    "author": "by-author reads", "kind": "by-kind reads", "author_kind": "author+kind reads",
    "tag": "tag reads", "time_window": "time-window reads", "exact_id": "by-id reads",
    "exact_ids_100": "100-id reads", "miss": "no-match reads", "multi_filter": "multi-filter REQs",
    "scale_read_200k": "200k scale read sentinel",
    "social_storm_qps": "social storm reads", "social_storm_p99": "social storm live p99",
    "replaceable_churn": "replaceable 30023 churn", "ephemeral_fanout": "ephemeral kind 20001",
    "nip09_delete": "NIP-09 deletion + zero leak", "nip40_expiry": "NIP-40 expiry enforcement",
    "fanout": "live fan-out (p50)", "fanout_p99": "live fan-out (p99)",
    "idle": "idle connections", "slow_consumer_p99": "slow-consumer p99", "wide_filter": "wide-filter guard",
    "crash_probe": "SIGKILL crash recovery", "ingest_wraps": "gift-wrap ingest",
    "dm_inbox": "gift-wrap inbox", "dm_catchup": "inbox catch-up", "dm_ids": "gift wraps by id",
    "concord_page": "community page", "concord_paging": "community paging", "count": "COUNT",
    "nip70_protected": "NIP-70 protected events", "nip62_vanish": "NIP-62 vanish erasure",
    "neg_light_90": "negentropy (small)", "neg_heavy_90": "negentropy (large)",
    "search_term": "NIP-50 term search", "search_phrase": "NIP-50 phrase search", "search_scoped": "NIP-50 scoped search",
    "http_nip11_under_load": "HTTP NIP-11 under load", "blossom_roundtrip": "Blossom PUT+GET",
}
MOVE = 0.10
TEST_MOVE = 0.50
BAD_STATUS = ("wrong", "refused", "unverified", "data_loss", "failed", "timeout")
LOWER_BETTER = {"fanout", "fanout_p99", "social_storm_p99", "slow_consumer_p99", "crash_probe"}


def value(r, tid):
    metrics = r.get("metrics") or {}
    if tid == "fanout_p99":
        m = metrics.get("fanout_p99")
        if m and m.get("v") is not None:
            return m.get("v"), m.get("status", "missing")
        fm = metrics.get("fanout")
        if fm and fm.get("p99_us"):
            return fm["p99_us"] / 1000.0, fm.get("status", "missing")
        return None, (m or fm or {}).get("status", "missing")
    m = metrics.get(tid)
    if not m:
        return None, "missing"
    if tid == "fanout":
        return (m.get("p50_us") or 0) / 1000.0 or None, m.get("status", "missing")
    return m.get("v"), m.get("status", "missing")


def median(xs):
    if not xs:
        return None
    s = sorted(xs)
    k = len(s) >> 1
    return s[k] if len(s) % 2 else (s[k - 1] + s[k]) / 2.0


def run_stats(run):
    stats = {}
    for area_tests in AREAS.values():
        for tid, up in area_tests:
            vals = []
            for r in run.get("relays", {}).values():
                if r.get("perf_skipped"):
                    continue
                v, st = value(r, tid)
                if st == "ok" and v and v > 0:
                    vals.append(v)
            med = median(vals)
            if med:
                ok_ratios = [(v / med if up else med / v) for v in vals]
                stats[tid] = (med, min(ok_ratios))
            else:
                stats[tid] = (None, None)
    return stats


def ratio(r, stats, area_name, tid, up, fullstack=False):
    v, st = value(r, tid)
    med, min_ok = stats.get(tid, (None, None))
    if not med:
        return None
    if st == "ok" and v and v > 0:
        return v / med if up else med / v
    floor = 0.5 * min_ok
    if st in ("wrong", "unverified", "data_loss", "failed", "timeout"):
        return floor
    ingest_ok = (r.get("metrics") or {}).get("ingest", {}).get("status") == "ok"
    if st == "refused" and ingest_ok and area_name in CORE_PENALIZED_AREAS:
        return floor
    if fullstack and area_name not in CORE_PENALIZED_AREAS and st in ("unsupported", "missing", "refused"):
        return floor
    return None


def geo(xs):
    return math.exp(sum(math.log(x) for x in xs) / len(xs)) if xs else None


def index(r, stats, fullstack=False):
    if r.get("perf_skipped"):
        return None
    weights = FULLSTACK_WEIGHTS if fullstack else UNIVERSAL_WEIGHTS
    areas = {}
    for name, tests in AREAS.items():
        if name not in weights:
            continue
        vals = [x for t, up in tests if (x := ratio(r, stats, name, t, up, fullstack=fullstack)) is not None]
        areas[name] = geo(vals)
    parts = [(weights[k], v) for k, v in areas.items() if v]
    wsum = sum(w for w, _ in parts)
    overall = 100 * math.exp(sum(w * math.log(v) for w, v in parts) / wsum) if parts and wsum else None
    return {"overall": overall, **{k: v and 100 * v for k, v in areas.items()}}


def cap_scores():
    crit = tomllib.loads((ROOT / "capability" / "criteria.toml").read_text(encoding="utf-8"))["criterion"]
    out = {}
    for f in (ROOT / "capability" / "relays").glob("*.toml"):
        s = tomllib.loads(f.read_text(encoding="utf-8")).get("scores", {})
        out[f.stem] = round(100 * sum(c["weight"] * s.get(c["id"], 0) for c in crit) / (3 * sum(c["weight"] for c in crit)))
    return out


def is_strict_durable(rid, r, benched):
    if r.get("perf_skipped") or (benched.get(rid) or {}).get("durable_commit") is False:
        return False
    t = r.get("tester") or {}
    if not t.get("required_total") or (100.0 * t["required_pass"] / t["required_total"]) < 90.0:
        return False
    m = r.get("metrics") or {}
    if m.get("forged_dup", {}).get("status") != "ok":
        return False
    cp = m.get("crash_probe")
    return not cp or cp.get("status") == "ok"


def pct(a, b):
    return f"{'+' if b >= a else '−'}{abs(b / a - 1) * 100:.0f}%"


def n(v):
    return f"{v:,.0f}" if v >= 100 else f"{v:.3g}"


def diff(prev, cur, caps_prev, caps_cur, benched):
    items = []
    sp, sc = run_stats(prev), run_stats(cur)
    idx_p = {k: index(r, sp) for k, r in prev["relays"].items()}
    idx_c = {k: index(r, sc) for k, r in cur["relays"].items()}
    names = {k: r.get("name", k) for k, r in {**prev["relays"], **cur["relays"]}.items()}

    for rid in sorted(set(cur["relays"]) - set(prev["relays"])):
        items.append({"relay": rid, "kind": "new", "good": None, "weight": 50,
                      "text": f"{names[rid]} joins the bench" + (f" at {n(idx_c[rid]['overall'])}" if idx_c[rid] and idx_c[rid]["overall"] else "")})
    for rid in sorted(set(prev["relays"]) - set(cur["relays"])):
        items.append({"relay": rid, "kind": "gone", "good": None, "weight": 20, "text": f"{names[rid]} wasn't in this run"})

    for rid in sorted(set(cur["relays"]) & set(prev["relays"])):
        a, b = prev["relays"][rid], cur["relays"][rid]
        name = names[rid]
        if a.get("version") != b.get("version") and b.get("version"):
            items.append({"relay": rid, "kind": "version", "good": None, "weight": 40,
                          "text": f"{name} {a.get('version') or '?'} → {b['version']}"})
        if b.get("error") and not a.get("error"):
            items.append({"relay": rid, "kind": "broke", "good": False, "weight": 90, "text": f"{name}'s perf run failed: {b['error'][:120]}"})
        elif a.get("error") and not b.get("error"):
            items.append({"relay": rid, "kind": "fixed", "good": True, "weight": 60, "text": f"{name} runs again"})
        ia, ib = idx_p.get(rid), idx_c.get(rid)
        if ia and ib and ia["overall"] and ib["overall"] and abs(ib["overall"] / ia["overall"] - 1) >= MOVE:
            up = ib["overall"] > ia["overall"]
            area = max((k for k in UNIVERSAL_WEIGHTS if ia.get(k) and ib.get(k)), key=lambda k: abs(math.log(ib[k] / ia[k])), default=None)
            items.append({"relay": rid, "kind": "perf", "good": up, "weight": 70 + 20 * abs(math.log(ib["overall"] / ia["overall"])),
                          "text": f"{name} index {n(ia['overall'])} → {n(ib['overall'])} ({pct(ia['overall'], ib['overall'])})"
                                  + (f", mostly {area.lower()}" if area else "")})
        broke, fixed = [], []
        for tid, label in NAMES.items():
            va, sa = value(a, tid)
            vb, sb = value(b, tid)
            if sa == "ok" and sb in BAD_STATUS:
                broke.append(label)
            elif sa in BAD_STATUS and sb == "ok":
                fixed.append(label)
            elif sa == sb == "ok" and va and vb and tid not in ("fanout", "fanout_p99") and abs(vb / va - 1) >= TEST_MOVE and not (ia and ib and ia["overall"] and ib["overall"] and abs(ib["overall"] / ia["overall"] - 1) >= MOVE):
                items.append({"relay": rid, "kind": "test", "good": (vb < va) if tid in LOWER_BETTER else (vb > va), "weight": 30,
                              "text": f"{name}: {label} {n(va)} → {n(vb)} ({pct(va, vb)})"})
        if broke:
            items.append({"relay": rid, "kind": "test", "good": False, "weight": 80,
                          "text": f"{name} now fails {len(broke)} test{'s' if len(broke) > 1 else ''}: {', '.join(broke[:4])}"})
        if fixed:
            items.append({"relay": rid, "kind": "test", "good": True, "weight": 75,
                          "text": f"{name} fixed {len(fixed)} test{'s' if len(fixed) > 1 else ''}: {', '.join(fixed[:4])}"})
        ta, tb = a.get("tester") or {}, b.get("tester") or {}
        if ta.get("required_total") and tb.get("required_total") and ta["required_pass"] != tb["required_pass"]:
            d = tb["required_pass"] - ta["required_pass"]
            items.append({"relay": rid, "kind": "correct", "good": d > 0, "weight": 85,
                          "text": f"{name} {'passes' if d > 0 else 'fails'} {abs(d)} required check{'s' if abs(d) > 1 else ''} ({tb['required_pass']}/{tb['required_total']})"})
        if caps_prev and caps_cur and rid in caps_prev and rid in caps_cur and caps_prev[rid] != caps_cur[rid]:
            items.append({"relay": rid, "kind": "capability", "good": caps_cur[rid] > caps_prev[rid], "weight": 45,
                          "text": f"{name} capability {caps_prev[rid]} → {caps_cur[rid]}"})

    lead = lambda idx, filt=None: max((k for k, v in idx.items() if v and v["overall"] and (filt is None or filt(k))), key=lambda k: idx[k]["overall"], default=None)
    lp, lc = lead(idx_p), lead(idx_c)
    if lc and lp != lc:
        items.append({"relay": lc, "kind": "lead", "good": True, "weight": 95, "text": f"{names[lc]} takes the top overall index from {names.get(lp, lp)}"})
    return sorted(items, key=lambda i: -i["weight"])


def first_run(cur, caps, benched):
    sc = run_stats(cur)
    idx = {k: index(r, sc) for k, r in cur["relays"].items()}
    names = {k: r.get("name", k) for k, r in cur["relays"].items()}
    durable_top = sorted((k for k, v in idx.items() if v and v["overall"] and is_strict_durable(k, cur["relays"][k], benched)),
                         key=lambda k: -idx[k]["overall"])[:3]
    items = [{"relay": k, "kind": "lead", "good": True, "weight": 100 - i,
              "text": f"#{i + 1} Strict Durable: {names[k]} at {n(idx[k]['overall'])} (field median = 100)"} for i, k in enumerate(durable_top)]
    fs_idx = {k: index(r, sc, fullstack=True) for k, r in cur["relays"].items()}
    fs_top = sorted((k for k, r in cur["relays"].items()
                     if is_strict_durable(k, r, benched)
                     and (r.get("metrics") or {}).get("dm_inbox", {}).get("status") == "ok"
                     and (r.get("metrics") or {}).get("neg_light_90", {}).get("status") == "ok"
                     and (r.get("metrics") or {}).get("search_term", {}).get("status") == "ok"
                     and (caps or {}).get(k, 0) >= 65
                     and fs_idx.get(k) and fs_idx[k]["overall"]),
                    key=lambda k: -fs_idx[k]["overall"])
    if fs_top:
        items.append({"relay": fs_top[0], "kind": "lead", "good": True, "weight": 90,
                      "text": f"Full-Stack Homeserver leader: {names[fs_top[0]]} at {n(fs_idx[fs_top[0]]['overall'])}"})
    full = [k for k, r in cur["relays"].items() if (t := r.get("tester") or {}).get("required_total") and t["required_pass"] == t["required_total"]]
    if full:
        items.append({"relay": None, "kind": "correct", "good": True, "weight": 60,
                      "text": f"43/43 NIP-01 checks pass: {', '.join(sorted(names[k] for k in full))}"})
    return items


def benched_meta():
    out = {}
    for d in (ROOT / "relays").iterdir():
        if (d / "relay.toml").exists():
            out[d.name] = tomllib.loads((d / "relay.toml").read_text(encoding="utf-8"))
    return out


def compute(index_json):
    runs = sorted(index_json["runs"], key=lambda r: r["date"])
    caps_now = cap_scores()
    benched = benched_meta()
    out = []
    for i, cur in enumerate(runs):
        caps_cur = cur.get("capability") or (caps_now if i == len(runs) - 1 else None)
        if i == 0:
            items = first_run(cur, caps_cur, benched)
            prev_date = None
        else:
            prev = runs[i - 1]
            items = diff(prev, cur, prev.get("capability"), caps_cur, benched)
            prev_date = prev["date"]
        out.append({"date": cur["date"], "prev": prev_date, "relays": len(cur["relays"]), "items": items})
    return {"runs": out[::-1]}


def main():
    quick = sys.argv[1:] == ["quick"]
    idx = ROOT / "results" / ("quick/index.json" if quick else "index.json")
    data = compute(json.loads(idx.read_text(encoding="utf-8")) if idx.exists() else {"runs": []})
    print(json.dumps(data, indent=1, ensure_ascii=False))


if __name__ == "__main__":
    main()
