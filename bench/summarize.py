#!/usr/bin/env python3
"""Rebuild results/index.json from the raw files under results/runs/ or results/quick/."""
import json, sys, tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

FAMILY = {
    "ingest": "write", "ingest_wraps": "write", "ingest_burst": "write", "write_roundtrip": "write", "ingest_dup": "write", "forged_dup": "write",
    "ingest_10k": "write", "scale_ingest_200k": "write",
    "latest_1": "read", "latest_100": "read", "latest_500": "read", "home_feed": "read", "mentions": "read",
    "thread": "read", "author": "read", "kind": "read", "author_kind": "read", "tag": "read", "time_window": "read",
    "exact_id": "read", "exact_ids_100": "read", "miss": "read", "multi_filter": "read",
    "qps_10k": "read", "qps_50k": "read", "scale_read_200k": "read",
    "social_storm_qps": "mixed", "social_storm_p99": "mixed", "replaceable_churn": "mixed",
    "ephemeral_fanout": "mixed", "nip09_delete": "mixed", "nip40_expiry": "mixed",
    "fanout": "live", "fanout_p99": "live",
    "idle": "connections", "slow_consumer_p99": "connections", "wide_filter": "connections",
    "dm_inbox": "private", "dm_catchup": "private",
    "concord_page": "private", "concord_paging": "private", "dm_ids": "private", "count": "private",
    "nip70_protected": "private", "nip62_vanish": "private",
    "neg_light_90": "sync", "neg_heavy_90": "sync",
    "search_term": "search", "search_phrase": "search", "search_scoped": "search",
    "http_nip11_under_load": "http", "blossom_roundtrip": "http",
    "crash_probe": "integrity",
}


def status(r):
    if not r.get("supported", True):
        return "unsupported"
    d = r.get("detail", {})
    w = r.get("workload")
    if d.get("reason") == "stage3_timeout" or d.get("timeout"):
        return "timeout"
    if d.get("reason") == "stage3_refused":
        return "refused"
    if w == "forged_dup":
        if d.get("acked", 0) == 0 or d.get("unacked"):
            return "refused"
        if d.get("accepted_forged", 0) > 0 or d.get("corrupted_stored", 0) > 0 or d.get("forged_live_leaked", 0) > 0:
            return "unverified"
        if d.get("missing_after_forged", 0) > d.get("ok_false_benign", 0):
            return "wrong"
        if d.get("ok_false_refused", 0) > 0.01 * max(1, d.get("sent", 0)):
            return "refused"
        return "ok"
    if r.get("command") == "load":
        if d.get("acked", 0) == 0:
            return "refused"
        refused = d.get("ok_false_refused", 0)
        if refused > 0.01 * max(1, d.get("sent", 0)) or d.get("unacked"):
            return "refused"
        return "ok"
    if w in ("nip62_vanish", "nip70_protected") and not r.get("supported", True):
        return "unsupported"
    if r.get("errors") or r.get("mismatches") or d.get("missed") or d.get("subscribers_failed"):
        return "wrong"
    return "ok" if r.get("ok", True) else "wrong"


def private_giftwraps(rid):
    f = ROOT / "relays" / rid / "relay.toml"
    return f.exists() and bool(tomllib.loads(f.read_text(encoding="utf-8")).get("private_giftwraps"))


def parse_bench_jsonl(path, private=False):
    out = {}
    if not path.exists():
        return out
    loads = []
    for line in path.read_text(encoding="utf-8").splitlines():
        if not line.startswith("{"):
            continue
        r = json.loads(line)
        w = r["workload"]
        if r.get("command") == "load" and w == "ingest" and path.name == "relay-bench.jsonl":
            loads.append(r)
            continue
        lat = r.get("lat_us") or {}
        d = r.get("detail", {})
        cmd = r.get("command")
        if w in ("slow_consumer_p99", "social_storm_p99"):
            p99 = lat.get("p99")
            val = (p99 / 1000.0) if p99 is not None else (r.get("ops_per_s") or None)
        else:
            val = r.get("ops_per_s")
        st = status(r)
        m = {"v": val, "p50_us": lat.get("p50"), "p99_us": lat.get("p99"),
             "status": st, "errors": r.get("errors", 0), "mismatches": r.get("mismatches", 0)}
        if d.get("server_ops_per_s") is not None:
            m["server_v"] = d.get("server_ops_per_s")
        if w == "fanout":
            m.update(missed=d.get("missed"), deliveries=d.get("deliveries"))
            p99 = lat.get("p99")
            out["fanout_p99"] = {
                "v": (p99 / 1000.0) if p99 else None,
                "p99_us": p99,
                "status": m["status"],
                "errors": m["errors"],
                "mismatches": m["mismatches"],
                "missed": d.get("missed"),
                "deliveries": d.get("deliveries"),
            }
        if w == "ingest_dup":
            m.update(refused=d.get("ok_false_refused"))
        if w == "forged_dup":
            m.update(
                accepted_forged=d.get("accepted_forged", 0),
                corrupted_stored=d.get("corrupted_stored", 0),
                forged_live_leaked=d.get("forged_live_leaked", 0),
                missing_after_forged=d.get("missing_after_forged", 0),
                unverified_dup_ok_true=d.get("unverified_dup_ok_true", d.get("ok_true", 0)),
                rejected=d.get("ok_false_benign", d.get("ok_false_duplicate_or_replaced", 0)),
            )
        if "auth_accepted" in d:
            m["auth"] = {k: d.get(f"auth_{k}", 0) for k in ("accepted", "unasked", "refused")}
        out[w] = m
    if loads:
        def load_entry(r):
            lat = r.get("lat_us") or {}
            return {"v": r.get("ops_per_s"), "p50_us": lat.get("p50"), "p99_us": lat.get("p99"),
                    "status": status(r), "errors": r.get("errors", 0), "mismatches": 0,
                    "ops": r.get("ops", 0), "refused": r.get("detail", {}).get("ok_false_refused", 0)}
        out["ingest"] = load_entry(loads[0])
        if len(loads) > 1:
            out["ingest_wraps"] = load_entry(loads[1])
    for w, m in out.items():
        m["family"] = FAMILY.get(w, "other")
        if private and m["family"] == "private" and w not in ("ingest_wraps", "nip70_protected", "nip62_vanish") and m["status"] != "ok" and not (m.get("auth") or {}).get("accepted"):
            m["raw_status"], m["status"] = m["status"], "private"
    return out


def crash_probe_metric(rd_relay):
    lf, qf, mf = rd_relay / "crash-load.jsonl", rd_relay / "crash-query.jsonl", rd_relay / "crash-meta.json"
    if not lf.exists() and not mf.exists():
        return None
    load_rows = [json.loads(l) for l in lf.read_text(encoding="utf-8").splitlines() if l.startswith("{")] if lf.exists() else []
    query_rows = [json.loads(l) for l in qf.read_text(encoding="utf-8").splitlines() if l.startswith("{")] if qf.exists() else []
    meta = json.loads(mf.read_text(encoding="utf-8")) if mf.exists() else {}
    lr = load_rows[-1] if load_rows else None
    qr = query_rows[-1] if query_rows else None
    sent_ok = (lr or {}).get("detail", {}).get("ok_true", 0)
    if sent_ok == 0:
        return {"v": None, "status": "refused", "family": "integrity", "sent": 0, "survived": 0}
    if not qr or qr.get("errors", 0) > 0:
        return {"v": None, "status": "failed", "family": "integrity", "sent": sent_ok, "survived": 0}
    survived = qr.get("detail", {}).get("events_returned", 0)
    set_mis = qr.get("detail", {}).get("set_mismatch", 0)
    if set_mis > 0 or survived < sent_ok:
        return {"v": None, "status": "data_loss", "family": "integrity", "sent": sent_ok, "survived": survived,
                "lost": max(0, sent_ok - survived), "recovery_ms": meta.get("recovery_ms")}
    if qr.get("mismatches", 0) > 0:
        return {"v": meta.get("recovery_ms"), "status": "wrong", "family": "integrity", "sent": sent_ok,
                "survived": survived, "lost": 0, "order_mismatch": qr["mismatches"], "recovery_ms": meta.get("recovery_ms")}
    return {"v": meta.get("recovery_ms"), "status": "ok", "family": "integrity",
            "sent": sent_ok, "survived": survived, "recovery_ms": meta.get("recovery_ms")}


def tester(path):
    if not path.exists():
        return None
    rows = [json.loads(l) for l in path.read_text(encoding="utf-8").splitlines() if l.startswith("{")]
    if not rows:
        return None
    req = [r for r in rows if r.get("required")]
    opt = [r for r in rows if not r.get("required")]
    return {"required_pass": sum(r["pass"] is True for r in req), "required_total": len(req),
            "optional_pass": sum(r["pass"] is True for r in opt), "optional_total": len(opt),
            "failed": [r["test"] for r in req if r["pass"] is not True]}


def roundtrip(path):
    if not path.exists():
        return None
    r = json.loads(path.read_text(encoding="utf-8"))["results"][0]
    return {"v": r["events_per_second"], "p50_ms": r["p50_latency_ms"], "p99_ms": r["p99_latency_ms"],
            "status": "ok" if r["errors"] == 0 and r["success_rate"] >= 99.9 else "wrong", "family": "write"}


def compute_efficiency(res, metrics, s):
    fps = res.get("footprints") or ({"50k": res["footprint"]} if res.get("footprint") else {})
    eff = {}
    r10 = (fps.get("10k") or {}).get("rss_mb")
    r50 = (fps.get("50k") or res.get("footprint") or {}).get("rss_mb")
    r200 = (fps.get("200k") or {}).get("rss_mb")
    q50 = (metrics.get("qps_50k") or {})
    q200 = (metrics.get("scale_read_200k") or {})
    s1_n = s.get("stage1_events", 10000)
    s2_pub = s.get("stage2_public_events", 40000)
    wraps = s.get("wraps_events", 10000)
    s3_delta = s.get("stage3_delta_events", 150000)
    if r10 is not None and r200 is not None and q200.get("status") == "ok":
        denom = max(1, (s2_pub - s1_n) + wraps + s3_delta)
        bpe = max(64.0, ((r200 - r10) * 1048576.0) / denom)
        eff["bytes_per_event"] = round(bpe, 1)
        eff["kb_per_event"] = round(bpe / 1024.0, 2)
    elif r10 is not None and r50 is not None and (metrics.get("ingest") or {}).get("status") == "ok":
        denom = max(1, (s2_pub - s1_n) + wraps)
        bpe = max(64.0, ((r50 - r10) * 1048576.0) / denom)
        eff["bytes_per_event"] = round(bpe, 1)
        eff["kb_per_event"] = round(bpe / 1024.0, 2)
    if q50.get("status") == "ok" and q200.get("status") == "ok" and q50.get("v") and q200.get("v"):
        eff["scale_retention_pct"] = round(100.0 * q200["v"] / q50["v"], 1)
    if q50.get("status") == "ok" and q50.get("v") and r50 is not None:
        eff["qps_per_100mb"] = round(q50["v"] / max(0.05, r50 / 100.0), 1)
    return fps, eff


def first_line(s):
    lines = (s or "").strip().splitlines()
    return lines[0][:300] if lines else None


def nip11(d):
    d = d or {}
    return {k: d.get(k) for k in ("software", "version", "supported_nips")}


def main():
    quick = sys.argv[1:] == ["quick"]
    runs = []
    base = ROOT / "results" / ("quick" if quick else "runs")
    for rd in sorted(p for p in base.iterdir() if (p / "run.json").exists()) if base.exists() else []:
        meta = json.loads((rd / "run.json").read_text(encoding="utf-8"))
        s = meta.get("settings") or {}
        relays = {}
        for rid in sorted(p.name for p in rd.iterdir() if (p / "result.json").exists()):
            res = json.loads((rd / rid / "result.json").read_text(encoding="utf-8"))
            bpath = rd / rid / "bench.jsonl"
            if not bpath.exists():
                bpath = rd / rid / "relay-bench.jsonl"
            metrics = parse_bench_jsonl(bpath, private_giftwraps(rid))
            if "write_roundtrip" not in metrics:
                rt = roundtrip(rd / rid / "nostr-bench-peak.json")
                if rt:
                    metrics["write_roundtrip"] = rt
            cp = crash_probe_metric(rd / rid)
            if cp:
                metrics["crash_probe"] = cp
            fps, eff = compute_efficiency(res, metrics, s)
            t_res = tester(rd / rid / "relay-tester.jsonl")
            fd = metrics.get("forged_dup")
            if t_res is not None and fd and fd.get("status") == "ok":
                t_res["validates_dup_sig"] = (fd.get("unverified_dup_ok_true", 0) == 0)
            relays[rid] = {
                "name": res.get("name", rid), "version": res.get("version"), "commit": res.get("commit"),
                "activity": res.get("activity"), "nip11": nip11(res.get("nip11_default") or res.get("nip11")),
                "footprint": res.get("footprint"), "footprints": fps, "efficiency": eff,
                "metrics": metrics, "perf_skipped": res.get("perf_skipped", False),
                "tester": t_res,
                "error": first_line(res.get("error")), "error_default": first_line(res.get("error_default")),
            }
        runs.append({"date": meta["date"], "host": meta.get("host"), "tools": meta.get("tools"),
                     "settings": meta.get("settings"), "capability": meta.get("capability"), "relays": relays})
    out = (base if quick else ROOT / "results") / "index.json"
    out.write_text(json.dumps({"runs": runs}, separators=(",", ":")), encoding="utf-8")
    print(f"index.json: {len(runs)} runs", file=sys.stderr)


if __name__ == "__main__":
    main()
