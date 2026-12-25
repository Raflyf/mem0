"""Memory graph builder for the desktop graph view.

The graph is intentionally explainable: edges are either explicit relations
stored in ``mem0_ext.relations`` or implicit links derived from data the
gateway already has:

* ``similar``  - embedding cosine similarity from ``public.memories.vector``
  (lexical shingle fallback when no Postgres vectors are available)
* ``session``  - memories captured in the same ``metadata.session_id``
* ``file``     - memories that touched the same file in ``metadata.files``
* ``project``  - memories sharing ``metadata.project_id`` / ``repo_id``

No LLM calls and no extra embedding calls are made here.
"""
from __future__ import annotations

import hashlib
import re
from collections import Counter, defaultdict
from typing import Any, Dict, Iterable, List, Optional, Sequence, Set, Tuple

from . import config
from .intelligence import shingle_jaccard

Pair = Tuple[str, str]
_IMPLICIT_FILE_RE = re.compile(
    r"(?<![A-Za-z0-9_-])("
    r"[A-Za-z0-9_-]{2,48}\.(?:py|rs|ts|tsx|js|jsx|mjs|yml|yaml|toml|sql|md|sh|ps1|json|wxs|gguf)"
    r"|Dockerfile"
    r"|D\d{2,3}[A-Z][A-Za-z0-9]{3,36}"
    r")(?![A-Za-z0-9_.-])"
)
_IGNORED_MENTIONS = {
    "config.json",
    "package.json",
    "readme.md",
    "index.js",
    "index.ts",
    "main.py",
    "main.rs",
    "mod.rs",
    "lib.rs",
    "app.rs",
    "env.json",
}


def _md(item: Dict[str, Any]) -> Dict[str, Any]:
    md = item.get("metadata")
    return md if isinstance(md, dict) else {}


def _text(item: Dict[str, Any]) -> str:
    return str(item.get("memory") or _md(item).get("data") or "").strip()


def _file_names(item: Dict[str, Any]) -> List[str]:
    raw = _md(item).get("files")
    if isinstance(raw, str):
        raw = [raw]
    if not isinstance(raw, list):
        return []
    out: List[str] = []
    for value in raw:
        name = str(value or "").strip()
        if len(name) < 3 or name in ("*", "-", "**"):
            continue
        if len(name) > 120:
            name = name[-120:]
        if name not in out:
            out.append(name)
        if len(out) >= 6:
            break
    return out


def _mentioned_artifacts(item: Dict[str, Any]) -> List[str]:
    """Extract explicit file/film identifiers mentioned inside memory text.

    Used only to connect graph ``file`` edges when plugins omit ``metadata.files``;
    never mutates ``node["files"]``.
    """
    text = _text(item)
    if not text:
        return []
    found: List[str] = []
    for match in _IMPLICIT_FILE_RE.finditer(text):
        token = match.group(1).strip().lower()
        if token in _IGNORED_MENTIONS or len(token) < 4:
            continue
        if token not in found:
            found.append(token)
        if len(found) >= 5:
            break
    return found


def _pair(a: str, b: str) -> Pair:
    return (a, b) if a < b else (b, a)


def _edge_id(a: str, b: str, relation: str) -> str:
    digest = hashlib.sha1(f"{a}:{b}:{relation}".encode("utf-8")).hexdigest()[:16]
    return f"imp_{digest}"


def _node_payload(item: Dict[str, Any], hidden: Set[str]) -> Dict[str, Any]:
    md = _md(item)
    mid = str(item.get("id") or "")
    project = md.get("project_id") or md.get("repo_id") or ""
    session = md.get("session_id") or md.get("session") or ""
    return {
        "id": mid,
        "label": _text(item)[:160],
        "kind": md.get("kind") or md.get("type") or "record",
        "app_id": md.get("app_id") or item.get("app_id"),
        "user_id": item.get("user_id") or md.get("user_id"),
        "created_at": item.get("created_at"),
        "updated_at": item.get("updated_at"),
        "superseded": mid in hidden,
        "session_id": str(session) if session else None,
        "project_id": str(project) if project else None,
        "files": _file_names(item),
    }


def _lexical_candidates(
    items: Sequence[Dict[str, Any]],
    threshold: float,
) -> List[Tuple[str, str, float]]:
    """Fallback similarity for deployments without pgvector vectors."""
    texts = [(str(it.get("id") or ""), _text(it)) for it in items]
    out: List[Tuple[str, str, float]] = []
    for i, (a_id, a_text) in enumerate(texts):
        if not a_id or not a_text:
            continue
        for b_id, b_text in texts[i + 1 :]:
            if not b_id or not b_text:
                continue
            sim = shingle_jaccard(a_text, b_text)
            if sim >= threshold:
                out.append((a_id, b_id, sim))
    out.sort(key=lambda row: row[2], reverse=True)
    return out


def build_graph(
    items: Sequence[Dict[str, Any]],
    *,
    relation_rows: Sequence[Dict[str, Any]] = (),
    hidden_ids: Optional[Iterable[str]] = None,
    include_declined: bool = False,
    include_implicit: bool = True,
    sim_pairs: Optional[Sequence[Tuple[str, str, float]]] = None,
    sim_threshold: Optional[float] = None,
    truncated: bool = False,
    max_edges: Optional[int] = None,
    hidden_total: Optional[int] = None,
) -> Dict[str, Any]:
    hidden = {str(x) for x in (hidden_ids or [])}
    nodes: List[Dict[str, Any]] = []
    by_id: Dict[str, Dict[str, Any]] = {}
    item_by_id: Dict[str, Dict[str, Any]] = {}
    for item in items:
        mid = str(item.get("id") or "")
        if not mid or mid in by_id:
            continue
        node = _node_payload(item, hidden)
        nodes.append(node)
        by_id[mid] = node
        item_by_id[mid] = item
    node_ids = set(by_id)

    limit_edges = int(max_edges if max_edges is not None else config.GRAPH_MAX_EDGES)
    edges: List[Dict[str, Any]] = []
    seen_pairs: Set[Pair] = set()
    degree: Counter = Counter()

    def add_edge(
        source: str,
        target: str,
        relation: str,
        *,
        confidence: Any = 1.0,
        status: str = "implicit",
        implicit: bool = True,
        edge_id: Optional[str] = None,
    ) -> bool:
        if len(edges) >= limit_edges:
            return False
        if source not in node_ids or target not in node_ids or source == target:
            return False
        pair = _pair(source, target)
        if pair in seen_pairs:
            return False
        try:
            conf = float(confidence)
        except (TypeError, ValueError):
            conf = 0.5
        edges.append(
            {
                "id": edge_id or _edge_id(pair[0], pair[1], relation),
                "source": source,
                "target": target,
                "relation": relation,
                "status": status,
                "confidence": round(conf, 4),
                "implicit": bool(implicit),
            }
        )
        seen_pairs.add(pair)
        degree[source] += 1
        degree[target] += 1
        return True

    # Explicit relations win; an explicit link always blocks a duplicate
    # implicit link between the same pair. Declined explicit pairs are also
    # blocked so they are not resurrected as implicit edges.
    for rel in relation_rows:
        src = str(rel.get("src_id") or "")
        dst = str(rel.get("dst_id") or "")
        status = str(rel.get("status") or "")
        if not include_declined and status == "declined":
            if src in node_ids and dst in node_ids and src != dst:
                seen_pairs.add(_pair(src, dst))
            continue
        add_edge(
            src,
            dst,
            str(rel.get("relation") or "linked"),
            confidence=rel.get("confidence", 1.0),
            status=status or "approved",
            implicit=False,
            edge_id=str(rel.get("id") or "") or None,
        )

    if include_implicit and len(nodes) > 1:
        threshold = (
            float(sim_threshold)
            if sim_threshold is not None
            else float(config.GRAPH_SIM_THRESHOLD)
        )
        candidates: Sequence[Tuple[str, str, float]]
        if sim_pairs is None:
            candidates = _lexical_candidates(items, max(0.05, float(config.GRAPH_LEXICAL_THRESHOLD)))
        else:
            candidates = sim_pairs
        sorted_candidates = sorted(
            (
                (str(pair[0]), str(pair[1]), float(pair[2]))
                for pair in candidates
                if len(pair) >= 3
            ),
            key=lambda row: row[2],
            reverse=True,
        )
        per_node = max(0, int(config.GRAPH_SIMILAR_PER_NODE))
        similar_deg: Counter = Counter()
        for source, target, sim in sorted_candidates:
            if sim < threshold:
                continue
            if source not in node_ids or target not in node_ids:
                continue
            if similar_deg[source] >= per_node or similar_deg[target] >= per_node:
                continue
            if add_edge(source, target, "similar", confidence=sim, status="implicit"):
                similar_deg[source] += 1
                similar_deg[target] += 1
            if len(edges) >= limit_edges:
                break

        # Session chains: connect memories captured together in chronological
        # order so a long capture session forms a readable path, not a hub.
        sessions: Dict[str, List[Tuple[str, str]]] = defaultdict(list)
        for node in nodes:
            sid = node.get("session_id")
            if sid:
                sessions[str(sid)].append((str(node.get("created_at") or ""), node["id"]))
        for sid in sorted(sessions):
            members = sorted(sessions[sid], key=lambda row: (row[0], row[1]))
            if len(members) < 2:
                continue
            for (_, a), (_, b) in zip(members, members[1:]):
                if not add_edge(a, b, "session", confidence=0.6, status="implicit"):
                    break

        # Files: same touched or mentioned file/artifact links recent memories.
        files: Dict[str, List[Tuple[str, str]]] = defaultdict(list)
        mention_freq: Counter = Counter()
        extracted_mentions: Dict[str, List[str]] = {}
        for node in nodes:
            explicit_files = list(node.get("files") or [])
            for name in explicit_files:
                files[name].append((str(node.get("created_at") or ""), node["id"]))
            if not explicit_files:
                mentions = _mentioned_artifacts(item_by_id[node["id"]])
                extracted_mentions[node["id"]] = mentions
                for tok in mentions:
                    mention_freq[tok] += 1
        max_common = max(4, int(len(nodes) * 0.20))
        for nid, mentions in extracted_mentions.items():
            ts = str(by_id[nid].get("created_at") or "")
            for tok in mentions:
                if mention_freq[tok] <= max_common:
                    files[tok].append((ts, nid))
        for name in sorted(files):
            members = sorted(files[name], key=lambda row: (row[0], row[1]), reverse=True)
            cap = max(2, int(config.GRAPH_FILE_GROUP_MAX))
            members = members[:cap]
            for (_, a), (_, b) in zip(members, members[1:]):
                add_edge(a, b, "file", confidence=0.68 if name in extracted_mentions.get(a, ()) else 0.5, status="implicit")

        # Projects/repos: shared repo identity links recent memories.
        projects: Dict[str, List[Tuple[str, str]]] = defaultdict(list)
        for node in nodes:
            pid = node.get("project_id")
            if pid:
                projects[str(pid)].append((str(node.get("created_at") or ""), node["id"]))
        for pid in sorted(projects):
            members = sorted(projects[pid], key=lambda row: (row[0], row[1]), reverse=True)
            cap = max(2, int(config.GRAPH_PROJECT_GROUP_MAX))
            members = members[:cap]
            for (_, a), (_, b) in zip(members, members[1:]):
                add_edge(a, b, "project", confidence=0.5, status="implicit")

    for node in nodes:
        node["degree"] = int(degree.get(node["id"], 0))
    implicit_total = sum(1 for edge in edges if edge.get("implicit"))
    return {
        "nodes": nodes,
        "edges": edges,
        "node_count": len(nodes),
        "edge_count": len(edges),
        "implicit_edges": implicit_total,
        "truncated": bool(truncated),
        "hidden_nodes": int(hidden_total if hidden_total is not None else len(hidden)),
    }
