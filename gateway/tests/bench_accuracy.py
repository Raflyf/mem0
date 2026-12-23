"""Reusable live Golden Benchmark for the Mem0 VPS gateway.

Measures:
- Recall@5 & MRR@5 on golden cross-domain queries
- Noise@5 (foreign app_id leakage when querying app_id="rafly-workspace")
- Temporal@1 (newest mem0 release ranks ahead of stale v0.1.0/v0.1.1/v0.1.5)
- Kind Misclass % (error_resolution rows carrying zero real error signal)
- Search latency p50 / p95 (ms) and recent POST /memories telemetry

Exits cleanly (code 0) with a SKIP notice when MEM0_VPS_URL / MEM0_SERVER_API_KEY
are absent unless --require-live is passed.
"""
from __future__ import annotations

import argparse
import json
import os
import re
import statistics
import sys
import time
import urllib.error
import urllib.request
from collections import Counter
from pathlib import Path
from typing import Any, Dict, List, Optional, Tuple

_ERROR_SIGNAL_RE = re.compile(
    r"\b(?:errors?|bugs?|fail(?:s|ed|ing|ure)?|fix(?:es|ed|ing)?|hotfix|crash(?:es|ed|ing)?|"
    r"exceptions?|timeouts?|timed?\s*out|nameerror|typeerror|valueerror|keyerror|"
    r"syntax(?:error)?|traceback|panic|broken|clipping|clipped|truncat(?:ed|ion)|"
    r"denied|blocked|reject(?:ed|s)?|mismatch|invalid|missing|duplicate|issues?|"
    r"problems?|regressions?|leak(?:s|ed|ing)?|outages?|corrupt(?:ed|ion)?|hung|"
    r"stuck|oom|garbled|unreadable|overflow|deadlock|race\s+condition|conflicts?|"
    r"wrong|misclassif(?:ied|ication)|retry\s+storm|high\s+latency|tail\s+latency|"
    r"bottlenecks?|not\s+working|unable\s+to|cannot\s+(?:connect|load|start|find|read|write|parse|open|run)|"
    r"400|401|403|404|408|409|422|429|500|502|503|504|e\d{4}|"
    r"perbaikan|gagal|rusak|ngebug|terpotong|macet|bocor)\b",
    re.IGNORECASE,
)

# (query, expected_substrings_any, app_id_scope_or_None)
GOLDEN_QUERIES: List[Tuple[str, Tuple[str, ...], Optional[str]]] = [
    ("LOCAL_EMBED_TIMEOUT llm_proxy.py NameError", ("LOCAL_EMBED_TIMEOUT",), None),
    ("linked_memory_ids Dockerfile site-packages", ("linked_memory_ids",), None),
    ("NODE DETAIL clipping left_to_right graph.rs", ("graph.rs", "NODE DETAIL", "clipping"), None),
    ("MEM0_DREAMING_ENABLED review queue", ("dreaming", "MEM0_DREAMING_ENABLED"), None),
    ("supermemory integration self learning", ("supermemory",), None),
    ("scoped key access audit", ("scoped", "access key", "m0k_"), None),
    ("Mem0 release latest version", ("0.1.7", "0.1.6", "0.1.5"), "rafly-workspace"),
    ("PowerShell 5.1 command chaining &&", ("PowerShell", "semicolon", "&&"), "rafly-workspace"),
    ("native updater sha256 msiexec", ("msiexec", "sha256", "updater"), "rafly-workspace"),
    ("Qwen3-Embedding llama-server local fallback", ("Qwen3", "llama-server"), None),
    ("lexical_hybrid_fuse BM25 RRF", ("lexical_hybrid_fuse", "RRF", "BM25"), None),
    ("bi-temporal valid_until superseded_by", ("valid_until", "superseded_by", "bi-temporal"), None),
    ("core_memory budget reflect_memories", ("core_memory", "reflect"), None),
    ("Hermes excluded do not touch", ("hermes",), "rafly-workspace"),
    ("safe-delete Recycle Bin junction", ("safe-delete", "junction", "Recycle"), "rafly-workspace"),
]


def _load_env(env_file: Path) -> Dict[str, str]:
    out = dict(os.environ)
    if env_file.is_file():
        for raw in env_file.read_text(encoding="utf-8", errors="replace").splitlines():
            line = raw.strip()
            if not line or line.startswith("#") or "=" not in line:
                continue
            k, v = line.split("=", 1)
            out.setdefault(k.strip(), v.strip().strip('"').strip("'"))
    return out


def _req(base: str, key: str, method: str, path: str, body: Optional[Dict[str, Any]] = None) -> Tuple[Any, float]:
    headers = {"Authorization": f"Bearer {key}", "Accept": "application/json"}
    data = None
    if body is not None:
        headers["Content-Type"] = "application/json"
        data = json.dumps(body).encode("utf-8")
    req = urllib.request.Request(base + path, data=data, headers=headers, method=method)
    t0 = time.perf_counter()
    with urllib.request.urlopen(req, timeout=30) as resp:
        payload = json.loads(resp.read().decode("utf-8"))
    return payload, (time.perf_counter() - t0) * 1000.0


def _pct(values: List[float], q: float) -> float:
    if not values:
        return 0.0
    s = sorted(values)
    idx = min(len(s) - 1, max(0, int(len(s) * q)))
    return s[idx]


def run_benchmark(base: str, key: str) -> Dict[str, Any]:
    health, _ = _req(base, key, "GET", "/health")
    mems: List[Dict[str, Any]] = []
    for page in range(1, 25):
        res, _ = _req(base, key, "GET", f"/v1/memories/?page={page}&page_size=100")
        batch = res.get("results") or []
        mems.extend(batch)
        if len(batch) < 100:
            break

    kinds = Counter()
    err_total = 0
    err_misclass = 0
    for m in mems:
        md = m.get("metadata") or {}
        k = str(md.get("kind") or md.get("type") or "missing").lower()
        kinds[k] += 1
        if k == "error_resolution":
            err_total += 1
            if not _ERROR_SIGNAL_RE.search(str(m.get("memory") or "")):
                err_misclass += 1

    # Recall@5, MRR@5, search latency, workspace noise@5
    hits = 0
    rr_sum = 0.0
    latencies: List[float] = []
    scoped_checked = 0
    scoped_leaked = 0

    for query, needles, app_scope in GOLDEN_QUERIES:
        payload: Dict[str, Any] = {"query": query, "user_id": "rafly", "top_k": 5}
        if app_scope:
            payload["app_id"] = app_scope
        res, ms = _req(base, key, "POST", "/v1/memories/search/", payload)
        latencies.append(ms)
        rows = res.get("results") or []
        rank = 0
        for idx, row in enumerate(rows, start=1):
            txt = str(row.get("memory") or "").lower()
            if any(n.lower() in txt for n in needles) and rank == 0:
                rank = idx
            if app_scope:
                scoped_checked += 1
                row_app = str(row.get("app_id") or (row.get("metadata") or {}).get("app_id") or "")
                if row_app and row_app != app_scope:
                    scoped_leaked += 1
        if rank > 0:
            hits += 1
            rr_sum += 1.0 / rank

    # Explicit workspace isolation probe across multiple queries
    for q in ("Mem0 release", "gateway search", "desktop monitor", "project setup"):
        res, ms = _req(base, key, "POST", "/v1/memories/search/", {
            "query": q, "user_id": "rafly", "app_id": "rafly-workspace", "top_k": 5
        })
        latencies.append(ms)
        for row in res.get("results") or []:
            scoped_checked += 1
            row_app = str(row.get("app_id") or (row.get("metadata") or {}).get("app_id") or "")
            if row_app and row_app != "rafly-workspace":
                scoped_leaked += 1

    # Temporal@1 check: newest mem0 release version should beat stale v0.1.0 / v0.1.1 / v0.1.5
    rel_res, _ = _req(base, key, "POST", "/v1/memories/search/", {
        "query": "latest Mem0 release published",
        "user_id": "rafly",
        "top_k": 5,
        "explain": True,
    })
    rel_rows = rel_res.get("results") or []
    top_rel_vers: List[Tuple[int, int, int]] = []
    for row in rel_rows:
        m = re.findall(r"\bv?(0\.1\.\d+)\b", str(row.get("memory") or ""))
        if m:
            best = max(tuple(int(x) for x in v.split(".")) for v in m)
            top_rel_vers.append(best)
    temporal_ok = bool(top_rel_vers and top_rel_vers[0] == max(top_rel_vers))

    # Recent POST /memories latency telemetry
    reqs, _ = _req(base, key, "GET", "/v1/requests/?limit=100")
    add_lats = sorted(
        float(r.get("latency_ms") or r.get("response_time_ms") or 0)
        for r in (reqs.get("results") or [])
        if r.get("method") == "POST" and r.get("path") == "/memories" and (r.get("status_code") or r.get("status")) == 200
    )

    return {
        "extensions_version": health.get("extensions_version"),
        "corpus_total": len(mems),
        "kind_dist": dict(kinds.most_common()),
        "error_resolution_total": err_total,
        "error_resolution_misclassified": err_misclass,
        "error_resolution_misclass_pct": round((err_misclass / err_total * 100.0) if err_total else 0.0, 2),
        "recall_at_5": round(hits / len(GOLDEN_QUERIES), 4),
        "hits": hits,
        "queries": len(GOLDEN_QUERIES),
        "mrr_at_5": round(rr_sum / len(GOLDEN_QUERIES), 4),
        "workspace_checked": scoped_checked,
        "workspace_leaked": scoped_leaked,
        "noise_at_5_pct": round((scoped_leaked / scoped_checked * 100.0) if scoped_checked else 0.0, 2),
        "temporal_at_1": temporal_ok,
        "top_release_versions": [".".join(map(str, v)) for v in top_rel_vers[:5]],
        "stale_demoted_explain": rel_res.get("stale_demoted"),
        "search_p50_ms": round(_pct(latencies, 0.50), 1),
        "search_p95_ms": round(_pct(latencies, 0.95), 1),
        "search_mean_ms": round(statistics.mean(latencies), 1) if latencies else 0.0,
        "post_memories_n": len(add_lats),
        "post_memories_p50_ms": round(_pct(add_lats, 0.50), 1) if add_lats else 0.0,
        "post_memories_p95_ms": round(_pct(add_lats, 0.95), 1) if add_lats else 0.0,
        "post_memories_max_ms": round(add_lats[-1], 1) if add_lats else 0.0,
    }


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--env-file", default=str(Path(__file__).resolve().parents[2] / ".env"))
    parser.add_argument("--require-live", action="store_true")
    parser.add_argument("--json-out", default="")
    args = parser.parse_args()

    env = _load_env(Path(args.env_file))
    base = (env.get("MEM0_VPS_URL") or "").rstrip("/")
    key = (env.get("MEM0_SERVER_API_KEY") or "").strip()
    if not base or not key:
        print("SKIP: MEM0_VPS_URL or MEM0_SERVER_API_KEY not configured")
        return 1 if args.require_live else 0

    try:
        report = run_benchmark(base, key)
    except (urllib.error.URLError, TimeoutError, OSError) as exc:
        print(f"ERROR: live benchmark failed: {exc}", file=sys.stderr)
        return 1

    print(json.dumps(report, indent=2))
    if args.json_out:
        Path(args.json_out).write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
